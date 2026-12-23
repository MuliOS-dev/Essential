use std::{
    collections::HashSet,
    error::Error,
    fs,
    io::{Read, Write},
    os::unix::{prelude::{AsFd, AsRawFd}, process::CommandExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::OnceLock,
    time::{Duration, Instant},
};

use ab_glyph::{Font, FontArc, PxScale, ScaleFont, point};
use essential_glass_client::{EssentialGlassManagerV1, EssentialGlassSurfaceV1};
use freedesktop_desktop_entry::DesktopEntry;
use wayland_client::{
    Connection, Dispatch, QueueHandle, WEnum, delegate_noop,
    globals::{GlobalListContents, registry_queue_init},
    protocol::{
        wl_buffer, wl_compositor, wl_keyboard, wl_pointer, wl_registry, wl_seat, wl_shm,
        wl_shm_pool, wl_surface,
    },
};
use wayland_protocols_wlr::layer_shell::v1::client::{zwlr_layer_shell_v1, zwlr_layer_surface_v1};

const OUTPUT_WIDTH: u32 = 1280;
const OUTPUT_HEIGHT: u32 = 800;
const DOCK_WIDTH: u32 = 760;
const DOCK_HEIGHT: u32 = 92;
const DOCK_APPS: usize = 7;
const DOCK_RIGHT_ZONE: u32 = 196;
const DOCK_VERTICAL_BOTTOM: u32 = 150;
const MENU_WIDTH: u32 = 683;
const MENU_HEIGHT: u32 = 460;
const MENU_SIDEBAR_X: u32 = 10;
const MENU_SIDEBAR_W: u32 = 58;
const MENU_MAIN_X: u32 = MENU_SIDEBAR_X + MENU_SIDEBAR_W + 10;
const MENU_APPS: usize = 18;
const DESKTOP_COLS: usize = 4;
const DESKTOP_ROWS: usize = 5;
const DESKTOP_X: u32 = 24;
const DESKTOP_Y: u32 = 22;
const DESKTOP_CELL_W: u32 = 120;
const DESKTOP_CELL_H: u32 = 112;

const LOGO_SVG: &[u8] = include_bytes!("../assets/taskbar-launcher.svg");
const DOT_SVG: &[u8] = include_bytes!("../assets/dot.svg");
const GEAR_SVG: &[u8] = include_bytes!("../assets/gear.svg");
const WIFI_SVG: &[u8] = include_bytes!("../assets/wifi.svg");
const SOUND_SVG: &[u8] = include_bytes!("../assets/sound.svg");
const POWER_SVG: &[u8] = include_bytes!("../assets/power.svg");
const FONT_BYTES: &[u8] = include_bytes!("../assets/Inter-Regular.otf");

const TEXT: [u8; 4] = [255, 255, 255, 255];
const TEXT_FAINT: [u8; 4] = [226, 235, 250, 130];
const SEPARATOR: [u8; 4] = [255, 255, 255, 92];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SurfaceRole {
    Desktop,
    Dock,
    StartMenu,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SidebarAction {
    Gear,
    Wifi,
    Sound,
    Power,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PowerAction {
    Lock,
    LogOut,
    Suspend,
    Restart,
    PowerOff,
}

impl PowerAction {
    const ALL: [PowerAction; 5] = [
        PowerAction::Lock,
        PowerAction::LogOut,
        PowerAction::Suspend,
        PowerAction::Restart,
        PowerAction::PowerOff,
    ];

    fn label(self) -> &'static str {
        match self {
            PowerAction::Lock => "Lock",
            PowerAction::LogOut => "Log out",
            PowerAction::Suspend => "Suspend",
            PowerAction::Restart => "Restart",
            PowerAction::PowerOff => "Power off",
        }
    }
}

struct Launcher {
    name: String,
    desktop_id: String,
    desktop_file: Option<PathBuf>,
    executable: Option<String>,
    args: Vec<String>,
    icon_path: Option<PathBuf>,
}

struct ShellSurface {
    surface: wl_surface::WlSurface,
    buffer: wl_buffer::WlBuffer,
    _pool: wl_shm_pool::WlShmPool,
    _file: fs::File,
    layer: zwlr_layer_surface_v1::ZwlrLayerSurfaceV1,
    glass: Option<EssentialGlassSurfaceV1>,
    width: u32,
    height: u32,
}

struct Press {
    role: SurfaceRole,
    x: f64,
    y: f64,
    moved: bool,
}

struct ViewData<'a> {
    apps: &'a [Launcher],
    filtered: Vec<usize>,
    query: &'a str,
    power_open: bool,
    hovered_dock: Option<usize>,
    hovered_tray: Option<usize>,
    hovered_menu: Option<usize>,
    hovered_sidebar: Option<SidebarAction>,
    hovered_power: Option<usize>,
}

struct Shell {
    compositor: wl_compositor::WlCompositor,
    shm: wl_shm::WlShm,
    glass_manager: EssentialGlassManagerV1,
    layer_shell: zwlr_layer_shell_v1::ZwlrLayerShellV1,
    _seat: wl_seat::WlSeat,
    _pointer: wl_pointer::WlPointer,
    _keyboard: wl_keyboard::WlKeyboard,
    desktop: ShellSurface,
    dock: ShellSurface,
    start_menu: Option<ShellSurface>,
    apps: Vec<Launcher>,
    pointer_target: Option<SurfaceRole>,
    pointer_position: (f64, f64),
    press: Option<Press>,
    last_desktop_click: Option<(usize, Instant)>,
    hovered_dock: Option<usize>,
    hovered_tray: Option<usize>,
    hovered_menu: Option<usize>,
    hovered_sidebar: Option<SidebarAction>,
    hovered_power: Option<usize>,
    query: String,
    power_open: bool,
    xkb_state: Option<xkbcommon::xkb::State>,
    _xkb_context: Option<xkbcommon::xkb::Context>,
    running: bool,
}

impl Shell {
    fn surface(&self, role: SurfaceRole) -> Option<&ShellSurface> {
        match role {
            SurfaceRole::Desktop => Some(&self.desktop),
            SurfaceRole::Dock => Some(&self.dock),
            SurfaceRole::StartMenu => self.start_menu.as_ref(),
        }
    }

    fn view(&self) -> ViewData<'_> {
        ViewData {
            apps: &self.apps,
            filtered: menu_filtered_indices(&self.apps, &self.query),
            query: &self.query,
            power_open: self.power_open,
            hovered_dock: self.hovered_dock,
            hovered_tray: self.hovered_tray,
            hovered_menu: self.hovered_menu,
            hovered_sidebar: self.hovered_sidebar,
            hovered_power: self.hovered_power,
        }
    }

    fn role_for_surface(&self, surface: &wl_surface::WlSurface) -> Option<SurfaceRole> {
        [
            SurfaceRole::Desktop,
            SurfaceRole::Dock,
            SurfaceRole::StartMenu,
        ]
        .into_iter()
        .find(|role| {
            self.surface(*role)
                .is_some_and(|item| item.surface == *surface)
        })
    }

    fn attach(&self, role: SurfaceRole) {
        if let Some(item) = self.surface(role) {
            item.surface.attach(Some(&item.buffer), 0, 0);
            item.surface
                .damage_buffer(0, 0, item.width as i32, item.height as i32);
            item.surface.commit();
        }
    }

    fn install_buffer(
        &mut self,
        role: SurfaceRole,
        width: u32,
        height: u32,
        file: fs::File,
        pool: wl_shm_pool::WlShmPool,
        buffer: wl_buffer::WlBuffer,
    ) {
        let target = match role {
            SurfaceRole::Desktop => Some(&mut self.desktop),
            SurfaceRole::Dock => Some(&mut self.dock),
            SurfaceRole::StartMenu => self.start_menu.as_mut(),
        };
        let Some(target) = target else {
            buffer.destroy();
            pool.destroy();
            return;
        };
        let old_buffer = std::mem::replace(&mut target.buffer, buffer);
        let old_pool = std::mem::replace(&mut target._pool, pool);
        let old_file = std::mem::replace(&mut target._file, file);
        target.width = width;
        target.height = height;
        old_buffer.destroy();
        old_pool.destroy();
        drop(old_file);
        target.surface.attach(Some(&target.buffer), 0, 0);
        target
            .surface
            .damage_buffer(0, 0, width as i32, height as i32);
        target.surface.commit();
    }

    fn resize_surface(
        &mut self,
        role: SurfaceRole,
        width: u32,
        height: u32,
        qh: &QueueHandle<Self>,
    ) -> Result<(), Box<dyn Error>> {
        let built = {
            let view = self.view();
            build_buffer(&self.shm, role, width, height, &view, qh)?
        };
        self.install_buffer(role, width, height, built.0, built.1, built.2);
        Ok(())
    }

    fn redraw(&mut self, role: SurfaceRole, qh: &QueueHandle<Self>) {
        let Some((width, height)) = self
            .surface(role)
            .map(|surface| (surface.width, surface.height))
        else {
            return;
        };
        let built = {
            let view = self.view();
            build_buffer(&self.shm, role, width, height, &view, qh)
        };
        if let Ok((file, pool, buffer)) = built {
            self.install_buffer(role, width, height, file, pool, buffer);
        }
    }

    fn close_start_menu(&mut self) {
        let Some(menu) = self.start_menu.take() else {
            return;
        };
        if let Some(glass) = menu.glass {
            glass.destroy();
        }
        menu.layer.destroy();
        menu.buffer.destroy();
        menu._pool.destroy();
        menu.surface.destroy();
        self.query.clear();
        self.power_open = false;
        self.hovered_menu = None;
        self.hovered_sidebar = None;
        self.hovered_power = None;
    }

    fn toggle_start_menu(&mut self, qh: &QueueHandle<Self>) -> Result<(), Box<dyn Error>> {
        if self.start_menu.is_some() {
            self.close_start_menu();
            return Ok(());
        }
        let menu = {
            let view = self.view();
            create_layer_surface(
                &self.compositor,
                &self.shm,
                &self.layer_shell,
                &self.glass_manager,
                &view,
                SurfaceRole::StartMenu,
                qh,
            )?
        };
        self.start_menu = Some(menu);
        Ok(())
    }

    fn open_launcher(&self, index: usize) {
        let Some(app) = self.apps.get(index) else {
            return;
        };

        if let Some(executable) = &app.executable {
            let mut command = Command::new(executable);
            command
                .args(&app.args)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            if app.desktop_id == "essential-settings" && unsafe { libc::geteuid() } == 0 {
                command.env("ESSENTIAL_ALLOW_ROOT", "1");
            }
            unsafe {
                command.pre_exec(|| {
                    if libc::setsid() == -1 {
                        Err(std::io::Error::last_os_error())
                    } else {
                        Ok(())
                    }
                });
            }
            if let Err(error) = command.spawn() {
                eprintln!("could not launch {}: {error}", app.name);
            }
            return;
        }

        if let Some(desktop_file) = &app.desktop_file {
            if Command::new("gio")
                .arg("launch")
                .arg(desktop_file)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .is_ok()
            {
                return;
            }
            if Command::new("gtk-launch")
                .arg(&app.desktop_id)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .is_ok()
            {
                return;
            }
        }
        eprintln!("no desktop launcher is available for {}", app.name);
    }

    fn open_settings(&self) -> bool {
        if let Some(index) = self
            .apps
            .iter()
            .position(|app| app.desktop_id == "essential-settings")
        {
            self.open_launcher(index);
            return true;
        }
        let Some(executable) = find_binary("essential-settings") else {
            return false;
        };
        let mut command = Command::new(executable);
        command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        if unsafe { libc::geteuid() } == 0 {
            command.env("ESSENTIAL_ALLOW_ROOT", "1");
        }
        unsafe {
            command.pre_exec(|| {
                if libc::setsid() == -1 {
                    Err(std::io::Error::last_os_error())
                } else {
                    Ok(())
                }
            });
        }
        command.spawn().is_ok()
    }

    fn wifi_action(&self) {
        if command_exists("nmcli") {
            let _ = spawn_detached("nmcli", &["radio", "wifi", "toggle"]);
        } else if !self.open_settings() {
            eprintln!("no Wi-Fi control is available");
        }
    }

    fn sound_action(&self) {
        if command_exists("wpctl") {
            let _ = spawn_detached("wpctl", &["set-mute", "@DEFAULT_AUDIO_SINK@", "toggle"]);
        } else if command_exists("pactl") {
            let _ = spawn_detached("pactl", &["set-sink-mute", "@DEFAULT_SINK@", "toggle"]);
        } else if !self.open_settings() {
            eprintln!("no sound control is available");
        }
    }

    fn run_power_action(&self, action: PowerAction) {
        match action {
            PowerAction::Lock => {
                let _ = spawn_detached("loginctl", &["lock-session"]);
            }
            PowerAction::LogOut => {
                if let Some(session) = std::env::var_os("XDG_SESSION_ID") {
                    let session = session.to_string_lossy().into_owned();
                    let _ = spawn_detached("loginctl", &["terminate-session", &session]);
                } else {
                    eprintln!("no XDG_SESSION_ID is available for log out");
                }
            }
            PowerAction::Suspend => {
                let _ = spawn_detached("systemctl", &["suspend"]);
            }
            PowerAction::Restart => {
                let _ = spawn_detached("systemctl", &["reboot"]);
            }
            PowerAction::PowerOff => {
                let _ = spawn_detached("systemctl", &["poweroff"]);
            }
        }
    }

    fn clear_hover(&mut self, role: Option<SurfaceRole>, qh: &QueueHandle<Self>) {
        let had_hover = self.hovered_dock.is_some()
            || self.hovered_tray.is_some()
            || self.hovered_menu.is_some()
            || self.hovered_sidebar.is_some()
            || self.hovered_power.is_some();
        self.hovered_dock = None;
        self.hovered_tray = None;
        self.hovered_menu = None;
        self.hovered_sidebar = None;
        self.hovered_power = None;
        if had_hover && let Some(role) = role {
            self.redraw(role, qh);
        }
    }

    fn update_hover(&mut self, qh: &QueueHandle<Self>) {
        let x = self.pointer_position.0.max(0.0) as u32;
        let y = self.pointer_position.1.max(0.0) as u32;
        let mut dock = None;
        let mut tray = None;
        let mut menu = None;
        let mut sidebar = None;
        let mut power = None;
        match self.pointer_target {
            Some(SurfaceRole::Dock) => {
                let (width, height) = (self.dock.width, self.dock.height);
                if !dock_is_dot(width, height) {
                    dock = dock_app_at(x, y, width, height, self.apps.len());
                    tray = if dock.is_none() {
                        dock_tray_at(x, y, width, height)
                    } else {
                        None
                    };
                }
            }
            Some(SurfaceRole::StartMenu) => {
                if let Some(menu_surface) = &self.start_menu {
                    let (width, height) = (menu_surface.width, menu_surface.height);
                    sidebar = menu_sidebar_at(x, y, height);
                    power = if self.power_open {
                        menu_power_row_at(x, y, width)
                    } else {
                        None
                    };
                    if sidebar.is_none() && !self.power_open {
                        let filtered = menu_filtered_indices(&self.apps, &self.query);
                        menu = menu_app_at(x, y, width, height, filtered.len());
                    }
                }
            }
            _ => {}
        }
        let changed = self.hovered_dock != dock
            || self.hovered_tray != tray
            || self.hovered_menu != menu
            || self.hovered_sidebar != sidebar
            || self.hovered_power != power;
        self.hovered_dock = dock;
        self.hovered_tray = tray;
        self.hovered_menu = menu;
        self.hovered_sidebar = sidebar;
        self.hovered_power = power;
        if changed {
            match self.pointer_target {
                Some(SurfaceRole::Dock) => self.redraw(SurfaceRole::Dock, qh),
                Some(SurfaceRole::StartMenu) => self.redraw(SurfaceRole::StartMenu, qh),
                _ => {}
            }
        }
    }

    fn on_click(&mut self, role: SurfaceRole, x: f64, y: f64, qh: &QueueHandle<Self>) {
        let x = x.max(0.0) as u32;
        let y = y.max(0.0) as u32;
        match role {
            SurfaceRole::Desktop => {
                if self.start_menu.is_some() {
                    self.close_start_menu();
                    return;
                }
                let Some(index) = desktop_icon_at(x, y, self.apps.len()) else {
                    return;
                };
                let now = Instant::now();
                let is_double = self.last_desktop_click.is_some_and(|(previous, at)| {
                    previous == index && now.duration_since(at) <= Duration::from_millis(500)
                });
                self.last_desktop_click = Some((index, now));
                if is_double {
                    self.last_desktop_click = None;
                    self.open_launcher(index);
                }
            }
            SurfaceRole::Dock => {
                let (width, height) = (self.dock.width, self.dock.height);
                if dock_is_dot(width, height) {
                    return;
                }
                if dock_start_at(x, y, width, height) {
                    if let Err(error) = self.toggle_start_menu(qh) {
                        eprintln!("could not toggle the start menu: {error}");
                    }
                    return;
                }
                if let Some(index) = dock_tray_at(x, y, width, height) {
                    if self.start_menu.is_some() {
                        self.close_start_menu();
                    }
                    match index {
                        0 => self.wifi_action(),
                        _ => self.sound_action(),
                    }
                    return;
                }
                if let Some(index) = dock_app_at(x, y, width, height, self.apps.len()) {
                    if self.start_menu.is_some() {
                        self.close_start_menu();
                    }
                    self.open_launcher(index);
                }
            }
            SurfaceRole::StartMenu => {
                let Some(menu) = &self.start_menu else {
                    return;
                };
                let (width, height) = (menu.width, menu.height);
                if let Some(action) = menu_sidebar_at(x, y, height) {
                    match action {
                        SidebarAction::Power => {
                            self.power_open = !self.power_open;
                            self.hovered_menu = None;
                            self.hovered_power = None;
                            self.redraw(SurfaceRole::StartMenu, qh);
                        }
                        SidebarAction::Gear => {
                            self.open_settings();
                            self.close_start_menu();
                        }
                        SidebarAction::Wifi => self.wifi_action(),
                        SidebarAction::Sound => self.sound_action(),
                    }
                    return;
                }
                if self.power_open {
                    if let Some(index) = menu_power_row_at(x, y, width) {
                        self.run_power_action(PowerAction::ALL[index]);
                        self.close_start_menu();
                    }
                    return;
                }
                let filtered = menu_filtered_indices(&self.apps, &self.query);
                if let Some(position) = menu_app_at(x, y, width, height, filtered.len()) {
                    if let Some(&index) = filtered.get(position) {
                        self.open_launcher(index);
                        self.close_start_menu();
                    }
                }
            }
        }
    }

    fn handle_key(&mut self, key: u32, qh: &QueueHandle<Self>) {
        if self.start_menu.is_none() {
            return;
        }
        let Some(xkb_state) = self.xkb_state.as_ref() else {
            return;
        };
        let keycode = key.into();
        let sym = xkb_state.key_get_one_sym(keycode);
        if sym == xkbcommon::xkb::Keysym::Escape {
            self.close_start_menu();
            return;
        }
        if self.power_open {
            return;
        }
        if sym == xkbcommon::xkb::Keysym::BackSpace {
            self.query.pop();
            self.hovered_menu = None;
            self.redraw(SurfaceRole::StartMenu, qh);
            return;
        }
        if sym == xkbcommon::xkb::Keysym::Return {
            let filtered = menu_filtered_indices(&self.apps, &self.query);
            if let Some(&index) = filtered.first() {
                self.open_launcher(index);
                self.close_start_menu();
            }
            return;
        }
        let text = xkb_state.key_get_utf8(keycode);
        if !text.is_empty()
            && text.chars().all(|character| !character.is_control())
            && self.query.chars().count() < 64
        {
            self.query.push_str(&text);
            self.hovered_menu = None;
            self.redraw(SurfaceRole::StartMenu, qh);
        }
    }
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Shell {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<zwlr_layer_surface_v1::ZwlrLayerSurfaceV1, SurfaceRole> for Shell {
    fn event(
        state: &mut Self,
        layer: &zwlr_layer_surface_v1::ZwlrLayerSurfaceV1,
        event: zwlr_layer_surface_v1::Event,
        role: &SurfaceRole,
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        match event {
            zwlr_layer_surface_v1::Event::Configure {
                serial,
                width,
                height,
                ..
            } => {
                layer.ack_configure(serial);
                let needs_resize = width > 0
                    && height > 0
                    && state
                        .surface(*role)
                        .is_some_and(|item| item.width != width || item.height != height);
                if needs_resize {
                    if let Err(error) = state.resize_surface(*role, width, height, qh) {
                        eprintln!("could not resize shell surface: {error}");
                        state.attach(*role);
                    }
                } else {
                    state.attach(*role);
                }
            }
            zwlr_layer_surface_v1::Event::Closed => {
                if *role == SurfaceRole::Desktop {
                    state.running = false;
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_pointer::WlPointer, ()> for Shell {
    fn event(
        state: &mut Self,
        _: &wl_pointer::WlPointer,
        event: wl_pointer::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        match event {
            wl_pointer::Event::Enter {
                surface,
                surface_x,
                surface_y,
                ..
            } => {
                state.pointer_target = state.role_for_surface(&surface);
                state.pointer_position = (surface_x, surface_y);
                state.update_hover(qh);
            }
            wl_pointer::Event::Leave { .. } => {
                let old_target = state.pointer_target.take();
                state.clear_hover(old_target, qh);
            }
            wl_pointer::Event::Motion {
                surface_x,
                surface_y,
                ..
            } => {
                state.pointer_position = (surface_x, surface_y);
                if let Some(press) = &mut state.press {
                    if (surface_x - press.x).abs() + (surface_y - press.y).abs() > 8.0 {
                        press.moved = true;
                    }
                }
                state.update_hover(qh);
            }
            wl_pointer::Event::Button {
                button,
                state: button_state,
                ..
            } if button == 0x110 => match button_state {
                WEnum::Value(wl_pointer::ButtonState::Pressed) => {
                    state.press = state.pointer_target.map(|role| Press {
                        role,
                        x: state.pointer_position.0,
                        y: state.pointer_position.1,
                        moved: false,
                    });
                }
                WEnum::Value(wl_pointer::ButtonState::Released) => {
                    if let Some(press) = state.press.take()
                        && !press.moved
                        && state.pointer_target == Some(press.role)
                    {
                        state.on_click(press.role, press.x, press.y, qh);
                    }
                }
                WEnum::Unknown(_) => state.press = None,
                WEnum::Value(_) => {}
            },
            _ => {}
        }
    }
}

impl Dispatch<wl_keyboard::WlKeyboard, ()> for Shell {
    fn event(
        state: &mut Self,
        _: &wl_keyboard::WlKeyboard,
        event: wl_keyboard::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        match event {
            wl_keyboard::Event::Keymap { format, fd, .. } => {
                let mut content = String::new();
                let mut file = fs::File::from(fd);
                if file.read_to_string(&mut content).is_err() {
                    return;
                }
                while content.ends_with('\0') {
                    content.pop();
                }
                let is_xkb = matches!(format, WEnum::Value(wl_keyboard::KeymapFormat::XkbV1));
                if !is_xkb {
                    return;
                }
                let context = xkbcommon::xkb::Context::new(xkbcommon::xkb::CONTEXT_NO_FLAGS);
                let Some(keymap) = xkbcommon::xkb::Keymap::new_from_string(
                    &context,
                    content,
                    xkbcommon::xkb::KEYMAP_FORMAT_TEXT_V1,
                    xkbcommon::xkb::KEYMAP_COMPILE_NO_FLAGS,
                ) else {
                    return;
                };
                state.xkb_state = Some(xkbcommon::xkb::State::new(&keymap));
                state._xkb_context = Some(context);
            }
            wl_keyboard::Event::Key {
                key,
                state: key_state,
                ..
            } => {
                let WEnum::Value(key_state) = key_state else {
                    return;
                };
                let direction = match key_state {
                    wl_keyboard::KeyState::Pressed => xkbcommon::xkb::KeyDirection::Down,
                    wl_keyboard::KeyState::Released => xkbcommon::xkb::KeyDirection::Up,
                    _ => return,
                };
                let Some(xkb_state) = state.xkb_state.as_mut() else {
                    return;
                };
                xkb_state.update_key(key.into(), direction);
                if key_state == wl_keyboard::KeyState::Pressed {
                    state.handle_key(key, qh);
                }
            }
            wl_keyboard::Event::Modifiers {
                mods_depressed,
                mods_latched,
                mods_locked,
                group,
                ..
            } => {
                if let Some(xkb_state) = state.xkb_state.as_mut() {
                    xkb_state.update_mask(mods_depressed, mods_latched, mods_locked, 0, 0, group);
                }
            }
            _ => {}
        }
    }
}

delegate_noop!(Shell: ignore wl_compositor::WlCompositor);
delegate_noop!(Shell: ignore wl_shm::WlShm);
delegate_noop!(Shell: ignore wl_shm_pool::WlShmPool);
delegate_noop!(Shell: ignore wl_buffer::WlBuffer);
delegate_noop!(Shell: ignore wl_surface::WlSurface);
delegate_noop!(Shell: ignore wl_seat::WlSeat);
delegate_noop!(Shell: ignore zwlr_layer_shell_v1::ZwlrLayerShellV1);
delegate_noop!(Shell: ignore EssentialGlassManagerV1);
delegate_noop!(Shell: ignore EssentialGlassSurfaceV1);

fn main() -> Result<(), Box<dyn Error>> {
    let connection = Connection::connect_to_env()?;
    let (globals, mut event_queue) = registry_queue_init::<Shell>(&connection)?;
    let qh = event_queue.handle();

    let compositor = globals.bind::<wl_compositor::WlCompositor, _, _>(&qh, 1..=4, ())?;
    let shm = globals.bind::<wl_shm::WlShm, _, _>(&qh, 1..=1, ())?;
    let glass_manager = globals.bind::<EssentialGlassManagerV1, _, _>(&qh, 1..=1, ())?;
    let layer_shell =
        globals.bind::<zwlr_layer_shell_v1::ZwlrLayerShellV1, _, _>(&qh, 1..=4, ())?;
    let seat = globals.bind::<wl_seat::WlSeat, _, _>(&qh, 1..=8, ())?;
    let pointer = seat.get_pointer(&qh, ());
    let keyboard = seat.get_keyboard(&qh, ());

    let apps = load_launchers();
    let initial_view = ViewData {
        apps: &apps,
        filtered: (0..apps.len()).collect(),
        query: "",
        power_open: false,
        hovered_dock: None,
        hovered_tray: None,
        hovered_menu: None,
        hovered_sidebar: None,
        hovered_power: None,
    };
    let desktop = create_layer_surface(
        &compositor,
        &shm,
        &layer_shell,
        &glass_manager,
        &initial_view,
        SurfaceRole::Desktop,
        &qh,
    )?;
    let dock = create_layer_surface(
        &compositor,
        &shm,
        &layer_shell,
        &glass_manager,
        &initial_view,
        SurfaceRole::Dock,
        &qh,
    )?;
    let mut shell = Shell {
        compositor,
        shm,
        glass_manager,
        layer_shell,
        _seat: seat,
        _pointer: pointer,
        _keyboard: keyboard,
        desktop,
        dock,
        start_menu: None,
        apps,
        pointer_target: None,
        pointer_position: (0.0, 0.0),
        press: None,
        last_desktop_click: None,
        hovered_dock: None,
        hovered_tray: None,
        hovered_menu: None,
        hovered_sidebar: None,
        hovered_power: None,
        query: String::new(),
        power_open: false,
        xkb_state: None,
        _xkb_context: None,
        running: true,
    };

    let icon_count = shell
        .apps
        .iter()
        .filter(|app| app.icon_path.is_some())
        .count();
    eprintln!(
        "Essential shell started with {} launchers ({} icons resolved); double-click desktop items, click dock items, drag the dock, right-click its logo for dot mode",
        shell.apps.len(),
        icon_count
    );
    let mut clock = local_time();
    while shell.running {
        event_queue.flush()?;
        let Some(guard) = event_queue.prepare_read() else {
            event_queue.dispatch_pending(&mut shell)?;
            continue;
        };
        let mut poll_fd = libc::pollfd {
            fd: guard.connection_fd().as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        let ready = unsafe { libc::poll(&mut poll_fd, 1, 1000) };
        if ready > 0 {
            match guard.read() {
                Ok(_) => {}
                Err(wayland_client::backend::WaylandError::Io(error))
                    if error.kind() == std::io::ErrorKind::WouldBlock => {}
                Err(error) => return Err(error.into()),
            }
        } else {
            drop(guard);
        }
        event_queue.dispatch_pending(&mut shell)?;
        let now = local_time();
        if shell.running && now != clock {
            clock = now;
            shell.redraw(SurfaceRole::Dock, &qh);
        }
    }
    Ok(())
}

fn create_layer_surface(
    compositor: &wl_compositor::WlCompositor,
    shm: &wl_shm::WlShm,
    layer_shell: &zwlr_layer_shell_v1::ZwlrLayerShellV1,
    glass_manager: &EssentialGlassManagerV1,
    view: &ViewData<'_>,
    role: SurfaceRole,
    qh: &QueueHandle<Shell>,
) -> Result<ShellSurface, Box<dyn Error>> {
    let (width, height, layer_kind, namespace, anchor, margins, material, keyboard) = match role {
        SurfaceRole::Desktop => (
            OUTPUT_WIDTH,
            OUTPUT_HEIGHT,
            zwlr_layer_shell_v1::Layer::Background,
            "essential-desktop",
            zwlr_layer_surface_v1::Anchor::Top
                | zwlr_layer_surface_v1::Anchor::Right
                | zwlr_layer_surface_v1::Anchor::Bottom
                | zwlr_layer_surface_v1::Anchor::Left,
            (0, 0, 0, 0),
            None,
            zwlr_layer_surface_v1::KeyboardInteractivity::None,
        ),
        SurfaceRole::Dock => (
            DOCK_WIDTH,
            DOCK_HEIGHT,
            zwlr_layer_shell_v1::Layer::Top,
            "essential-dock",
            zwlr_layer_surface_v1::Anchor::Bottom,
            (0, 0, 12, 0),
            Some("dock"),
            zwlr_layer_surface_v1::KeyboardInteractivity::None,
        ),
        SurfaceRole::StartMenu => (
            MENU_WIDTH,
            MENU_HEIGHT,
            zwlr_layer_shell_v1::Layer::Top,
            "essential-start-menu",
            zwlr_layer_surface_v1::Anchor::Bottom | zwlr_layer_surface_v1::Anchor::Left,
            (0, 0, 128, 12),
            Some("floating-menu"),
            zwlr_layer_surface_v1::KeyboardInteractivity::Exclusive,
        ),
    };

    let surface = compositor.create_surface(qh, ());
    let layer =
        layer_shell.get_layer_surface(&surface, None, layer_kind, namespace.to_owned(), qh, role);
    layer.set_size(width, height);
    layer.set_anchor(anchor);
    layer.set_margin(margins.0, margins.1, margins.2, margins.3);
    layer.set_exclusive_zone(0);
    layer.set_keyboard_interactivity(keyboard);

    let (file, pool, buffer) = build_buffer(shm, role, width, height, view, qh)?;
    let glass = material.map(|name| {
        let glass = glass_manager.get_surface(&surface, qh, ());
        glass.set_material(name.to_owned());
        glass
    });
    surface.commit();

    Ok(ShellSurface {
        surface,
        buffer,
        _pool: pool,
        _file: file,
        layer,
        glass,
        width,
        height,
    })
}

fn build_buffer(
    shm: &wl_shm::WlShm,
    role: SurfaceRole,
    width: u32,
    height: u32,
    view: &ViewData<'_>,
    qh: &QueueHandle<Shell>,
) -> Result<(fs::File, wl_shm_pool::WlShmPool, wl_buffer::WlBuffer), Box<dyn Error>> {
    let mut canvas = Canvas::new(width, height);
    match role {
        SurfaceRole::Desktop => draw_desktop(&mut canvas, view.apps),
        SurfaceRole::Dock => draw_dock(&mut canvas, view),
        SurfaceRole::StartMenu => draw_start_menu(&mut canvas, view),
    }
    let mut file = tempfile::tempfile()?;
    for pixel in &canvas.pixels {
        file.write_all(&pixel.to_ne_bytes())?;
    }
    file.flush()?;
    let pool = shm.create_pool(file.as_fd(), (width * height * 4) as i32, qh, ());
    let buffer = pool.create_buffer(
        0,
        width as i32,
        height as i32,
        (width * 4) as i32,
        wl_shm::Format::Argb8888,
        qh,
        (),
    );
    Ok((file, pool, buffer))
}

fn load_launchers() -> Vec<Launcher> {
    let mut apps = Vec::new();
    let mut seen = HashSet::new();
    for path in freedesktop_desktop_entry::Iter::new(freedesktop_desktop_entry::default_paths()) {
        if path.extension().is_none_or(|ext| ext != "desktop") {
            continue;
        }
        let Some(app) = parse_launcher(&path) else {
            continue;
        };
        let id = app.desktop_id.to_ascii_lowercase();
        let name = app.name.to_ascii_lowercase();
        if id.contains("systemsettings")
            || id.starts_with("kcm_")
            || name == "system settings"
            || name == "essential settings"
        {
            continue;
        }
        if seen.insert(id) {
            apps.push(app);
        }
    }

    if let Some(executable) = find_binary("essential-settings") {
        apps.push(Launcher {
            name: "System Settings".into(),
            desktop_id: "essential-settings".into(),
            desktop_file: None,
            executable: Some(executable),
            args: Vec::new(),
            icon_path: resolve_icon("preferences-system")
                .or_else(|| resolve_icon("settings")),
        });
    }

    if let Some(executable) = vitrine_binary() {
        apps.push(Launcher {
            name: "Vitrine".into(),
            desktop_id: "vitrine".into(),
            desktop_file: None,
            executable: Some(executable),
            args: Vec::new(),
            icon_path: workspace_file("old/Vitrine/assets/vitrine.png")
                .or_else(|| resolve_icon("vitrine")),
        });
    }

    apps.sort_by_key(|app| app_sort_key(app));
    apps.truncate(40);

    if apps.is_empty() && command_exists("foot") {
        apps.push(Launcher {
            name: "Terminal".into(),
            desktop_id: "foot".into(),
            desktop_file: None,
            executable: Some("foot".into()),
            args: Vec::new(),
            icon_path: resolve_icon("foot"),
        });
    }
    apps
}

fn app_sort_key(app: &Launcher) -> (u8, String) {
    let id = app.desktop_id.to_ascii_lowercase();
    let name = app.name.to_ascii_lowercase();
    let rank = if id == "essential-settings" {
        0
    } else if id == "vitrine" {
        1
    } else if name.contains("firefox") || name.contains("chromium") || name.contains("chrome") {
        2
    } else if name.contains("dolphin") || name.contains("nautilus") || name.contains("thunar") || name.contains("files") {
        3
    } else if name.contains("terminal") || name.contains("foot") || name.contains("konsole") {
        4
    } else if name.contains("kate") || name.contains("gedit") || name.contains("editor") {
        5
    } else if name.contains("software") || name.contains("discover") {
        6
    } else if name.contains("settings") {
        7
    } else {
        10
    };
    (rank, name)
}

fn workspace_file(relative: &str) -> Option<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let candidate = root.join(relative);
    candidate.is_file().then_some(candidate)
}

fn find_binary(name: &str) -> Option<String> {
    if let Ok(executable) = std::env::current_exe() {
        let sibling = executable.with_file_name(name);
        if sibling.is_file() {
            return Some(sibling.to_string_lossy().into_owned());
        }
    }
    if let Some(path) = workspace_file(&format!("target/debug/{name}")) {
        return Some(path.to_string_lossy().into_owned());
    }
    command_exists(name).then(|| name.to_owned())
}

fn vitrine_binary() -> Option<String> {
    workspace_file("old/Vitrine/target/debug/vitrine")
        .or_else(|| workspace_file("old/Vitrine/target/release/vitrine"))
        .map(|path| path.to_string_lossy().into_owned())
        .or_else(|| command_exists("vitrine").then(|| "vitrine".to_owned()))
}

fn parse_launcher(path: &Path) -> Option<Launcher> {
    let parsed = DesktopEntry::from_path(path, None::<&[&str]>).ok()?;
    if parsed.desktop_entry("Type") != Some("Application")
        || parsed.desktop_entry("Hidden") == Some("true")
        || parsed.desktop_entry("NoDisplay") == Some("true")
    {
        return None;
    }
    if let Some(try_exec) = parsed
        .desktop_entry("TryExec")
        .map(str::trim)
        .filter(|value| !value.is_empty())
        && !program_exists(try_exec)
    {
        return None;
    }
    let args = parsed.parse_exec().ok()?;
    let program = args.first().cloned()?;
    if !program_exists(&program) {
        return None;
    }
    let name = parsed
        .name::<&str>(&[])
        .filter(|value| !value.trim().is_empty())?
        .into_owned();
    let desktop_id = parsed.id().to_owned();
    let icon_path = parsed
        .desktop_entry("Icon")
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .and_then(resolve_icon);
    Some(Launcher {
        name,
        desktop_id,
        desktop_file: Some(path.to_path_buf()),
        executable: Some(program),
        args: args[1..].to_vec(),
        icon_path,
    })
}

fn program_exists(program: &str) -> bool {
    if program.is_empty() {
        return false;
    }
    let path = Path::new(program);
    if path.is_absolute() {
        return path.is_file();
    }
    command_exists(program)
}

fn data_roots() -> Vec<PathBuf> {
    let data_home = std::env::var_os("XDG_DATA_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .filter(|value| !value.is_empty())
                .map(|home| PathBuf::from(home).join(".local/share"))
        });
    let mut roots = data_home.into_iter().collect::<Vec<_>>();
    if let Some(value) = std::env::var_os("XDG_DATA_DIRS").filter(|value| !value.is_empty()) {
        roots.extend(std::env::split_paths(&value));
    }
    for fallback in ["/usr/local/share", "/usr/share"] {
        let fallback = PathBuf::from(fallback);
        if !roots.contains(&fallback) {
            roots.push(fallback);
        }
    }
    roots
}

fn icon_themes() -> Vec<String> {
    [
        "hicolor",
        "Adwaita",
        "AdwaitaLegacy",
        "gnome",
        "Papirus",
        "Papirus-Dark",
        "breeze",
        "breeze-dark",
        "oxygen",
        "Tango",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect()
}

fn theme_subdirs(theme_root: &Path) -> Vec<String> {
    let mut dirs: Vec<String> = Vec::new();
    if let Ok(text) = fs::read_to_string(theme_root.join("index.theme")) {
        for line in text.lines() {
            let line = line.trim();
            if let Some(value) = line.strip_prefix("Directories=") {
                for dir in value.split(',') {
                    let dir = dir.trim();
                    if !dir.is_empty() && !dirs.iter().any(|known| known == dir) {
                        dirs.push(dir.to_owned());
                    }
                }
            }
        }
    }
    for dir in [
        "scalable/apps",
        "scalable/legacy",
        "scalable/status",
        "512x512/apps",
        "256x256/apps",
        "128x128/apps",
        "96x96/apps",
        "64x64/apps",
        "48x48/apps",
        "32x32/apps",
        "24x24/apps",
        "16x16/apps",
        "symbolic/apps",
        "symbolic/legacy",
        "symbolic/status",
        "48x48/status",
        "32x32/status",
        "24x24/status",
        "16x16/status",
    ] {
        if !dirs.iter().any(|known| known == dir) {
            dirs.push(dir.to_owned());
        }
    }
    let score = |dir: &str| -> i32 {
        let mut score = 0;
        if dir.contains("scalable") {
            score += 600;
        }
        if dir.contains("/apps") {
            score += 120;
        } else if dir.contains("/legacy") {
            score += 90;
        } else if dir.contains("/status") {
            score += 70;
        } else if dir.contains("/mimetypes") || dir.contains("/devices") {
            score += 40;
        }
        if dir.contains("symbolic") {
            score -= 250;
        }
        let number: Option<i32> = dir
            .split('/')
            .next()
            .and_then(|part| part.split('x').next())
            .and_then(|part| part.parse().ok());
        if let Some(size) = number {
            score += 100 - (size - 96).abs() / 2;
        }
        score
    };
    dirs.sort_by_key(|dir| std::cmp::Reverse(score(dir)));
    dirs
}

fn icon_names(icon: &str) -> Vec<String> {
    if icon.ends_with(".svg") || icon.ends_with(".png") {
        return vec![icon.to_owned()];
    }
    vec![format!("{icon}.svg"), format!("{icon}.png")]
}

fn symbolic_names(icon: &str) -> Vec<String> {
    if icon.ends_with(".svg") || icon.ends_with(".png") {
        return Vec::new();
    }
    vec![
        format!("{icon}-symbolic.svg"),
        format!("{icon}-symbolic.png"),
        format!("{icon}.svg"),
        format!("{icon}.png"),
    ]
}

fn resolve_icon(icon: &str) -> Option<PathBuf> {
    let icon_path = Path::new(icon);
    if icon_path.is_absolute() && icon_path.is_file() {
        return Some(icon_path.to_path_buf());
    }
    let themes = icon_themes();
    let names = icon_names(icon);
    let symbolic = symbolic_names(icon);
    let mut symbolic_fallback: Option<PathBuf> = None;
    for root in data_roots() {
        let icons_root = root.join("icons");
        for theme in &themes {
            let theme_root = icons_root.join(theme);
            if !theme_root.is_dir() {
                continue;
            }
            for dir in theme_subdirs(&theme_root) {
                for name in &names {
                    let candidate = theme_root.join(&dir).join(name);
                    if candidate.is_file() {
                        return Some(candidate);
                    }
                }
                if symbolic_fallback.is_none() && dir.contains("symbolic") {
                    for name in &symbolic {
                        let candidate = theme_root.join(&dir).join(name);
                        if candidate.is_file() {
                            symbolic_fallback = Some(candidate);
                            break;
                        }
                    }
                }
            }
            for name in &names {
                let candidate = theme_root.join(name);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
        for name in [
            icon.to_owned(),
            format!("{icon}.png"),
            format!("{icon}.svg"),
        ] {
            let candidate = root.join("pixmaps").join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    symbolic_fallback
}

fn command_exists(command: &str) -> bool {
    std::env::var("PATH")
        .unwrap_or_default()
        .split(':')
        .any(|directory| Path::new(directory).join(command).is_file())
}

fn spawn_detached(program: &str, args: &[&str]) -> std::io::Result<()> {
    Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
}

fn font() -> FontArc {
    static FONT: OnceLock<FontArc> = OnceLock::new();
    FONT.get_or_init(|| FontArc::try_from_slice(FONT_BYTES).expect("bundled Inter font is valid"))
        .clone()
}

fn text_width(text: &str, size: f32) -> f32 {
    let font = font();
    let scaled = font.as_scaled(PxScale::from(size));
    text.chars()
        .map(|character| scaled.h_advance(font.glyph_id(character)))
        .sum()
}

fn fit_text(text: &str, size: f32, max_width: f32) -> String {
    if text_width(text, size) <= max_width {
        return text.to_owned();
    }
    let font = font();
    let scaled = font.as_scaled(PxScale::from(size));
    let ellipsis = '…';
    let mut result = String::new();
    for character in text.chars() {
        let mut candidate = result.clone();
        candidate.push(character);
        candidate.push(ellipsis);
        let width: f32 = candidate
            .chars()
            .map(|item| scaled.h_advance(font.glyph_id(item)))
            .sum();
        if width > max_width {
            break;
        }
        result.push(character);
    }
    result.push(ellipsis);
    result
}

struct Canvas {
    width: u32,
    height: u32,
    pixels: Vec<u32>,
}

impl Canvas {
    fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            pixels: vec![0; (width * height) as usize],
        }
    }

    fn paint(&mut self, x: i32, y: i32, rgba: [u8; 4]) {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            return;
        }
        let source_alpha = rgba[3] as f32 / 255.0;
        if source_alpha <= 0.0 {
            return;
        }
        let index = (y as u32 * self.width + x as u32) as usize;
        let destination = self.pixels[index];
        let destination_alpha = ((destination >> 24) & 0xff) as f32 / 255.0;
        let destination_red = ((destination >> 16) & 0xff) as f32 / 255.0;
        let destination_green = ((destination >> 8) & 0xff) as f32 / 255.0;
        let destination_blue = (destination & 0xff) as f32 / 255.0;
        let keep = 1.0 - source_alpha;
        let alpha = source_alpha + destination_alpha * keep;
        let red = rgba[0] as f32 / 255.0 * source_alpha + destination_red * keep;
        let green = rgba[1] as f32 / 255.0 * source_alpha + destination_green * keep;
        let blue = rgba[2] as f32 / 255.0 * source_alpha + destination_blue * keep;
        self.pixels[index] = ((alpha * 255.0).round() as u32) << 24
            | ((red * 255.0).round() as u32) << 16
            | ((green * 255.0).round() as u32) << 8
            | (blue * 255.0).round() as u32;
    }

    fn rect(&mut self, x: i32, y: i32, width: i32, height: i32, color: [u8; 4]) {
        for py in y.max(0)..y.saturating_add(height).min(self.height as i32) {
            for px in x.max(0)..x.saturating_add(width).min(self.width as i32) {
                self.paint(px, py, color);
            }
        }
    }

    fn round_rect(&mut self, x: f32, y: f32, width: f32, height: f32, radius: f32, color: [u8; 4]) {
        if width <= 0.0 || height <= 0.0 {
            return;
        }
        let radius = radius.clamp(0.0, width.min(height) * 0.5);
        let left = x.floor() as i32;
        let top = y.floor() as i32;
        let right = (x + width).ceil() as i32;
        let bottom = (y + height).ceil() as i32;
        let half_w = width * 0.5;
        let half_h = height * 0.5;
        let center_x = x + half_w;
        let center_y = y + half_h;
        for py in top..bottom {
            for px in left..right {
                let mut coverage = 0.0;
                for sy in [0.25_f32, 0.75_f32] {
                    for sx in [0.25_f32, 0.75_f32] {
                        let local_x = px as f32 + sx - center_x;
                        let local_y = py as f32 + sy - center_y;
                        let qx = local_x.abs() - (half_w - radius);
                        let qy = local_y.abs() - (half_h - radius);
                        let distance = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt()
                            + qx.max(qy).min(0.0)
                            - radius;
                        if distance <= 0.0 {
                            coverage += 0.25;
                        }
                    }
                }
                if coverage > 0.0 {
                    let mut shaded = color;
                    shaded[3] = (color[3] as f32 * coverage).round() as u8;
                    self.paint(px, py, shaded);
                }
            }
        }
    }

    fn text(
        &mut self,
        text: &str,
        x: f32,
        baseline: f32,
        size: f32,
        color: [u8; 4],
        max_width: f32,
    ) -> f32 {
        let fitted = fit_text(text, size, max_width);
        let font = font();
        let scale = PxScale::from(size);
        let scaled = font.as_scaled(scale);
        let mut caret = x;
        for character in fitted.chars() {
            let glyph_id = font.glyph_id(character);
            let glyph = glyph_id.with_scale_and_position(size, point(caret, baseline));
            if let Some(outline) = font.outline_glyph(glyph) {
                let bounds = outline.px_bounds();
                outline.draw(|gx, gy, coverage| {
                    if coverage <= 0.0 {
                        return;
                    }
                    let px = bounds.min.x as i32 + gx as i32;
                    let py = bounds.min.y as i32 + gy as i32;
                    let mut shaded = color;
                    shaded[3] = (color[3] as f32 * coverage).round() as u8;
                    self.paint(px, py, shaded);
                });
            }
            caret += scaled.h_advance(glyph_id);
        }
        caret - x
    }

    fn text_centered(
        &mut self,
        text: &str,
        center_x: f32,
        baseline: f32,
        size: f32,
        color: [u8; 4],
        max_width: f32,
    ) -> f32 {
        let fitted = fit_text(text, size, max_width);
        let width = text_width(&fitted, size);
        self.text(
            &fitted,
            center_x - width * 0.5,
            baseline,
            size,
            color,
            max_width,
        );
        width
    }
}

fn draw_svg_bytes(
    canvas: &mut Canvas,
    bytes: &[u8],
    x: i32,
    y: i32,
    width: u32,
    height: u32,
) -> bool {
    let Ok(tree) = resvg::usvg::Tree::from_data(bytes, &resvg::usvg::Options::default()) else {
        return false;
    };
    let Some(mut pixmap) = resvg::tiny_skia::Pixmap::new(width.max(1), height.max(1)) else {
        return false;
    };
    let tree_size = tree.size();
    let scale = (width as f32 / tree_size.width().max(1.0))
        .min(height as f32 / tree_size.height().max(1.0));
    let offset_x = (width as f32 - tree_size.width() * scale) * 0.5;
    let offset_y = (height as f32 - tree_size.height() * scale) * 0.5;
    let transform =
        resvg::tiny_skia::Transform::from_scale(scale, scale).post_translate(offset_x, offset_y);
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    for (index, pixel) in pixmap.pixels().iter().enumerate() {
        let alpha = pixel.alpha();
        if alpha == 0 {
            continue;
        }
        let px = x + (index as u32 % width.max(1)) as i32;
        let py = y + (index as u32 / width.max(1)) as i32;
        canvas.paint(px, py, [pixel.red(), pixel.green(), pixel.blue(), alpha]);
    }
    true
}

fn draw_icon_fallback(canvas: &mut Canvas, app: &Launcher, x: i32, y: i32, size: u32) {
    let size_f = size as f32;
    canvas.round_rect(
        x as f32,
        y as f32,
        size_f,
        size_f,
        size_f * 0.5,
        [255, 255, 255, 72],
    );
    let initial = app
        .name
        .chars()
        .find(|character| character.is_alphanumeric())
        .unwrap_or('?')
        .to_uppercase()
        .next()
        .unwrap_or('?')
        .to_string();
    let text_size = size_f * 0.5;
    let width = text_width(&initial, text_size);
    canvas.text(
        &initial,
        x as f32 + (size_f - width) * 0.5,
        y as f32 + size_f * 0.70,
        text_size,
        TEXT,
        size_f,
    );
}

fn draw_icon(canvas: &mut Canvas, app: &Launcher, x: i32, y: i32, size: u32) {
    let drawn = app.icon_path.as_ref().is_some_and(|path| {
        if path
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| extension.eq_ignore_ascii_case("svg"))
        {
            draw_svg_file(canvas, path, x, y, size)
        } else {
            draw_image_file(canvas, path, x, y, size)
        }
    });
    if !drawn {
        draw_icon_fallback(canvas, app, x, y, size);
    }
}

fn draw_image_file(canvas: &mut Canvas, path: &Path, x: i32, y: i32, size: u32) -> bool {
    let Ok(icon) = image::open(path) else {
        return false;
    };
    let rgba = icon.to_rgba8();
    let (icon_width, icon_height) = rgba.dimensions();
    if icon_width == 0 || icon_height == 0 {
        return false;
    }
    let scale = (size as f32 / icon_width as f32).min(size as f32 / icon_height as f32);
    let target_w = ((icon_width as f32 * scale).round() as u32).max(1);
    let target_h = ((icon_height as f32 * scale).round() as u32).max(1);
    let resized = image::imageops::resize(
        &rgba,
        target_w,
        target_h,
        image::imageops::FilterType::Lanczos3,
    );
    let offset_x = x + ((size.saturating_sub(target_w)) / 2) as i32;
    let offset_y = y + ((size.saturating_sub(target_h)) / 2) as i32;
    for (ix, iy, pixel) in resized.enumerate_pixels() {
        let alpha = pixel.0[3];
        if alpha > 0 {
            canvas.paint(
                offset_x + ix as i32,
                offset_y + iy as i32,
                [pixel.0[0], pixel.0[1], pixel.0[2], alpha],
            );
        }
    }
    true
}

fn draw_svg_file(canvas: &mut Canvas, path: &Path, x: i32, y: i32, size: u32) -> bool {
    let Ok(data) = fs::read(path) else {
        return false;
    };
    draw_svg_bytes(canvas, &data, x, y, size, size)
}

fn draw_desktop(canvas: &mut Canvas, apps: &[Launcher]) {
    let capacity = DESKTOP_COLS * DESKTOP_ROWS;
    for (index, app) in apps.iter().take(capacity).enumerate() {
        let column = index % DESKTOP_COLS;
        let row = index / DESKTOP_COLS;
        let cell_x = DESKTOP_X + column as u32 * DESKTOP_CELL_W;
        let cell_y = DESKTOP_Y + row as u32 * DESKTOP_CELL_H;
        draw_icon(canvas, app, (cell_x + 26) as i32, cell_y as i32, 52);
        let center_x = (cell_x + 52) as f32;
        let baseline = (cell_y + 72) as f32;
        canvas.text_centered(
            &app.name,
            center_x + 1.0,
            baseline + 1.0,
            12.0,
            [0, 0, 0, 150],
            104.0,
        );
        canvas.text_centered(&app.name, center_x, baseline, 12.0, TEXT, 104.0);
    }
}

fn dock_is_dot(width: u32, height: u32) -> bool {
    width <= 64 && height <= 64
}

fn dock_is_vertical(width: u32, height: u32) -> bool {
    !dock_is_dot(width, height) && height > width
}

fn dock_horizontal_step(width: u32) -> u32 {
    ((width.saturating_sub(104 + DOCK_RIGHT_ZONE)) / DOCK_APPS as u32).clamp(40, 86)
}

fn dock_vertical_step(height: u32) -> u32 {
    ((height.saturating_sub(104 + DOCK_VERTICAL_BOTTOM)) / DOCK_APPS as u32).clamp(40, 62)
}

fn dock_tray_centers(width: u32, height: u32) -> [(u32, u32); 2] {
    if dock_is_vertical(width, height) {
        [
            (width / 2 - 18, height.saturating_sub(112)),
            (width / 2 + 18, height.saturating_sub(112)),
        ]
    } else {
        [
            (width.saturating_sub(168), height / 2),
            (width.saturating_sub(136), height / 2),
        ]
    }
}

fn dock_tray_at(x: u32, y: u32, width: u32, height: u32) -> Option<usize> {
    if dock_is_dot(width, height) {
        return None;
    }
    for (index, (center_x, center_y)) in dock_tray_centers(width, height).iter().enumerate() {
        if x + 15 >= *center_x && x < center_x + 15 && y + 15 >= *center_y && y < center_y + 15 {
            return Some(index);
        }
    }
    None
}

fn local_time() -> (u8, u8, u8, u8) {
    unsafe {
        let now = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&now, &mut tm);
        (
            tm.tm_hour.clamp(0, 23) as u8,
            tm.tm_min.clamp(0, 59) as u8,
            tm.tm_mday.clamp(1, 31) as u8,
            (tm.tm_mon + 1).clamp(1, 12) as u8,
        )
    }
}

fn dock_start_at(x: u32, y: u32, width: u32, height: u32) -> bool {
    if dock_is_dot(width, height) {
        return false;
    }
    if dock_is_vertical(width, height) {
        y < 96 && x < width
    } else {
        x < 96 && y < height
    }
}

fn dock_app_at(x: u32, y: u32, width: u32, height: u32, app_count: usize) -> Option<usize> {
    if dock_is_dot(width, height) {
        return None;
    }
    let count = app_count.min(DOCK_APPS);
    if dock_is_vertical(width, height) {
        if y < 104
            || y >= height.saturating_sub(DOCK_VERTICAL_BOTTOM)
            || x < 4
            || x >= width.saturating_sub(4)
        {
            return None;
        }
        let step = dock_vertical_step(height);
        let relative = y - 104;
        let index = relative / step;
        if index as usize >= count || index >= DOCK_APPS as u32 {
            return None;
        }
        Some(index as usize)
    } else {
        if x < 104 || x >= width.saturating_sub(DOCK_RIGHT_ZONE) {
            return None;
        }
        let step = dock_horizontal_step(width);
        let relative = x - 104;
        let index = relative / step;
        if index as usize >= count || index >= DOCK_APPS as u32 {
            return None;
        }
        Some(index as usize)
    }
}

fn draw_dock(canvas: &mut Canvas, view: &ViewData<'_>) {
    let width = canvas.width;
    let height = canvas.height;
    if dock_is_dot(width, height) {
        let size = (width.min(height) * 62 / 100).max(28);
        draw_svg_bytes(
            canvas,
            DOT_SVG,
            ((width - size) / 2) as i32,
            ((height - size) / 2) as i32,
            size,
            size,
        );
        return;
    }
    let vertical = dock_is_vertical(width, height);
    let logo_w = if vertical { 32 } else { 32 };
    let logo_h = if vertical { 42 } else { 42 };
    let start_center_x = if vertical { width as f32 * 0.5 } else { 48.0 };
    let start_center_y = if vertical { 48.0 } else { height as f32 * 0.5 };
    draw_svg_bytes(
        canvas,
        LOGO_SVG,
        (start_center_x - logo_w as f32 * 0.5).round() as i32,
        (start_center_y - logo_h as f32 * 0.5).round() as i32,
        logo_w,
        logo_h,
    );
    if vertical {
        canvas.rect(16, 96, (width - 32) as i32, 1, SEPARATOR);
    } else {
        canvas.rect(96, 16, 1, (height - 32) as i32, SEPARATOR);
    }

    let count = view.apps.len().min(DOCK_APPS);
    for (index, app) in view.apps.iter().take(count).enumerate() {
        let hovered = view.hovered_dock == Some(index);
        let (slot_x, slot_y, slot_w, slot_h, icon_size) = if vertical {
            let step = dock_vertical_step(height);
            (
                6,
                104 + index as u32 * step,
                width.saturating_sub(12),
                step.saturating_sub(2),
                if hovered { 40 } else { 34 },
            )
        } else {
            let step = dock_horizontal_step(width);
            (
                104 + index as u32 * step,
                4,
                step.saturating_sub(2),
                height.saturating_sub(28),
                if hovered { 42 } else { 36 },
            )
        };
        if hovered {
            canvas.round_rect(
                slot_x as f32,
                slot_y as f32,
                slot_w as f32,
                slot_h as f32,
                16.0,
                [255, 255, 255, 30],
            );
        }
        let icon_x = slot_x as i32 + (slot_w as i32 - icon_size as i32) / 2;
        let icon_y = slot_y as i32 + (slot_h as i32 - icon_size as i32) / 2;
        draw_icon(canvas, app, icon_x, icon_y, icon_size);
    }

    let (wifi_center, sound_center) = {
        let centers = dock_tray_centers(width, height);
        (centers[0], centers[1])
    };
    if vertical {
        canvas.rect(16, height as i32 - 150, (width - 32) as i32, 1, SEPARATOR);
    } else {
        canvas.rect(width as i32 - 112, 20, 1, (height - 40) as i32, SEPARATOR);
    }
    for (index, icon, center) in [
        (0usize, WIFI_SVG, wifi_center),
        (1usize, SOUND_SVG, sound_center),
    ] {
        let hovered = view.hovered_tray == Some(index);
        if hovered {
            canvas.round_rect(
                center.0 as f32 - 16.0,
                center.1 as f32 - 16.0,
                32.0,
                32.0,
                10.0,
                [255, 255, 255, 30],
            );
        }
        draw_svg_bytes(
            canvas,
            icon,
            center.0 as i32 - 11,
            center.1 as i32 - 11,
            22,
            22,
        );
    }
    let (hour, minute, day, month) = local_time();
    let time = format!("{hour:02}:{minute:02}");
    let date = format!("{day:02}/{month:02}");
    if vertical {
        let center_x = width as f32 * 0.5;
        canvas.text_centered(&time, center_x, height as f32 - 62.0, 13.5, TEXT, 76.0);
        canvas.text_centered(
            &date,
            center_x,
            height as f32 - 42.0,
            11.0,
            TEXT_FAINT,
            76.0,
        );
    } else {
        let center_x = width as f32 - 62.0;
        canvas.text_centered(&time, center_x, height as f32 * 0.5 + 2.0, 14.5, TEXT, 76.0);
        canvas.text_centered(
            &date,
            center_x,
            height as f32 * 0.5 + 20.0,
            11.0,
            TEXT_FAINT,
            76.0,
        );
    }

    if let Some(index) = view.hovered_dock
        && let Some(app) = view.apps.get(index)
    {
        let text_size = 11.5;
        let max_width = (width as f32 - 24.0).max(40.0);
        let fitted = fit_text(&app.name, text_size, max_width);
        let label_width = text_width(&fitted, text_size);
        let pill_width = (label_width + 20.0).min(width as f32 - 12.0);
        let pill_height = 20.0;
        let pill_x = (width as f32 - pill_width) * 0.5;
        let pill_y = if vertical {
            height as f32 - 28.0
        } else {
            height as f32 - 24.0
        };
        canvas.round_rect(
            pill_x,
            pill_y,
            pill_width,
            pill_height,
            10.0,
            [8, 12, 22, 135],
        );
        canvas.text(
            &fitted,
            (width as f32 - label_width) * 0.5,
            pill_y + 14.0,
            text_size,
            TEXT,
            max_width,
        );
    }
}

fn draw_start_menu(canvas: &mut Canvas, view: &ViewData<'_>) {
    let width = canvas.width;
    let height = canvas.height;
    // Left sidebar from the old Start menu design, drawn as a quiet inset panel.
    canvas.round_rect(
        MENU_SIDEBAR_X as f32,
        10.0,
        MENU_SIDEBAR_W as f32,
        height as f32 - 20.0,
        20.0,
        [255, 255, 255, 16],
    );
    let center_x = (MENU_SIDEBAR_X + MENU_SIDEBAR_W / 2) as f32;

    draw_sidebar_button(
        canvas,
        GEAR_SVG,
        center_x,
        24.0,
        24,
        25,
        view.hovered_sidebar == Some(SidebarAction::Gear),
    );
    draw_sidebar_button(
        canvas,
        WIFI_SVG,
        center_x,
        70.0,
        24,
        23,
        view.hovered_sidebar == Some(SidebarAction::Wifi),
    );
    draw_sidebar_button(
        canvas,
        SOUND_SVG,
        center_x,
        112.0,
        25,
        24,
        view.hovered_sidebar == Some(SidebarAction::Sound),
    );
    draw_sidebar_button(
        canvas,
        POWER_SVG,
        center_x,
        height as f32 - 44.0,
        23,
        25,
        view.hovered_sidebar == Some(SidebarAction::Power) || view.power_open,
    );

    let main_right = width.saturating_sub(14);
    if view.power_open {
        canvas.text("Power", MENU_MAIN_X as f32 + 4.0, 38.0, 18.0, TEXT, 200.0);
        for (index, action) in PowerAction::ALL.iter().enumerate() {
            let row_y = 62 + index as u32 * 44;
            let hovered = view.hovered_power == Some(index);
            if hovered {
                canvas.round_rect(
                    MENU_MAIN_X as f32,
                    row_y as f32,
                    (main_right - MENU_MAIN_X) as f32,
                    40.0,
                    14.0,
                    [255, 255, 255, 34],
                );
            }
            canvas.text(
                action.label(),
                MENU_MAIN_X as f32 + 14.0,
                row_y as f32 + 26.0,
                15.0,
                TEXT,
                (main_right - MENU_MAIN_X) as f32 - 28.0,
            );
        }
        return;
    }

    let search_x = MENU_MAIN_X as f32;
    let search_y = 14.0;
    let search_w = main_right as f32 - MENU_MAIN_X as f32;
    canvas.round_rect(
        search_x,
        search_y,
        search_w,
        36.0,
        13.0,
        [255, 255, 255, 24],
    );
    if view.query.is_empty() {
        canvas.text(
            "Search applications",
            search_x + 13.0,
            search_y + 23.0,
            13.5,
            TEXT_FAINT,
            search_w - 26.0,
        );
    } else {
        let shown_width = canvas.text(
            view.query,
            search_x + 13.0,
            search_y + 23.0,
            13.5,
            TEXT,
            search_w - 30.0,
        );
        let caret_x =
            (search_x + 15.0 + shown_width.min(search_w - 30.0)).min(search_x + search_w - 12.0);
        canvas.rect(
            caret_x as i32,
            (search_y + 10.0) as i32,
            1,
            17,
            [255, 255, 255, 200],
        );
    }

    let count = view.filtered.len().min(MENU_APPS);
    let row_height = menu_row_height(height);
    let column_width = (width.saturating_sub(MENU_MAIN_X + 12)) / 2;
    for position in 0..count {
        let Some(&app_index) = view.filtered.get(position) else {
            continue;
        };
        let Some(app) = view.apps.get(app_index) else {
            continue;
        };
        let column = position % 2;
        let row = position / 2;
        let cell_x = MENU_MAIN_X + column as u32 * column_width;
        let cell_y = MENU_GRID_Y + row as u32 * row_height;
        if view.hovered_menu == Some(position) {
            canvas.round_rect(
                cell_x as f32 + 2.0,
                cell_y as f32 + 1.0,
                column_width as f32 - 6.0,
                row_height as f32 - 3.0,
                12.0,
                [255, 255, 255, 32],
            );
        }
        let icon_size = 24;
        let icon_y = cell_y as i32 + (row_height as i32 - icon_size as i32) / 2;
        draw_icon(canvas, app, cell_x as i32 + 8, icon_y, icon_size);
        let baseline = cell_y as f32 + row_height as f32 * 0.5 + 4.5;
        canvas.text(
            &app.name,
            cell_x as f32 + 40.0,
            baseline,
            13.2,
            TEXT,
            column_width as f32 - 46.0,
        );
    }
}

const MENU_GRID_Y: u32 = 58;

fn menu_row_height(height: u32) -> u32 {
    let available = height.saturating_sub(MENU_GRID_Y + 10);
    (available / MENU_APPS as u32).clamp(28, 42)
}

fn draw_sidebar_button(
    canvas: &mut Canvas,
    icon: &[u8],
    center_x: f32,
    top: f32,
    icon_w: u32,
    icon_h: u32,
    hovered: bool,
) {
    if hovered {
        canvas.round_rect(
            MENU_SIDEBAR_X as f32 + 7.0,
            top - 6.0,
            MENU_SIDEBAR_W as f32 - 14.0,
            50.0,
            16.0,
            [255, 255, 255, 30],
        );
    }
    draw_svg_bytes(
        canvas,
        icon,
        (center_x - icon_w as f32 * 0.5).round() as i32,
        (top + (50.0 - icon_h as f32) * 0.5).round() as i32,
        icon_w,
        icon_h,
    );
}

fn menu_filtered_indices(apps: &[Launcher], query: &str) -> Vec<usize> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return (0..apps.len()).collect();
    }
    let mut prefix = Vec::new();
    let mut contains = Vec::new();
    for (index, app) in apps.iter().enumerate() {
        let name = app.name.to_lowercase();
        let id = app.desktop_id.to_lowercase();
        if name.starts_with(&query) || id.starts_with(&query) {
            prefix.push(index);
        } else if name.contains(&query) || id.contains(&query) {
            contains.push(index);
        }
    }
    prefix.extend(contains);
    prefix
}

fn menu_sidebar_at(x: u32, y: u32, height: u32) -> Option<SidebarAction> {
    if x < MENU_SIDEBAR_X || x >= MENU_SIDEBAR_X + MENU_SIDEBAR_W || y < 6 || y >= height - 6 {
        return None;
    }
    let near = |center: u32, half: u32| y >= center.saturating_sub(half) && y < center + half;
    if near(48, 26) {
        Some(SidebarAction::Gear)
    } else if near(94, 22) {
        Some(SidebarAction::Wifi)
    } else if near(136, 22) {
        Some(SidebarAction::Sound)
    } else if near(height.saturating_sub(20), 28) {
        Some(SidebarAction::Power)
    } else {
        None
    }
}

fn menu_app_at(x: u32, y: u32, width: u32, height: u32, app_count: usize) -> Option<usize> {
    if x < MENU_MAIN_X || x >= width.saturating_sub(12) || y < MENU_GRID_Y {
        return None;
    }
    let row_height = menu_row_height(height);
    let column_width = (width.saturating_sub(MENU_MAIN_X + 12)) / 2;
    if column_width == 0 {
        return None;
    }
    let row = (y - MENU_GRID_Y) / row_height;
    let column = (x - MENU_MAIN_X) / column_width;
    if row >= 9 || column >= 2 {
        return None;
    }
    let position = (row * 2 + column) as usize;
    (position < app_count.min(MENU_APPS)).then_some(position)
}

fn menu_power_row_at(x: u32, y: u32, width: u32) -> Option<usize> {
    if x < MENU_MAIN_X || x >= width.saturating_sub(14) || y < 62 {
        return None;
    }
    let index = ((y - 62) / 44) as usize;
    (index < PowerAction::ALL.len() && (y - 62) % 44 < 42).then_some(index)
}

fn desktop_icon_at(x: u32, y: u32, app_count: usize) -> Option<usize> {
    let column = x.checked_sub(DESKTOP_X)? / DESKTOP_CELL_W;
    let row = y.checked_sub(DESKTOP_Y)? / DESKTOP_CELL_H;
    if column >= DESKTOP_COLS as u32 || row >= DESKTOP_ROWS as u32 {
        return None;
    }
    if x - (DESKTOP_X + column * DESKTOP_CELL_W) >= 104 {
        return None;
    }
    let index = (row as usize) * DESKTOP_COLS + column as usize;
    (index < app_count.min(DESKTOP_COLS * DESKTOP_ROWS)).then_some(index)
}
