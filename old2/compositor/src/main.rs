mod glass;
mod protocol;

use std::{
    collections::{HashMap, HashSet},
    fs,
    io::Write,
    os::unix::io::OwnedFd,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Instant,
};

use ::winit::platform::pump_events::PumpStatus;
use glass::{GlassEngine, GlassSurface, UiPrimitive};
use protocol::{
    GlassRequest, GlassSurfaceData,
    essential_glass::{
        essential_glass_manager_v1::{EssentialGlassManagerV1, Request as GlassManagerRequest},
        essential_glass_surface_v1::{EssentialGlassSurfaceV1, Request as GlassSurfaceRequest},
    },
};
use smithay::{
    backend::{
        input::{
            AbsolutePositionEvent, ButtonState, Event, InputEvent, KeyboardKeyEvent,
            PointerButtonEvent,
        },
        renderer::{
            Frame, Renderer,
            element::{
                Kind,
                surface::{WaylandSurfaceRenderElement, render_elements_from_surface_tree},
            },
            gles::GlesRenderer,
            utils::on_commit_buffer_handler,
        },
        winit::{self, WinitEvent},
    },
    delegate_compositor, delegate_data_device, delegate_seat, delegate_shm, delegate_xdg_shell,
    input::{Seat, SeatHandler, SeatState, keyboard::FilterResult},
    output::{Mode, Output, PhysicalProperties, Scale, Subpixel},
    reexports::wayland_server::{Display, protocol::wl_seat},
    utils::{Buffer, Logical, Physical, Point, Rectangle, SERIAL_COUNTER, Serial, Size, Transform},
    wayland::{
        buffer::BufferHandler,
        compositor::{
            CompositorClientState, CompositorHandler, CompositorState, SurfaceAttributes,
            TraversalAction, with_surface_tree_downward,
        },
        output::OutputHandler,
        selection::{
            SelectionHandler,
            data_device::{
                ClientDndGrabHandler, DataDeviceHandler, DataDeviceState, ServerDndGrabHandler,
            },
        },
        shell::wlr_layer::{
            Anchor as LayerAnchor, Layer as ShellLayer, LayerSurface, LayerSurfaceCachedState,
            WlrLayerShellHandler, WlrLayerShellState,
        },
        shell::xdg::{
            PopupSurface, PositionerState, ToplevelSurface, XdgPopupSurfaceData, XdgShellHandler,
            XdgShellState,
        },
        shm::{ShmHandler, ShmState},
    },
};
use wayland_protocols::xdg::shell::server::xdg_toplevel;
use wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, ListeningSocket, New, Resource,
    backend::{ClientData, ClientId, DisconnectReason},
    protocol::{
        wl_buffer,
        wl_surface::{self, WlSurface},
    },
};

const DOCK_GAP: i32 = 12;
const DOCK_SNAP: i32 = 28;
const DOCK_THICKNESS: i32 = 92;
const DOCK_HORIZONTAL_LENGTH: i32 = 760;
const DOCK_VERTICAL_LENGTH: i32 = 600;
const DOCK_DOT_SIZE: i32 = 56;
const DOCK_START_SPAN: i32 = 96;
const START_MENU_WIDTH: i32 = 683;
const START_MENU_HEIGHT: i32 = 460;
const WINDOW_CLOSE_OFFSET: i32 = 12;
const WINDOW_CLOSE_SIZE: i32 = 18;
const WINDOW_DRAG_HEIGHT: f64 = 42.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DockEdge {
    Top,
    Bottom,
    Left,
    Right,
    Free,
}

impl DockEdge {
    fn as_str(self) -> &'static str {
        match self {
            DockEdge::Top => "top",
            DockEdge::Bottom => "bottom",
            DockEdge::Left => "left",
            DockEdge::Right => "right",
            DockEdge::Free => "free",
        }
    }

    fn parse(value: &str) -> Option<Self> {
        match value {
            "top" => Some(DockEdge::Top),
            "bottom" => Some(DockEdge::Bottom),
            "left" => Some(DockEdge::Left),
            "right" => Some(DockEdge::Right),
            "free" => Some(DockEdge::Free),
            _ => None,
        }
    }
}

struct App {
    compositor_state: CompositorState,
    xdg_shell_state: XdgShellState,
    layer_shell_state: WlrLayerShellState,
    shm_state: ShmState,
    seat_state: SeatState<Self>,
    data_device_state: DataDeviceState,
    seat: Seat<Self>,
    window_size: Size<i32, Logical>,
    window_positions: HashMap<wayland_server::backend::ObjectId, Point<i32, Physical>>,
    window_sizes: HashMap<wayland_server::backend::ObjectId, Size<i32, Logical>>,
    window_order: Vec<wayland_server::backend::ObjectId>,
    output_size: Size<i32, Physical>,
    pointer_location: Option<Point<f64, Logical>>,
    drag: Option<DragState>,
    glass_requests: HashMap<wayland_server::backend::ObjectId, Arc<Mutex<GlassRequest>>>,
    layer_namespaces: HashMap<wayland_server::backend::ObjectId, String>,
    layer_sizes: HashMap<wayland_server::backend::ObjectId, Size<i32, Physical>>,
    dock_origin: Option<Point<i32, Physical>>,
    dock_edge: DockEdge,
    dock_vertical: bool,
    dock_dot: bool,
    menu_position: Option<Point<i32, Physical>>,
    suppress_click: bool,
    material_names: HashSet<String>,
    glass_default_radius: f32,
}

#[derive(Clone)]
enum DragState {
    Move {
        window: wayland_server::backend::ObjectId,
        start_pointer: Point<f64, Logical>,
        start_origin: Point<i32, Physical>,
    },
    Resize {
        window: wayland_server::backend::ObjectId,
        start_pointer: Point<f64, Logical>,
        start_size: Size<i32, Logical>,
    },
    MoveDock {
        start_pointer: Point<f64, Logical>,
        start_center: Point<f64, Logical>,
        moved: bool,
    },
    MoveMenu {
        start_pointer: Point<f64, Logical>,
        start_origin: Point<i32, Physical>,
        moved: bool,
    },
}

impl BufferHandler for App {
    fn buffer_destroyed(&mut self, _buffer: &wl_buffer::WlBuffer) {}
}

impl XdgShellHandler for App {
    fn xdg_shell_state(&mut self) -> &mut XdgShellState {
        &mut self.xdg_shell_state
    }

    fn new_toplevel(&mut self, surface: ToplevelSurface) {
        let window_size = self.window_size;
        let id = surface.wl_surface().id();
        let index = self.window_order.len() as i32;
        let origin = (96 + (index % 6) * 28, 84 + (index % 5) * 26);
        self.window_positions.insert(id.clone(), origin.into());
        self.window_sizes.insert(id.clone(), window_size);
        self.window_order.push(id);
        surface.with_pending_state(|state| {
            state.states.set(xdg_toplevel::State::Activated);
            state.size = Some(window_size);
        });
        tracing::info!(?origin, "created xdg toplevel");
        surface.send_configure();
    }

    fn toplevel_destroyed(&mut self, surface: ToplevelSurface) {
        let id = surface.wl_surface().id();
        self.window_positions.remove(&id);
        self.window_sizes.remove(&id);
        self.window_order.retain(|existing| existing != &id);
    }

    fn new_popup(&mut self, surface: PopupSurface, positioner: PositionerState) {
        let geometry = positioner.get_geometry();
        surface.with_pending_state(|state| {
            state.positioner = positioner;
            state.geometry = geometry;
        });
        if let Err(error) = surface.send_configure() {
            tracing::warn!(?error, "failed to configure xdg popup");
        }
    }

    fn grab(&mut self, _surface: PopupSurface, _seat: wl_seat::WlSeat, _serial: Serial) {}

    fn reposition_request(
        &mut self,
        surface: PopupSurface,
        positioner: PositionerState,
        token: u32,
    ) {
        let geometry = positioner.get_geometry();
        surface.with_pending_state(|state| {
            state.positioner = positioner;
            state.geometry = geometry;
        });
        surface.send_repositioned(token);
    }
}

impl SelectionHandler for App {
    type SelectionUserData = ();
}

impl DataDeviceHandler for App {
    fn data_device_state(&self) -> &DataDeviceState {
        &self.data_device_state
    }
}

impl ClientDndGrabHandler for App {}

impl ServerDndGrabHandler for App {
    fn send(&mut self, _mime_type: String, _fd: OwnedFd, _seat: Seat<Self>) {}
}

impl CompositorHandler for App {
    fn compositor_state(&mut self) -> &mut CompositorState {
        &mut self.compositor_state
    }

    fn client_compositor_state<'a>(&self, client: &'a Client) -> &'a CompositorClientState {
        &client
            .get_data::<ClientState>()
            .expect("client state")
            .compositor_state
    }

    fn commit(&mut self, surface: &WlSurface) {
        on_commit_buffer_handler::<Self>(surface);
    }
}

impl ShmHandler for App {
    fn shm_state(&self) -> &ShmState {
        &self.shm_state
    }
}

impl SeatHandler for App {
    type KeyboardFocus = WlSurface;
    type PointerFocus = WlSurface;
    type TouchFocus = WlSurface;

    fn seat_state(&mut self) -> &mut SeatState<Self> {
        &mut self.seat_state
    }

    fn focus_changed(&mut self, _seat: &Seat<Self>, _focused: Option<&WlSurface>) {}

    fn cursor_image(
        &mut self,
        _seat: &Seat<Self>,
        _image: smithay::input::pointer::CursorImageStatus,
    ) {
    }
}

impl OutputHandler for App {}

impl WlrLayerShellHandler for App {
    fn shell_state(&mut self) -> &mut WlrLayerShellState {
        &mut self.layer_shell_state
    }

    fn new_layer_surface(
        &mut self,
        surface: LayerSurface,
        _output: Option<smithay::reexports::wayland_server::protocol::wl_output::WlOutput>,
        layer: ShellLayer,
        namespace: String,
    ) {
        tracing::info!(%namespace, ?layer, "created layer surface");
        self.layer_namespaces
            .insert(surface.wl_surface().id(), namespace.clone());
        let configured_size = match namespace.as_str() {
            "essential-dock" => Some(dock_layer_size(self, self.output_size)),
            "essential-desktop" => {
                let size = self.output_size;
                Some((size.w.max(1), size.h.max(1)).into())
            }
            "essential-start-menu" => Some((START_MENU_WIDTH, START_MENU_HEIGHT).into()),
            _ => None,
        };
        if let Some(size) = configured_size {
            self.layer_sizes.insert(surface.wl_surface().id(), size);
            surface.with_pending_state(|state| state.size = Some((size.w, size.h).into()));
            surface.send_configure();
        } else {
            surface.send_configure();
        }
    }

    fn layer_destroyed(&mut self, surface: LayerSurface) {
        let id = surface.wl_surface().id();
        if self
            .layer_namespaces
            .get(&id)
            .is_some_and(|namespace| namespace == "essential-start-menu")
        {
            self.menu_position = None;
        }
        self.layer_namespaces.remove(&id);
        self.layer_sizes.remove(&id);
        self.glass_requests.remove(&id);
    }
}

impl GlobalDispatch<EssentialGlassManagerV1, (), App> for App {
    fn bind(
        _state: &mut App,
        _handle: &DisplayHandle,
        _client: &Client,
        resource: New<EssentialGlassManagerV1>,
        _global_data: &(),
        data_init: &mut DataInit<'_, App>,
    ) {
        data_init.init(resource, ());
    }
}

impl Dispatch<EssentialGlassManagerV1, (), App> for App {
    fn request(
        state: &mut App,
        _client: &Client,
        _resource: &EssentialGlassManagerV1,
        request: GlassManagerRequest,
        _data: &(),
        _handle: &DisplayHandle,
        data_init: &mut DataInit<'_, App>,
    ) {
        match request {
            GlassManagerRequest::GetSurface { id, surface } => {
                let shared = Arc::new(Mutex::new(GlassRequest::default()));
                state.glass_requests.insert(surface.id(), shared.clone());
                data_init.init(
                    id,
                    GlassSurfaceData {
                        target: surface,
                        state: shared,
                    },
                );
            }
        }
    }
}

impl Dispatch<EssentialGlassSurfaceV1, GlassSurfaceData, App> for App {
    fn request(
        state: &mut App,
        _client: &Client,
        resource: &EssentialGlassSurfaceV1,
        request: GlassSurfaceRequest,
        data: &GlassSurfaceData,
        _handle: &DisplayHandle,
        _data_init: &mut DataInit<'_, App>,
    ) {
        match request {
            GlassSurfaceRequest::SetMaterial { name } => {
                if !state.material_names.contains(&name) {
                    resource.post_error(0u32, format!("unknown glass material {name:?}"));
                    return;
                }
                let default_radius = state.glass_default_radius;
                let mut glass = data.state.lock().expect("glass request lock");
                glass.material = Some(name.clone());
                let radius = glass.corner_radius.unwrap_or(default_radius).round() as u32;
                resource.applied(name, radius);
            }
            GlassSurfaceRequest::SetCornerRadius { radius } => {
                let mut glass = data.state.lock().expect("glass request lock");
                glass.corner_radius = Some(radius.min(128) as f32);
                if let Some(name) = glass.material.clone() {
                    resource.applied(name, radius.min(128));
                }
            }
            GlassSurfaceRequest::Destroy => {}
        }
    }

    fn destroyed(
        state: &mut App,
        _client: wayland_server::backend::ClientId,
        _resource: &EssentialGlassSurfaceV1,
        data: &GlassSurfaceData,
    ) {
        state.glass_requests.remove(&data.target.id());
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info"));
    tracing_subscriber::fmt().with_env_filter(filter).init();
    run_winit()
}

fn run_winit() -> Result<(), Box<dyn std::error::Error>> {
    let mut display: Display<App> = Display::new()?;
    let dh = display.handle();
    let compositor_state = CompositorState::new::<App>(&dh);
    let shm_state = ShmState::new::<App>(&dh, vec![]);
    let mut seat_state = SeatState::new();
    let seat = seat_state.new_wl_seat(&dh, "essential-seat");
    let dock_config = load_dock_config();
    let mut state = App {
        compositor_state,
        xdg_shell_state: XdgShellState::new::<App>(&dh),
        layer_shell_state: WlrLayerShellState::new::<App>(&dh),
        shm_state,
        seat_state,
        data_device_state: DataDeviceState::new::<App>(&dh),
        seat,
        window_size: (640, 420).into(),
        window_positions: HashMap::new(),
        window_sizes: HashMap::new(),
        window_order: Vec::new(),
        output_size: (1, 1).into(),
        pointer_location: None,
        drag: None,
        glass_requests: HashMap::new(),
        layer_namespaces: HashMap::new(),
        layer_sizes: HashMap::new(),
        dock_origin: dock_config.origin,
        dock_edge: dock_config.edge,
        dock_vertical: dock_config.vertical,
        dock_dot: dock_config.dot,
        menu_position: None,
        suppress_click: false,
        material_names: HashSet::new(),
        glass_default_radius: essential_appearance::Appearance::default().effective_corner_radius(),
    };

    dh.create_global::<App, EssentialGlassManagerV1, _>(1, ());

    let display_name = std::env::var("ESSENTIAL_WAYLAND_DISPLAY")
        .unwrap_or_else(|_| "wayland-essential".to_owned());
    let listener = ListeningSocket::bind(&display_name)?;
    let (mut backend, mut event_loop) = winit::init::<GlesRenderer>()?;
    let mut output_size = backend.window_size();
    state.output_size = output_size;
    let initial_mode = Mode {
        size: output_size,
        refresh: 60_000,
    };
    let output = Output::new(
        "Essential Nested".into(),
        PhysicalProperties {
            size: (310, 170).into(),
            subpixel: Subpixel::Unknown,
            make: "Essential".into(),
            model: "Nested GLES Output".into(),
        },
    );
    output.create_global::<App>(&dh);
    output.change_current_state(
        Some(initial_mode),
        Some(Transform::Normal),
        Some(Scale::Integer(1)),
        Some((0, 0).into()),
    );
    output.set_preferred(initial_mode);
    state.seat.add_pointer();
    let keyboard = state.seat.add_keyboard(Default::default(), 200, 200)?;
    let material_path = std::env::var_os("ESSENTIAL_MATERIALS")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("config/materials.toml"));
    let appearance_path = essential_appearance::config_path()?;
    let mut appearance = match essential_appearance::load_or_default(&appearance_path) {
        Ok(appearance) => appearance,
        Err(error) => {
            tracing::warn!(%error, "appearance file is invalid; using defaults");
            essential_appearance::Appearance::default()
        }
    };
    state.glass_default_radius = appearance.effective_corner_radius();
    let appearance_watcher = match essential_appearance::AppearanceWatcher::watch(&appearance_path)
    {
        Ok(watcher) => Some(watcher),
        Err(error) => {
            tracing::warn!(%error, "live appearance reload is unavailable");
            None
        }
    };
    let mut glass_engine: Option<GlassEngine> = None;
    let mut clients = Vec::new();
    let start_time = Instant::now();
    let test_input_path = std::env::var_os("ESSENTIAL_TEST_INPUT").map(PathBuf::from);
    let mut test_input_stamp: Option<std::time::SystemTime> = None;

    tracing::info!(wayland_display = %display_name, "nested compositor is ready");
    tracing::info!(materials = %material_path.display(), "loading shared glass catalogue on first frame");

    loop {
        let event_size = backend.window_size();
        let status = event_loop.dispatch_new_events(|event| match event {
            WinitEvent::Input(InputEvent::Keyboard { event }) => {
                keyboard.input::<(), _>(
                    &mut state,
                    event.key_code(),
                    event.state(),
                    0.into(),
                    0,
                    |_, _, _| FilterResult::Forward,
                );
            }
            WinitEvent::Input(InputEvent::PointerMotionAbsolute { event }) if test_input_path.is_none() => {
                let location = event.position_transformed((event_size.w, event_size.h).into());
                pointer_motion_state(&mut state, location, event_size);
                let focus = surface_focus(&state, location);
                if let Some((surface, _)) = &focus {
                    keyboard.set_focus(
                        &mut state,
                        Some(surface.clone()),
                        SERIAL_COUNTER.next_serial(),
                    );
                }
                if let Some(pointer) = state.seat.get_pointer() {
                    pointer.motion(
                        &mut state,
                        focus,
                        &smithay::input::pointer::MotionEvent {
                            location,
                            serial: SERIAL_COUNTER.next_serial(),
                            time: event.time_msec(),
                        },
                    );
                    pointer.frame(&mut state);
                }
            }
            WinitEvent::Input(InputEvent::PointerButton { event }) if test_input_path.is_none() => {
                let location = state.pointer_location.unwrap_or_else(|| (0.0, 0.0).into());
                let forward = pointer_button_state(
                    &mut state,
                    location,
                    event.button_code(),
                    event.state() == ButtonState::Pressed,
                    event_size,
                );
                if forward && let Some(pointer) = state.seat.get_pointer() {
                    pointer.button(
                        &mut state,
                        &smithay::input::pointer::ButtonEvent {
                            serial: SERIAL_COUNTER.next_serial(),
                            time: event.time_msec(),
                            button: event.button_code(),
                            state: event.state(),
                        },
                    );
                    pointer.frame(&mut state);
                }
            }
            WinitEvent::CloseRequested => tracing::info!("nested output close requested"),
            _ => {}
        });

        match status {
            PumpStatus::Continue => {}
            PumpStatus::Exit(_) => return Ok(()),
        }

        if let Some(path) = test_input_path.as_ref()
            && let Ok(metadata) = std::fs::metadata(path)
            && let Ok(modified) = metadata.modified()
            && test_input_stamp != Some(modified)
        {
            test_input_stamp = Some(modified);
            if let Ok(script) = std::fs::read_to_string(path) {
                for line in script.lines() {
                    let parts: Vec<&str> = line.split_whitespace().collect();
                    match parts.as_slice() {
                        ["motion", x, y] => {
                            if let (Ok(x), Ok(y)) = (x.parse::<f64>(), y.parse::<f64>()) {
                                let location = (x, y).into();
                                pointer_motion_state(&mut state, location, event_size);
                                let focus = surface_focus(&state, location);
                                if let Some((surface, _)) = &focus {
                                    keyboard.set_focus(
                                        &mut state,
                                        Some(surface.clone()),
                                        SERIAL_COUNTER.next_serial(),
                                    );
                                }
                                if let Some(pointer) = state.seat.get_pointer() {
                                    pointer.motion(
                                        &mut state,
                                        focus,
                                        &smithay::input::pointer::MotionEvent {
                                            location,
                                            serial: SERIAL_COUNTER.next_serial(),
                                            time: 0,
                                        },
                                    );
                                    pointer.frame(&mut state);
                                }
                            }
                        }
                        ["button", code, pressed] => {
                            if let Ok(code) = code.parse::<u32>() {
                                let pressed = *pressed == "1";
                                let location = state.pointer_location.unwrap_or_else(|| (0.0, 0.0).into());
                                let forward = pointer_button_state(
                                    &mut state,
                                    location,
                                    code,
                                    pressed,
                                    event_size,
                                );
                                if forward && let Some(pointer) = state.seat.get_pointer() {
                                    pointer.button(
                                        &mut state,
                                        &smithay::input::pointer::ButtonEvent {
                                            serial: SERIAL_COUNTER.next_serial(),
                                            time: 0,
                                            button: code,
                                            state: if pressed {
                                                smithay::backend::input::ButtonState::Pressed
                                            } else {
                                                smithay::backend::input::ButtonState::Released
                                            },
                                        },
                                    );
                                    pointer.frame(&mut state);
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
        }

        let size = backend.window_size();
        if let Some(next) = appearance_watcher
            .as_ref()
            .and_then(essential_appearance::AppearanceWatcher::try_recv_latest)
        {
            appearance = next;
            state.glass_default_radius = appearance.effective_corner_radius();
            if let Some(engine) = glass_engine.as_mut() {
                engine.apply_appearance(&appearance);
            }
            tracing::info!("reloaded shared appearance settings");
        }
        if size != output_size {
            output_size = size;
            state.output_size = size;
            output.change_current_state(
                Some(Mode {
                    size,
                    refresh: 60_000,
                }),
                Some(Transform::Normal),
                Some(Scale::Integer(1)),
                Some((0, 0).into()),
            );
            for layer in state.layer_shell_state.layer_surfaces() {
                if !layer.alive() {
                    continue;
                }
                let namespace = state
                    .layer_namespaces
                    .get(&layer.wl_surface().id())
                    .cloned();
                match namespace.as_deref() {
                    Some("essential-desktop") => {
                        let desktop_size: Size<i32, Physical> =
                            (size.w.max(1), size.h.max(1)).into();
                        state
                            .layer_sizes
                            .insert(layer.wl_surface().id(), desktop_size);
                        layer.with_pending_state(|pending| {
                            pending.size = Some((size.w, size.h).into());
                        });
                        let _ = layer.send_configure();
                    }
                    Some("essential-dock") => {
                        let next_size = dock_layer_size(&state, size);
                        state.layer_sizes.insert(layer.wl_surface().id(), next_size);
                        layer.with_pending_state(|pending| {
                            pending.size = Some((next_size.w, next_size.h).into());
                        });
                        let _ = layer.send_configure();
                    }
                    _ => {}
                }
            }
            if let Some(origin) = state.dock_origin {
                let dock_size = dock_layer_size(&state, size);
                state.dock_origin = Some(dock_origin_for(&state, dock_size, size, Some(origin)));
            }
            if let Some(origin) = state.menu_position {
                let max_x = (size.w - START_MENU_WIDTH).max(0);
                let max_y = (size.h - START_MENU_HEIGHT).max(0);
                state.menu_position =
                    Some((origin.x.clamp(0, max_x), origin.y.clamp(0, max_y)).into());
            }
        }
        for origin in state.window_positions.values_mut() {
            let clamped = clamp_window_origin(*origin, state.window_size, size);
            *origin = clamped;
        }
        let damage = Rectangle::<i32, Physical>::from_size(size);
        {
            let (renderer, mut output) = backend.bind()?;
            if glass_engine.is_none() {
                let engine = GlassEngine::new(renderer, &material_path, &appearance)?;
                state.material_names = engine.material_names().map(str::to_owned).collect();
                glass_engine = Some(engine);
            }

            let mut desktop_elements: Vec<WaylandSurfaceRenderElement<GlesRenderer>> = Vec::new();
            let mut windows: Vec<WaylandSurfaceRenderElement<GlesRenderer>> = Vec::new();
            let mut client_glass: Vec<GlassSurface> = Vec::new();
            for layer in state.layer_shell_state.layer_surfaces() {
                if !layer.alive()
                    || state
                        .layer_namespaces
                        .get(&layer.wl_surface().id())
                        .map(String::as_str)
                        != Some("essential-desktop")
                {
                    continue;
                }
                if let Some(rect) = layer_rect(&state, &layer, size) {
                    desktop_elements.extend(render_elements_from_surface_tree(
                        renderer,
                        layer.wl_surface(),
                        rect.loc,
                        1.0,
                        1.0,
                        Kind::Unspecified,
                    ));
                }
            }
            for id in state.window_order.clone() {
                let Some(surface) = state
                    .xdg_shell_state
                    .toplevel_surfaces()
                    .iter()
                    .find(|surface| surface.wl_surface().id() == id)
                    .cloned()
                else {
                    continue;
                };
                let Some(origin) = state.window_positions.get(&id).copied() else {
                    continue;
                };
                let window_size = state
                    .window_sizes
                    .get(&id)
                    .copied()
                    .unwrap_or(state.window_size);
                let offset = (origin.x, origin.y);
                let elements = render_elements_from_surface_tree(
                    renderer,
                    surface.wl_surface(),
                    offset,
                    1.0,
                    1.0,
                    Kind::Unspecified,
                );
                let request = state
                    .glass_requests
                    .get(&surface.wl_surface().id())
                    .map(|request| request.lock().expect("glass request lock").clone());
                let material_state = request.and_then(|request| {
                    request
                        .material
                        .map(|material| (material, request.corner_radius))
                });
                if let Some((material, corner_radius)) = material_state {
                    client_glass.push(GlassSurface {
                        rect: Rectangle::new(offset.into(), (window_size.w, window_size.h).into()),
                        material,
                        detail_group: None,
                        corner_radius,
                        content: elements,
                    });
                } else {
                    windows.extend(elements);
                }
            }

            for popup in state.xdg_shell_state.popup_surfaces().iter() {
                let Some(parent) = popup.get_parent_surface() else {
                    continue;
                };
                let Some(parent_origin) = surface_origin(&state, &parent, 0) else {
                    continue;
                };
                let geometry = popup_geometry(popup.wl_surface());
                let offset = (
                    parent_origin.x + geometry.loc.x,
                    parent_origin.y + geometry.loc.y,
                );
                let elements = render_elements_from_surface_tree(
                    renderer,
                    popup.wl_surface(),
                    offset,
                    1.0,
                    1.0,
                    Kind::Unspecified,
                );
                let request = state
                    .glass_requests
                    .get(&popup.wl_surface().id())
                    .map(|request| request.lock().expect("glass request lock").clone());
                let material_state = request.and_then(|request| {
                    request
                        .material
                        .map(|material| (material, request.corner_radius))
                });
                if let Some((material, corner_radius)) = material_state {
                    let popup_size: Size<i32, Physical> = (geometry.size.w, geometry.size.h).into();
                    client_glass.push(GlassSurface {
                        rect: Rectangle::new(offset.into(), popup_size),
                        material,
                        detail_group: None,
                        corner_radius,
                        content: elements,
                    });
                } else {
                    windows.extend(elements);
                }
            }

            for layer in state.layer_shell_state.layer_surfaces() {
                if !layer.alive() {
                    continue;
                }
                let namespace = state
                    .layer_namespaces
                    .get(&layer.wl_surface().id())
                    .map(String::as_str);
                if !matches!(namespace, Some("essential-dock" | "essential-start-menu")) {
                    continue;
                }
                let Some(rect) = layer_rect(&state, &layer, size) else {
                    continue;
                };
                let elements = render_elements_from_surface_tree(
                    renderer,
                    layer.wl_surface(),
                    rect.loc,
                    1.0,
                    1.0,
                    Kind::Unspecified,
                );
                let request = state
                    .glass_requests
                    .get(&layer.wl_surface().id())
                    .map(|request| request.lock().expect("glass request lock").clone());
                if let Some((material, corner_radius)) = request.and_then(|request| {
                    request
                        .material
                        .map(|material| (material, request.corner_radius))
                }) {
                    client_glass.push(GlassSurface {
                        rect,
                        material,
                        detail_group: None,
                        corner_radius,
                        content: elements,
                    });
                } else {
                    windows.extend(elements);
                }
            }

            let mut overlays: Vec<UiPrimitive> = Vec::new();
            for id in &state.window_order {
                let (Some(origin), Some(window_size)) = (
                    state.window_positions.get(id),
                    state.window_sizes.get(id),
                ) else {
                    continue;
                };
                overlays.push(UiPrimitive {
                    rect: window_close_rect(*origin, *window_size),
                    surface: "window-chrome",
                    color: [0.93, 0.28, 0.24, 0.95],
                    corner_radius: WINDOW_CLOSE_SIZE as f32 * 0.5,
                });
            }

            let scene = glass_engine
                .as_mut()
                .expect("glass engine was initialized")
                .render_scene(
                    renderer,
                    size,
                    &desktop_elements,
                    &windows,
                    &client_glass,
                    &overlays,
                )?;
            let source = Rectangle::<f64, Buffer>::from_size((size.w as f64, size.h as f64).into());
            let mut frame = renderer.render(&mut output, size, Transform::Flipped180)?;
            frame.clear(
                smithay::backend::renderer::Color32F::new(0.035, 0.055, 0.105, 1.0),
                &[damage],
            )?;
            frame.render_texture_from_to(
                &scene,
                source,
                damage,
                &[damage],
                &[],
                Transform::Normal,
                1.0,
                None,
                &[],
            )?;
            let _ = frame.finish()?;

            let elapsed = start_time.elapsed().as_millis() as u32;
            for surface in state.xdg_shell_state.toplevel_surfaces() {
                send_frames_surface_tree(surface.wl_surface(), elapsed);
            }
            for surface in state.layer_shell_state.layer_surfaces() {
                if surface.alive() {
                    send_frames_surface_tree(surface.wl_surface(), elapsed);
                }
            }
            for surface in state.xdg_shell_state.popup_surfaces() {
                send_frames_surface_tree(surface.wl_surface(), elapsed);
            }

            if let Some(stream) = listener.accept()? {
                let client = display
                    .handle()
                    .insert_client(stream, Arc::new(ClientState::default()))?;
                clients.push(client);
            }
            display.dispatch_clients(&mut state)?;
            display.flush_clients()?;
        }
        backend.submit(Some(&[damage]))?;
    }
}

fn layer_rect(
    state: &App,
    layer: &LayerSurface,
    output_size: Size<i32, Physical>,
) -> Option<Rectangle<i32, Physical>> {
    let (requested_size, anchor, margin) =
        smithay::wayland::compositor::with_states(layer.wl_surface(), |states| {
            let current = *states
                .cached_state
                .get::<LayerSurfaceCachedState>()
                .current();
            (current.size, current.anchor, current.margin)
        });
    let id = layer.wl_surface().id();
    let namespace = state.layer_namespaces.get(&id).map(String::as_str);
    let fallback_size: Size<i32, Physical> = match namespace {
        Some("essential-dock") => dock_layer_size(state, output_size),
        Some("essential-start-menu") => (START_MENU_WIDTH, START_MENU_HEIGHT).into(),
        _ => (output_size.w, output_size.h).into(),
    };
    let configured = state.layer_sizes.get(&id).copied().unwrap_or_else(|| {
        if requested_size.w > 0 && requested_size.h > 0 {
            (requested_size.w, requested_size.h).into()
        } else {
            fallback_size
        }
    });

    let full_output = anchor.contains(LayerAnchor::LEFT | LayerAnchor::RIGHT)
        && anchor.contains(LayerAnchor::TOP | LayerAnchor::BOTTOM);
    let (width, height) = if full_output {
        (
            (output_size.w - margin.left - margin.right).max(1),
            (output_size.h - margin.top - margin.bottom).max(1),
        )
    } else {
        (configured.w.max(1), configured.h.max(1))
    };
    let width = width.clamp(1, output_size.w.max(1));
    let height = height.clamp(1, output_size.h.max(1));

    let default_origin = anchor_origin(
        anchor,
        (margin.left, margin.right, margin.top, margin.bottom),
        width,
        height,
        output_size,
    );
    let size: Size<i32, Physical> = (width, height).into();
    let origin = match namespace {
        Some("essential-dock") => dock_origin_for(state, size, output_size, state.dock_origin),
        Some("essential-start-menu") => state
            .menu_position
            .or_else(|| start_menu_origin(state, output_size, size))
            .unwrap_or(default_origin),
        _ => default_origin,
    };
    Some(Rectangle::new(origin, size))
}

fn anchor_origin(
    anchor: LayerAnchor,
    margin: (i32, i32, i32, i32),
    width: i32,
    height: i32,
    output_size: Size<i32, Physical>,
) -> Point<i32, Physical> {
    let (left, right, top, bottom) = margin;
    let x = if anchor.contains(LayerAnchor::LEFT) {
        left
    } else if anchor.contains(LayerAnchor::RIGHT) {
        output_size.w - width - right
    } else {
        (output_size.w - width) / 2
    };
    let y = if anchor.contains(LayerAnchor::TOP) {
        top
    } else if anchor.contains(LayerAnchor::BOTTOM) {
        output_size.h - height - bottom
    } else {
        (output_size.h - height) / 2
    };
    (x, y).into()
}

fn dock_layer_size(state: &App, output_size: Size<i32, Physical>) -> Size<i32, Physical> {
    if state.dock_dot {
        return (DOCK_DOT_SIZE, DOCK_DOT_SIZE).into();
    }
    let vertical = matches!(state.dock_edge, DockEdge::Left | DockEdge::Right)
        || (state.dock_edge == DockEdge::Free && state.dock_vertical);
    if vertical {
        (
            DOCK_THICKNESS,
            DOCK_VERTICAL_LENGTH
                .min((output_size.h - DOCK_GAP * 2).max(180))
                .max(180),
        )
            .into()
    } else {
        (
            DOCK_HORIZONTAL_LENGTH
                .min((output_size.w - DOCK_GAP * 2).max(240))
                .max(240),
            DOCK_THICKNESS,
        )
            .into()
    }
}

fn dock_origin_for(
    state: &App,
    dock_size: Size<i32, Physical>,
    output_size: Size<i32, Physical>,
    stored: Option<Point<i32, Physical>>,
) -> Point<i32, Physical> {
    let gap = DOCK_GAP;
    let max_x = (output_size.w - dock_size.w - gap).max(gap);
    let max_y = (output_size.h - dock_size.h - gap).max(gap);
    if state.dock_dot {
        let default = (
            (output_size.w - dock_size.w) / 2,
            (output_size.h - dock_size.h - gap).max(gap),
        );
        let origin = stored.unwrap_or_else(|| default.into());
        return (origin.x.clamp(gap, max_x), origin.y.clamp(gap, max_y)).into();
    }
    match state.dock_edge {
        DockEdge::Top => {
            let x = stored
                .map(|origin| origin.x)
                .unwrap_or((output_size.w - dock_size.w) / 2);
            (x.clamp(gap, max_x), gap).into()
        }
        DockEdge::Bottom => {
            let x = stored
                .map(|origin| origin.x)
                .unwrap_or((output_size.w - dock_size.w) / 2);
            (x.clamp(gap, max_x), max_y).into()
        }
        DockEdge::Left => {
            let y = stored
                .map(|origin| origin.y)
                .unwrap_or((output_size.h - dock_size.h) / 2);
            (gap, y.clamp(gap, max_y)).into()
        }
        DockEdge::Right => {
            let y = stored
                .map(|origin| origin.y)
                .unwrap_or((output_size.h - dock_size.h) / 2);
            (max_x, y.clamp(gap, max_y)).into()
        }
        DockEdge::Free => {
            let max_free_x = (output_size.w - dock_size.w).max(0);
            let max_free_y = (output_size.h - dock_size.h).max(0);
            let default = (
                (output_size.w - dock_size.w) / 2,
                (output_size.h - dock_size.h) / 2,
            );
            let origin = stored.unwrap_or_else(|| default.into());
            (origin.x.clamp(0, max_free_x), origin.y.clamp(0, max_free_y)).into()
        }
    }
}

fn dock_layer_rect(
    state: &App,
    output_size: Size<i32, Physical>,
) -> Option<Rectangle<i32, Physical>> {
    state
        .layer_shell_state
        .layer_surfaces()
        .find(|layer| {
            layer.alive()
                && state
                    .layer_namespaces
                    .get(&layer.wl_surface().id())
                    .map(String::as_str)
                    == Some("essential-dock")
        })
        .and_then(|layer| layer_rect(state, &layer, output_size))
}

fn start_menu_rect(
    state: &App,
    output_size: Size<i32, Physical>,
) -> Option<Rectangle<i32, Physical>> {
    state
        .layer_shell_state
        .layer_surfaces()
        .find(|layer| {
            layer.alive()
                && state
                    .layer_namespaces
                    .get(&layer.wl_surface().id())
                    .map(String::as_str)
                    == Some("essential-start-menu")
        })
        .and_then(|layer| layer_rect(state, &layer, output_size))
}

fn dock_start_hit(rect: Rectangle<i32, Physical>, location: Point<f64, Logical>) -> bool {
    if rect_contains(rect, location) {
        if rect.size.h > rect.size.w {
            location.y - rect.loc.y as f64 <= DOCK_START_SPAN as f64
        } else {
            location.x - rect.loc.x as f64 <= DOCK_START_SPAN as f64
        }
    } else {
        false
    }
}

fn configure_dock(state: &mut App, size: Size<i32, Physical>) {
    for layer in state.layer_shell_state.layer_surfaces() {
        if layer.alive()
            && state
                .layer_namespaces
                .get(&layer.wl_surface().id())
                .map(String::as_str)
                == Some("essential-dock")
        {
            state.layer_sizes.insert(layer.wl_surface().id(), size);
            layer.with_pending_state(|pending| {
                pending.size = Some((size.w, size.h).into());
            });
            let _ = layer.send_configure();
        }
    }
}

fn start_menu_origin(
    state: &App,
    output_size: Size<i32, Physical>,
    menu_size: Size<i32, Physical>,
) -> Option<Point<i32, Physical>> {
    let dock = state
        .layer_shell_state
        .layer_surfaces()
        .find(|layer| {
            layer.alive()
                && state
                    .layer_namespaces
                    .get(&layer.wl_surface().id())
                    .map(String::as_str)
                    == Some("essential-dock")
        })
        .and_then(|layer| layer_rect(state, &layer, output_size))?;
    let gap = 12;
    let edge = 10;
    let max_x = (output_size.w - menu_size.w - edge).max(edge);
    let max_y = (output_size.h - menu_size.h - edge).max(edge);
    let centered_x = (dock.loc.x + (dock.size.w - menu_size.w) / 2).clamp(edge, max_x);
    let centered_y = (dock.loc.y + (dock.size.h - menu_size.h) / 2).clamp(edge, max_y);
    let candidates = [
        (centered_x, dock.loc.y - menu_size.h - gap),
        (centered_x, dock.loc.y + dock.size.h + gap),
        (dock.loc.x + dock.size.w + gap, centered_y),
        (dock.loc.x - menu_size.w - gap, centered_y),
    ];
    for (x, y) in candidates {
        if x >= edge && x <= max_x && y >= edge && y <= max_y {
            return Some((x, y).into());
        }
    }
    Some((centered_x, centered_y).into())
}

struct WindowHit {
    id: wayland_server::backend::ObjectId,
    origin: Point<i32, Physical>,
    size: Size<i32, Logical>,
}

fn window_at(state: &App, location: Point<f64, Logical>) -> Option<WindowHit> {
    for id in state.window_order.iter().rev() {
        let Some(origin) = state.window_positions.get(id).copied() else {
            continue;
        };
        let size = state
            .window_sizes
            .get(id)
            .copied()
            .unwrap_or(state.window_size);
        let bounds = Rectangle::new(origin, (size.w, size.h).into());
        if rect_contains(bounds, location) {
            return Some(WindowHit {
                id: id.clone(),
                origin,
                size,
            });
        }
    }
    None
}

fn window_close_rect(
    origin: Point<i32, Physical>,
    _size: Size<i32, Logical>,
) -> Rectangle<i32, Physical> {
    Rectangle::new(
        (
            origin.x + WINDOW_CLOSE_OFFSET,
            origin.y + WINDOW_CLOSE_OFFSET,
        )
            .into(),
        (WINDOW_CLOSE_SIZE, WINDOW_CLOSE_SIZE).into(),
    )
}

fn close_window(state: &mut App, id: &wayland_server::backend::ObjectId) {
    tracing::info!(?id, "closing window via title control");
    if let Some(surface) = state
        .xdg_shell_state
        .toplevel_surfaces()
        .iter()
        .find(|surface| surface.wl_surface().id() == *id)
        .cloned()
    {
        surface.send_close();
    }
    state.window_positions.remove(id);
    state.window_sizes.remove(id);
    state.window_order.retain(|existing| existing != id);
    state.drag = None;
}

fn raise_window(state: &mut App, id: wayland_server::backend::ObjectId) {
    if let Some(position) = state
        .window_order
        .iter()
        .position(|existing| *existing == id)
    {
        let id = state.window_order.remove(position);
        state.window_order.push(id);
    }
}

fn clamp_window_origin(
    origin: Point<i32, Physical>,
    window_size: Size<i32, Logical>,
    output_size: Size<i32, Physical>,
) -> Point<i32, Physical> {
    let min_x = 80 - window_size.w;
    let max_x = (output_size.w - 80).max(min_x);
    let min_y = 0;
    let max_y = (output_size.h - 42).max(min_y);
    (origin.x.clamp(min_x, max_x), origin.y.clamp(min_y, max_y)).into()
}

fn surface_origin(state: &App, target: &WlSurface, depth: u8) -> Option<Point<i32, Physical>> {
    if depth > 8 {
        return None;
    }

    if let Some(origin) = state.window_positions.get(&target.id()) {
        return Some(*origin);
    }

    let popup = state
        .xdg_shell_state
        .popup_surfaces()
        .iter()
        .find(|popup| popup.wl_surface() == target)?;
    let parent = popup.get_parent_surface()?;
    let parent_origin = surface_origin(state, &parent, depth + 1)?;
    let geometry = popup_geometry(popup.wl_surface());
    Some(
        (
            parent_origin.x + geometry.loc.x,
            parent_origin.y + geometry.loc.y,
        )
            .into(),
    )
}

fn popup_geometry(surface: &WlSurface) -> Rectangle<i32, Logical> {
    smithay::wayland::compositor::with_states(surface, |states| {
        states
            .data_map
            .get::<XdgPopupSurfaceData>()
            .map(|attributes| {
                attributes
                    .lock()
                    .expect("popup state lock")
                    .current_server_state()
                    .geometry
            })
            .unwrap_or_default()
    })
}

fn update_drag(state: &mut App, location: Point<f64, Logical>, output_size: Size<i32, Physical>) {
    let Some(drag) = state.drag.clone() else {
        return;
    };
    let dx = (location.x - drag_start_pointer(&drag).x).round() as i32;
    let dy = (location.y - drag_start_pointer(&drag).y).round() as i32;

    match drag {
        DragState::Move {
            window,
            start_origin,
            ..
        } => {
            let window_size = state
                .window_sizes
                .get(&window)
                .copied()
                .unwrap_or(state.window_size);
            let next = clamp_window_origin(
                (start_origin.x + dx, start_origin.y + dy).into(),
                window_size,
                output_size,
            );
            state.window_positions.insert(window, next);
        }
        DragState::Resize {
            window, start_size, ..
        } => {
            let origin = state
                .window_positions
                .get(&window)
                .copied()
                .unwrap_or((96, 84).into());
            let max_width = (output_size.w - origin.x).clamp(260, output_size.w.max(260));
            let max_height = (output_size.h - origin.y).clamp(180, output_size.h.max(180));
            let next_size: Size<i32, Logical> = (
                (start_size.w + dx).clamp(260, max_width),
                (start_size.h + dy).clamp(180, max_height),
            )
                .into();
            let previous = state.window_sizes.get(&window).copied();
            if previous != Some(next_size) {
                state.window_sizes.insert(window.clone(), next_size);
                if let Some(surface) = state
                    .xdg_shell_state
                    .toplevel_surfaces()
                    .iter()
                    .find(|surface| surface.wl_surface().id() == window)
                {
                    surface.with_pending_state(|pending| pending.size = Some(next_size));
                    let _ = surface.send_pending_configure();
                }
            }
        }
        DragState::MoveDock { start_center, .. } => {
            let moved = dx.abs() > 3 || dy.abs() > 3;
            if let Some(DragState::MoveDock { moved: flag, .. }) = state.drag.as_mut() {
                *flag |= moved;
            }
            if !moved {
                return;
            }
            state.dock_edge = DockEdge::Free;
            let size = dock_layer_size(state, output_size);
            let max_x = (output_size.w - size.w).max(0);
            let max_y = (output_size.h - size.h).max(0);
            let x = (start_center.x + dx as f64 - size.w as f64 * 0.5).round() as i32;
            let y = (start_center.y + dy as f64 - size.h as f64 * 0.5).round() as i32;
            state.dock_origin = Some((x.clamp(0, max_x), y.clamp(0, max_y)).into());
        }
        DragState::MoveMenu { start_origin, .. } => {
            let moved = dx.abs() > 3 || dy.abs() > 3;
            if let Some(DragState::MoveMenu { moved: flag, .. }) = state.drag.as_mut() {
                *flag |= moved;
            }
            if !moved {
                return;
            }
            let max_x = (output_size.w - START_MENU_WIDTH).max(0);
            let max_y = (output_size.h - START_MENU_HEIGHT).max(0);
            state.menu_position = Some(
                (
                    (start_origin.x + dx).clamp(0, max_x),
                    (start_origin.y + dy).clamp(0, max_y),
                )
                    .into(),
            );
        }
    }
}

fn finish_dock_drag(state: &mut App, output_size: Size<i32, Physical>) {
    if state.dock_dot {
        return;
    }
    let size = dock_layer_size(state, output_size);
    let origin = dock_origin_for(state, size, output_size, state.dock_origin);
    state.dock_origin = Some(origin);
    let right = origin.x + size.w;
    let bottom = origin.y + size.h;
    let near_left = origin.x <= DOCK_SNAP;
    let near_right = output_size.w - right <= DOCK_SNAP;
    let near_top = origin.y <= DOCK_SNAP;
    let near_bottom = output_size.h - bottom <= DOCK_SNAP;
    if (near_left || near_right) && (near_top || near_bottom) {
        state.dock_dot = true;
        let x = if near_left {
            DOCK_GAP
        } else {
            output_size.w - DOCK_DOT_SIZE - DOCK_GAP
        };
        let y = if near_top {
            DOCK_GAP
        } else {
            output_size.h - DOCK_DOT_SIZE - DOCK_GAP
        };
        state.dock_origin = Some((x, y).into());
        configure_dock(state, dock_layer_size(state, output_size));
    } else if near_left || near_right {
        state.dock_edge = if near_left {
            DockEdge::Left
        } else {
            DockEdge::Right
        };
        state.dock_vertical = true;
        configure_dock(state, dock_layer_size(state, output_size));
    } else if near_top || near_bottom {
        state.dock_edge = if near_top {
            DockEdge::Top
        } else {
            DockEdge::Bottom
        };
        state.dock_vertical = false;
        configure_dock(state, dock_layer_size(state, output_size));
    } else {
        state.dock_edge = DockEdge::Free;
    }
    if let Some(origin) = state.dock_origin {
        let size = dock_layer_size(state, output_size);
        state.dock_origin = Some(dock_origin_for(state, size, output_size, Some(origin)));
    }
    if let Err(error) = save_dock_state(state) {
        tracing::warn!(%error, "could not save dock state");
    }
}

fn pointer_motion_state(
    state: &mut App,
    location: Point<f64, Logical>,
    output_size: Size<i32, Physical>,
) {
    state.pointer_location = Some(location);
    update_drag(state, location, output_size);
}

fn pointer_button_state(
    state: &mut App,
    location: Point<f64, Logical>,
    button_code: u32,
    pressed: bool,
    output_size: Size<i32, Physical>,
) -> bool {
    let left_button = button_code == 0x110;
    let right_button = button_code == 0x111;
    let mut forward = true;
    if left_button && pressed {
        let menu_rect = start_menu_rect(state, output_size);
        let dock_rect = dock_layer_rect(state, output_size);
        if let Some(rect) = menu_rect.filter(|rect| rect_contains(*rect, location)) {
            state.drag = Some(DragState::MoveMenu {
                start_pointer: location,
                start_origin: rect.loc,
                moved: false,
            });
        } else if let Some(rect) = dock_rect.filter(|rect| rect_contains(*rect, location)) {
            if state.dock_dot {
                state.dock_dot = false;
                let next_size = dock_layer_size(state, output_size);
                configure_dock(state, next_size);
                state.suppress_click = true;
                forward = false;
                if let Err(error) = save_dock_state(state) {
                    tracing::warn!(%error, "could not save dock state");
                }
            } else {
                state.dock_vertical = rect.size.h > rect.size.w;
                let start_center = (
                    rect.loc.x as f64 + rect.size.w as f64 * 0.5,
                    rect.loc.y as f64 + rect.size.h as f64 * 0.5,
                )
                    .into();
                state.drag = Some(DragState::MoveDock {
                    start_pointer: location,
                    start_center,
                    moved: false,
                });
            }
        } else if let Some(hit) = window_at(state, location) {
            raise_window(state, hit.id.clone());
            let top = hit.origin.y as f64;
            let bottom = top + hit.size.h as f64;
            let right = hit.origin.x as f64 + hit.size.w as f64;
            let close_rect = window_close_rect(hit.origin, hit.size);
            if rect_contains(close_rect, location) {
                close_window(state, &hit.id);
                state.suppress_click = true;
                forward = false;
            } else if location.y >= top && location.y < top + WINDOW_DRAG_HEIGHT {
                tracing::info!(?location, origin = ?hit.origin, "window drag started");
                state.drag = Some(DragState::Move {
                    window: hit.id.clone(),
                    start_pointer: location,
                    start_origin: hit.origin,
                });
                state.suppress_click = true;
                forward = false;
            } else if location.x >= right - 20.0
                && location.x < right
                && location.y >= bottom - 20.0
                && location.y < bottom
            {
                state.drag = Some(DragState::Resize {
                    window: hit.id.clone(),
                    start_pointer: location,
                    start_size: hit.size,
                });
                state.suppress_click = true;
                forward = false;
            }
        }
    } else if right_button && pressed {
        let dock_rect = dock_layer_rect(state, output_size);
        if let Some(rect) = dock_rect.filter(|rect| rect_contains(*rect, location))
            && (state.dock_dot || dock_start_hit(rect, location))
        {
            state.dock_dot = !state.dock_dot;
            let next_size = dock_layer_size(state, output_size);
            configure_dock(state, next_size);
            forward = false;
            if let Err(error) = save_dock_state(state) {
                tracing::warn!(%error, "could not save dock state");
            }
        }
    } else if left_button && !pressed {
        if state.suppress_click {
            state.suppress_click = false;
            forward = false;
        }
        let dock_moved = matches!(state.drag, Some(DragState::MoveDock { moved: true, .. }));
        let menu_moved = matches!(state.drag, Some(DragState::MoveMenu { moved: true, .. }));
        state.drag = None;
        if dock_moved {
            finish_dock_drag(state, output_size);
            forward = false;
        } else if menu_moved {
            forward = false;
        }
    }
    forward
}

fn drag_start_pointer(drag: &DragState) -> Point<f64, Logical> {
    match drag {
        DragState::Move { start_pointer, .. }
        | DragState::Resize { start_pointer, .. }
        | DragState::MoveDock { start_pointer, .. }
        | DragState::MoveMenu { start_pointer, .. } => *start_pointer,
    }
}

fn surface_focus(
    state: &App,
    location: Point<f64, Logical>,
) -> Option<(WlSurface, Point<f64, Logical>)> {
    for layer in state.layer_shell_state.layer_surfaces().rev() {
        if !layer.alive()
            || state
                .layer_namespaces
                .get(&layer.wl_surface().id())
                .map(String::as_str)
                .is_none_or(|name| !matches!(name, "essential-dock" | "essential-start-menu"))
        {
            continue;
        }
        let Some(rect) = layer_rect(state, &layer, state.output_size) else {
            continue;
        };
        if rect_contains(rect, location) {
            return Some((
                layer.wl_surface().clone(),
                (rect.loc.x as f64, rect.loc.y as f64).into(),
            ));
        }
    }

    for popup in state.xdg_shell_state.popup_surfaces().iter().rev() {
        let Some(origin) = surface_origin(state, popup.wl_surface(), 0) else {
            continue;
        };
        let geometry = popup_geometry(popup.wl_surface());
        let inside = location.x >= origin.x as f64
            && location.x < (origin.x + geometry.size.w) as f64
            && location.y >= origin.y as f64
            && location.y < (origin.y + geometry.size.h) as f64;
        if inside {
            return Some((
                popup.wl_surface().clone(),
                (origin.x as f64, origin.y as f64).into(),
            ));
        }
    }

    if let Some(hit) = window_at(state, location)
        && let Some(surface) = state
            .xdg_shell_state
            .toplevel_surfaces()
            .iter()
            .find(|surface| surface.wl_surface().id() == hit.id)
    {
        return Some((
            surface.wl_surface().clone(),
            (hit.origin.x as f64, hit.origin.y as f64).into(),
        ));
    }
    state
        .layer_shell_state
        .layer_surfaces()
        .find(|layer| {
            layer.alive()
                && state
                    .layer_namespaces
                    .get(&layer.wl_surface().id())
                    .map(String::as_str)
                    == Some("essential-desktop")
        })
        .and_then(|layer| {
            let rect = layer_rect(state, &layer, state.output_size)?;
            rect_contains(rect, location).then(|| {
                (
                    layer.wl_surface().clone(),
                    (rect.loc.x as f64, rect.loc.y as f64).into(),
                )
            })
        })
}

fn rect_contains(rect: Rectangle<i32, Physical>, location: Point<f64, Logical>) -> bool {
    location.x >= rect.loc.x as f64
        && location.x < (rect.loc.x + rect.size.w) as f64
        && location.y >= rect.loc.y as f64
        && location.y < (rect.loc.y + rect.size.h) as f64
}

struct DockConfig {
    origin: Option<Point<i32, Physical>>,
    edge: DockEdge,
    vertical: bool,
    dot: bool,
}

fn shell_config_path() -> PathBuf {
    if let Some(path) = std::env::var_os("ESSENTIAL_SHELL_CONFIG") {
        return PathBuf::from(path);
    }
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .unwrap_or_else(|| PathBuf::from(".config"));
    base.join("essential").join("shell.toml")
}

fn load_dock_config() -> DockConfig {
    let mut config = DockConfig {
        origin: None,
        edge: DockEdge::Bottom,
        vertical: false,
        dot: false,
    };
    let Ok(content) = fs::read_to_string(shell_config_path()) else {
        return config;
    };
    let mut in_dock = false;
    let mut x = None;
    let mut y = None;
    for line in content.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_dock = line == "[dock]";
            continue;
        }
        if !in_dock {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = value.trim().trim_matches('"');
        match key.trim() {
            "x" => x = value.parse::<i32>().ok(),
            "y" => y = value.parse::<i32>().ok(),
            "edge" => {
                if let Some(edge) = DockEdge::parse(value) {
                    config.edge = edge;
                }
            }
            "vertical" => config.vertical = value.eq_ignore_ascii_case("true"),
            "dot" => config.dot = value.eq_ignore_ascii_case("true"),
            _ => {}
        }
    }
    config.origin = x.zip(y).map(Into::into);
    config
}

fn save_dock_state(state: &App) -> std::io::Result<()> {
    let size = dock_layer_size(state, state.output_size);
    let origin = dock_origin_for(state, size, state.output_size, state.dock_origin);
    let path = shell_config_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let temporary = path.with_extension("toml.tmp");
    let mut file = fs::File::create(&temporary)?;
    writeln!(file, "# Essential shell state")?;
    writeln!(file, "[dock]")?;
    writeln!(file, "edge = \"{}\"", state.dock_edge.as_str())?;
    writeln!(file, "vertical = {}", state.dock_vertical)?;
    writeln!(file, "dot = {}", state.dock_dot)?;
    writeln!(file, "x = {}", origin.x)?;
    writeln!(file, "y = {}", origin.y)?;
    file.sync_all()?;
    fs::rename(temporary, path)?;
    Ok(())
}

fn send_frames_surface_tree(surface: &wl_surface::WlSurface, time: u32) {
    with_surface_tree_downward(
        surface,
        (),
        |_, _, &()| TraversalAction::DoChildren(()),
        |_surface, states, &()| {
            for callback in states
                .cached_state
                .get::<SurfaceAttributes>()
                .current()
                .frame_callbacks
                .drain(..)
            {
                callback.done(time);
            }
        },
        |_, _, &()| true,
    );
}

#[derive(Default)]
struct ClientState {
    compositor_state: CompositorClientState,
}

impl ClientData for ClientState {
    fn initialized(&self, _client_id: ClientId) {
        tracing::info!("Wayland client connected");
    }

    fn disconnected(&self, _client_id: ClientId, _reason: DisconnectReason) {
        tracing::info!("Wayland client disconnected");
    }
}

delegate_xdg_shell!(App);
delegate_compositor!(App);
delegate_shm!(App);
delegate_seat!(App);
delegate_data_device!(App);
smithay::delegate_layer_shell!(App);
smithay::delegate_output!(App);
