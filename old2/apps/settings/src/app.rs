//! Iced 0.14 front end for Essential Settings. All logic lives in `model`,
//! `mulios`, `distro` and the other modules; this file draws and routes.

use crate::compositor::{self, CompositorStatus};
use crate::distro::{self, Distro};
use crate::info::{self, Section};
use crate::model::{Hit, KeyAction, KeyOutcome, ResetFlow, SettingsChange, SettingsState};
use crate::mulios::{self, Profiles};
use crate::pages::{Group, Page};
use crate::plasma;
use essential_appearance::{
    Accent, Appearance, AppearanceWatcher, GlassComponent, MaterialPreset, MotionPreset,
    QualityPreset, SurfaceTint, ThemeMode, config_path,
};
use iced::widget::image as image_widget;
use iced::widget::{
    Column, Row, button, column, container, image, scrollable, slider, space, svg, text, text_input,
};
use iced::{
    Alignment, Background, Border, Color, Element, Font, Length, Subscription, Task, Theme,
    keyboard, window,
};
use std::path::PathBuf;
use std::time::Duration;

pub static INTER: &[u8] = include_bytes!("../assets/Inter-Regular.otf");

const FONT_NAME: &str = "Inter";

fn font() -> Font {
    Font::with_name(FONT_NAME)
}

#[derive(Clone, Copy, Debug)]
struct Palette {
    bg: Color,
    panel: Color,
    card: Color,
    field: Color,
    hover: Color,
    text: Color,
    muted: Color,
    accent: Color,
    border: Color,
    danger: Color,
}

fn rgb(values: [f32; 3]) -> Color {
    Color::from_rgb(values[0], values[1], values[2])
}

fn with_alpha(color: Color, alpha: f32) -> Color {
    Color { a: alpha, ..color }
}

impl Palette {
    fn new(app: &App) -> Self {
        let dark = app.dark();
        let accent = rgb(app.state.appearance.accent.rgb());
        if dark {
            Self {
                bg: Color::from_rgb(0.043, 0.055, 0.082),
                panel: Color::from_rgb(0.066, 0.082, 0.114),
                card: Color::from_rgb(0.090, 0.110, 0.148),
                field: Color::from_rgb(0.116, 0.138, 0.182),
                hover: Color::from_rgb(0.148, 0.174, 0.226),
                text: Color::from_rgb(0.930, 0.945, 0.972),
                muted: Color::from_rgb(0.606, 0.655, 0.735),
                accent,
                border: Color::from_rgb(0.220, 0.260, 0.330),
                danger: Color::from_rgb(1.0, 0.42, 0.40),
            }
        } else {
            Self {
                bg: Color::from_rgb(0.892, 0.910, 0.940),
                panel: Color::from_rgb(0.930, 0.942, 0.962),
                card: Color::from_rgb(0.982, 0.986, 0.992),
                field: Color::from_rgb(0.892, 0.908, 0.935),
                hover: Color::from_rgb(0.842, 0.866, 0.902),
                text: Color::from_rgb(0.070, 0.090, 0.130),
                muted: Color::from_rgb(0.360, 0.400, 0.470),
                accent,
                border: Color::from_rgb(0.765, 0.800, 0.850),
                danger: Color::from_rgb(0.80, 0.16, 0.14),
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum ProfileFlow {
    Idle,
    DryRunRunning(String),
    ConfirmApply {
        name: String,
        preview: String,
    },
    Applying(String),
    Result {
        name: String,
        result: Result<String, String>,
    },
}

#[derive(Clone, Debug)]
pub enum Message {
    Key(keyboard::Event),
    Select(Page),
    Search(String),
    SearchFocus,
    SearchSubmit,
    Change(SettingsChange),
    AppearanceChanged(Appearance),
    ResetRequest,
    ResetConfirm,
    ResetCancel,
    PageLoaded(Page, Vec<Section>),
    CompositorLoaded(CompositorStatus),
    PlasmaLoaded(Result<Vec<(String, String)>, String>),
    OpenPlasma(String),
    ProfilesLoaded(Result<Profiles, String>),
    ProfileDryRun(String),
    ProfileDryRunDone(String, Result<String, String>),
    ProfileApply(String),
    ProfileApplyDone(String, Result<String, String>),
    ProfileCancel,
    Refresh,
    DismissMessage,
}

pub struct App {
    state: SettingsState,
    system_dark: bool,
    distro: Distro,
    compositor: CompositorStatus,
    plasma_modules: Vec<(String, String)>,
    plasma_error: Option<String>,
    profiles_flow: ProfileFlow,
    status_message: Option<String>,
}

impl App {
    fn dark(&self) -> bool {
        self.state.is_dark(self.system_dark)
    }

    fn palette(&self) -> Palette {
        Palette::new(self)
    }

    fn searching(&self) -> bool {
        self.state.search_active || !self.state.search.trim().is_empty()
    }

    fn ensure_page_task(&self, page: Page) -> Task<Message> {
        if self.state.sections.contains_key(&page) {
            Task::none()
        } else {
            load_page_task(
                page,
                self.distro.clone(),
                self.compositor.clone(),
                self.plasma_modules.clone(),
            )
        }
    }
}

fn detect_system_dark() -> bool {
    if let Ok(value) = std::env::var("ESSENTIAL_THEME") {
        return value.eq_ignore_ascii_case("dark");
    }
    std::env::var("GTK_THEME")
        .map(|value| value.to_ascii_lowercase().contains("dark"))
        .unwrap_or(false)
}

fn load_page_task(
    page: Page,
    distro: Distro,
    compositor: CompositorStatus,
    plasma_modules: Vec<(String, String)>,
) -> Task<Message> {
    Task::perform(
        async move {
            tokio::task::spawn_blocking(move || {
                info::load_page(page, &distro, &compositor, &plasma_modules)
            })
            .await
            .unwrap_or_else(|_| vec![Section::empty_note("Error", "worker thread failed")])
        },
        move |sections| Message::PageLoaded(page, sections),
    )
}

fn load_profiles_task() -> Task<Message> {
    Task::perform(
        async move {
            tokio::task::spawn_blocking(mulios::load_installed)
                .await
                .unwrap_or_else(|_| Err("worker thread failed".into()))
        },
        Message::ProfilesLoaded,
    )
}

fn load_plasma_task() -> Task<Message> {
    Task::perform(
        async move {
            tokio::task::spawn_blocking(plasma::installed_modules)
                .await
                .unwrap_or_else(|_| Err("worker thread failed".into()))
        },
        Message::PlasmaLoaded,
    )
}

fn probe_compositor_task() -> Task<Message> {
    Task::perform(
        async move {
            tokio::task::spawn_blocking(compositor::probe)
                .await
                .unwrap_or_else(|_| CompositorStatus {
                    state: compositor::CompositorState::Unavailable("worker thread failed".into()),
                })
        },
        Message::CompositorLoaded,
    )
}

fn boot() -> (App, Task<Message>) {
    let distro = distro::load();
    let os_release = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
    let mulios = distro::is_mulios(&os_release);
    let plasma_available = plasma::available();
    let path = config_path().unwrap_or_else(|_| PathBuf::from("appearance.toml"));
    let state = SettingsState::new(path, distro.clone(), mulios, plasma_available);
    let compositor = compositor::probe();
    let app = App {
        state,
        system_dark: detect_system_dark(),
        distro,
        compositor,
        plasma_modules: Vec::new(),
        plasma_error: None,
        profiles_flow: ProfileFlow::Idle,
        status_message: None,
    };
    let mut tasks = vec![
        load_page_task(
            app.state.selected,
            app.distro.clone(),
            app.compositor.clone(),
            Vec::new(),
        ),
        load_page_task(
            Page::Overview,
            app.distro.clone(),
            app.compositor.clone(),
            Vec::new(),
        ),
    ];
    if app.state.pages.contains(&Page::Plasma) {
        tasks.push(load_plasma_task());
    }
    if app.state.pages.contains(&Page::Profiles) {
        tasks.push(load_profiles_task());
    }
    (app, Task::batch(tasks))
}

fn key_action(event: keyboard::Event) -> Option<KeyAction> {
    let keyboard::Event::KeyPressed { key, .. } = event else {
        return None;
    };
    match key {
        keyboard::Key::Named(keyboard::key::Named::ArrowUp) => Some(KeyAction::Up),
        keyboard::Key::Named(keyboard::key::Named::ArrowDown) => Some(KeyAction::Down),
        keyboard::Key::Named(keyboard::key::Named::Enter) => Some(KeyAction::Enter),
        keyboard::Key::Named(keyboard::key::Named::Escape) => Some(KeyAction::Escape),
        _ => None,
    }
}

fn update(app: &mut App, message: Message) -> Task<Message> {
    match message {
        Message::Key(event) => {
            let Some(action) = key_action(event) else {
                return Task::none();
            };
            match app.state.key(action) {
                KeyOutcome::PageSelected(page) => app.ensure_page_task(page),
                _ => Task::none(),
            }
        }
        Message::Select(page) => {
            app.state.select(page);
            if page == Page::Compositor {
                probe_compositor_task()
            } else {
                app.ensure_page_task(page)
            }
        }
        Message::Search(value) => {
            app.state.open_search();
            app.state.set_search(value);
            Task::none()
        }
        Message::SearchFocus => {
            app.state.open_search();
            Task::none()
        }
        Message::SearchSubmit => {
            if let Some(hit) = app.state.hits.get(app.state.cursor).cloned() {
                app.state.select(hit.page);
                app.ensure_page_task(hit.page)
            } else {
                Task::none()
            }
        }
        Message::Change(change) => {
            match app.state.apply_change(change) {
                Ok(()) => app.status_message = None,
                Err(error) => {
                    app.status_message = Some(format!("Could not save appearance: {error}"))
                }
            }
            Task::none()
        }
        Message::AppearanceChanged(appearance) => {
            app.state.apply_external(appearance);
            if app.state.selected == Page::Compositor {
                probe_compositor_task()
            } else {
                Task::none()
            }
        }
        Message::ResetRequest => {
            app.state.reset_request();
            Task::none()
        }
        Message::ResetConfirm => {
            match app.state.reset_confirm() {
                Ok(_) => app.status_message = None,
                Err(error) => {
                    app.status_message = Some(format!("Could not reset appearance: {error}"))
                }
            }
            Task::none()
        }
        Message::ResetCancel => {
            app.state.reset_cancel();
            Task::none()
        }
        Message::PageLoaded(page, sections) => {
            app.state.set_sections(page, sections);
            Task::none()
        }
        Message::CompositorLoaded(status) => {
            app.compositor = status;
            let page = app.state.selected;
            if page == Page::Compositor {
                app.state.sections.remove(&Page::Compositor);
                load_page_task(
                    Page::Compositor,
                    app.distro.clone(),
                    app.compositor.clone(),
                    app.plasma_modules.clone(),
                )
            } else {
                Task::none()
            }
        }
        Message::PlasmaLoaded(result) => {
            match result {
                Ok(modules) => {
                    app.plasma_modules = modules;
                    app.plasma_error = None;
                }
                Err(error) => {
                    app.plasma_modules.clear();
                    app.plasma_error = Some(error);
                }
            }
            let page = app.state.selected;
            if page == Page::Plasma {
                app.state.sections.remove(&Page::Plasma);
                load_page_task(
                    Page::Plasma,
                    app.distro.clone(),
                    app.compositor.clone(),
                    app.plasma_modules.clone(),
                )
            } else {
                Task::none()
            }
        }
        Message::OpenPlasma(id) => {
            match plasma::open(&id) {
                Ok(()) => app.status_message = Some(format!("Opened Plasma module {id}")),
                Err(error) => app.status_message = Some(error),
            }
            Task::none()
        }
        Message::ProfilesLoaded(result) => {
            app.state.set_profiles(result);
            Task::none()
        }
        Message::ProfileDryRun(name) => {
            let Some(Ok(profiles)) = app.state.profiles.clone() else {
                app.status_message = Some("Profiles are not available".into());
                return Task::none();
            };
            app.profiles_flow = ProfileFlow::DryRunRunning(name.clone());
            let task_name = name.clone();
            Task::perform(
                async move {
                    tokio::task::spawn_blocking(move || mulios::dry_run(&profiles, &name))
                        .await
                        .unwrap_or_else(|_| Err("worker thread failed".into()))
                },
                move |result| Message::ProfileDryRunDone(task_name.clone(), result),
            )
        }
        Message::ProfileDryRunDone(name, result) => {
            app.profiles_flow = match result {
                Ok(preview) => ProfileFlow::ConfirmApply { name, preview },
                Err(error) => ProfileFlow::Result {
                    name,
                    result: Err(error),
                },
            };
            Task::none()
        }
        Message::ProfileApply(name) => {
            if !matches!(&app.profiles_flow, ProfileFlow::ConfirmApply { name: current, .. } if current == &name)
            {
                app.status_message = Some("Run the dry run first and confirm the preview".into());
                return Task::none();
            }
            let Some(Ok(profiles)) = app.state.profiles.clone() else {
                app.status_message = Some("Profiles are not available".into());
                return Task::none();
            };
            app.profiles_flow = ProfileFlow::Applying(name.clone());
            let task_name = name.clone();
            Task::perform(
                async move {
                    tokio::task::spawn_blocking(move || mulios::apply(&profiles, &name))
                        .await
                        .unwrap_or_else(|_| Err("worker thread failed".into()))
                },
                move |result| Message::ProfileApplyDone(task_name.clone(), result),
            )
        }
        Message::ProfileApplyDone(name, result) => {
            app.profiles_flow = ProfileFlow::Result { name, result };
            load_profiles_task()
        }
        Message::ProfileCancel => {
            app.profiles_flow = ProfileFlow::Idle;
            Task::none()
        }
        Message::Refresh => {
            let mut tasks = vec![probe_compositor_task()];
            let page = app.state.selected;
            app.state.sections.remove(&page);
            tasks.push(load_page_task(
                page,
                app.distro.clone(),
                app.compositor.clone(),
                app.plasma_modules.clone(),
            ));
            if page == Page::Plasma {
                tasks.push(load_plasma_task());
            }
            Task::batch(tasks)
        }
        Message::DismissMessage => {
            app.status_message = None;
            Task::none()
        }
    }
}

fn appearance_stream() -> impl iced::futures::Stream<Item = Message> {
    iced::stream::channel(
        8,
        |mut output: iced::futures::channel::mpsc::Sender<Message>| async move {
            let Ok(path) = config_path() else {
                std::future::pending::<()>().await;
                return;
            };
            let _ = std::thread::Builder::new()
                .name("settings-appearance-watch".into())
                .spawn(move || {
                    let Ok(watcher) = AppearanceWatcher::watch(&path) else {
                        return;
                    };
                    loop {
                        match watcher.recv_timeout(Duration::from_secs(3600)) {
                            Ok(appearance) => {
                                if output
                                    .try_send(Message::AppearanceChanged(appearance))
                                    .is_err()
                                {
                                    break;
                                }
                            }
                            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                        }
                    }
                });
            // The watcher thread owns the event source; this future only keeps
            // the channel alive.
            std::future::pending::<()>().await;
        },
    )
}

fn subscription(_app: &App) -> Subscription<Message> {
    Subscription::batch([
        keyboard::listen().map(Message::Key),
        Subscription::run(appearance_stream),
    ])
}

pub fn run() -> iced::Result {
    // Vulkan only: wgpu reads WGPU_BACKEND during iced startup.
    // SAFETY: called first in main before any thread exists.
    unsafe { std::env::set_var("WGPU_BACKEND", "vulkan") };
    iced::application(boot, update, view)
        .title("Essential Settings")
        .theme(|app: &App| {
            if app.dark() {
                Theme::Dark
            } else {
                Theme::Light
            }
        })
        .style(|app: &App, _| iced::theme::Style {
            background_color: Color::TRANSPARENT,
            text_color: app.palette().text,
        })
        .subscription(subscription)
        .font(INTER)
        .window(window::Settings {
            size: iced::Size::new(1100.0, 740.0),
            min_size: Some(iced::Size::new(860.0, 560.0)),
            decorations: false,
            transparent: true,
            platform_specific: window::settings::PlatformSpecific {
                application_id: "essential-settings".into(),
                ..Default::default()
            },
            ..Default::default()
        })
        .run()
}

// ---- View helpers ---------------------------------------------------------

fn t<'a>(content: impl Into<String>, size: f32, color: Color) -> iced::widget::Text<'a> {
    text(content.into()).font(font()).size(size).color(color)
}

fn fill(color: Color) -> Option<Background> {
    Some(Background::Color(color))
}

fn card_style(p: Palette) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: fill(p.card),
        border: Border {
            radius: 14.0.into(),
            width: 1.0,
            color: p.border,
        },
        ..Default::default()
    }
}

fn heading<'a>(p: Palette, label: &str) -> Element<'a, Message> {
    t(label, 13.0, p.muted).into()
}

fn page_title<'a>(p: Palette, title: &str, subtitle: &str) -> Element<'a, Message> {
    column![t(title, 26.0, p.text), t(subtitle, 13.0, p.muted)]
        .spacing(4)
        .into()
}

fn action<'a>(
    p: Palette,
    label: &str,
    primary: bool,
    message: Option<Message>,
) -> Element<'a, Message> {
    let mut b = button(t(label, 14.0, if primary { Color::WHITE } else { p.text }).center())
        .padding([7, 16])
        .style(move |_, status| {
            let lit = matches!(status, button::Status::Hovered | button::Status::Pressed);
            let disabled = matches!(status, button::Status::Disabled);
            let base = if primary { p.accent } else { p.hover };
            button::Style {
                background: fill(with_alpha(
                    base,
                    if disabled {
                        0.4
                    } else if lit {
                        0.85
                    } else {
                        1.0
                    },
                )),
                text_color: if primary { Color::WHITE } else { p.text },
                border: Border {
                    radius: 9.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            }
        });
    if let Some(message) = message {
        b = b.on_press(message);
    }
    b.into()
}

fn segmented<'a>(p: Palette, choices: Vec<(String, bool, Message)>) -> Element<'a, Message> {
    let buttons = choices.into_iter().map(|(label, selected, message)| {
        button(t(label, 13.0, if selected { Color::WHITE } else { p.text }).center())
            .padding([6, 14])
            .on_press(message)
            .style(move |_, status| button::Style {
                background: if selected {
                    fill(p.accent)
                } else if matches!(status, button::Status::Hovered | button::Status::Pressed) {
                    fill(p.hover)
                } else {
                    None
                },
                text_color: if selected { Color::WHITE } else { p.text },
                border: Border {
                    radius: 8.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            })
            .into()
    });
    container(Row::with_children(buttons).spacing(3))
        .padding(3)
        .style(move |_| container::Style {
            background: fill(p.field),
            border: Border {
                radius: 11.0.into(),
                width: 1.0,
                color: p.border,
            },
            ..Default::default()
        })
        .into()
}

fn swatches<'a>(
    p: Palette,
    selected: Accent,
    make: impl Fn(Accent) -> Message + 'a,
) -> Element<'a, Message> {
    let items = Accent::ALL.into_iter().map(|accent| {
        let color = rgb(accent.rgb());
        let is_selected = accent == selected;
        button(
            container(space().width(18).height(18)).style(move |_| container::Style {
                background: fill(color),
                border: Border {
                    radius: 9.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            }),
        )
        .padding(3)
        .on_press(make(accent))
        .style(move |_, _| button::Style {
            background: None,
            border: Border {
                radius: 14.0.into(),
                width: if is_selected { 2.0 } else { 0.0 },
                color: p.text,
            },
            ..Default::default()
        })
        .into()
    });
    Row::with_children(items).spacing(4).into()
}

fn control_row<'a>(
    p: Palette,
    label: &str,
    note: &str,
    control: Element<'a, Message>,
) -> Element<'a, Message> {
    Row::with_children(vec![
        column![t(label, 14.0, p.text), t(note, 12.0, p.muted)]
            .spacing(2)
            .width(Length::Fixed(280.0))
            .into(),
        container(control).width(Length::Fill).into(),
    ])
    .spacing(16)
    .align_y(Alignment::Center)
    .into()
}

#[allow(clippy::too_many_arguments)]
fn slider_row<'a>(
    p: Palette,
    label: &str,
    note: &str,
    range: std::ops::RangeInclusive<f32>,
    value: f32,
    step: f32,
    display: String,
    on_change: impl Fn(f32) -> Message + 'a,
) -> Element<'a, Message> {
    let control = Row::with_children(vec![
        slider(range, value, on_change).step(step).into(),
        container(t(display, 13.0, p.muted))
            .width(Length::Fixed(64.0))
            .align_x(Alignment::End)
            .into(),
    ])
    .spacing(8)
    .align_y(Alignment::Center);
    control_row(p, label, note, control.into())
}

fn toggle_row<'a>(
    p: Palette,
    label: &str,
    note: &str,
    on: bool,
    toggle: Message,
) -> Element<'a, Message> {
    let choices = vec![
        ("On".to_owned(), on, toggle.clone()),
        ("Off".to_owned(), !on, toggle),
    ];
    control_row(p, label, note, segmented(p, choices))
}

fn card<'a>(p: Palette, title: &str, rows: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    let mut children: Vec<Element<'a, Message>> = vec![heading(p, title)];
    for (index, row) in rows.into_iter().enumerate() {
        if index > 0 {
            children.push(
                container(space().height(1))
                    .width(Length::Fill)
                    .style(move |_| container::Style {
                        background: fill(with_alpha(p.border, 0.55)),
                        ..Default::default()
                    })
                    .into(),
            );
        }
        children.push(row);
    }
    container(Column::with_children(children).spacing(12))
        .width(Length::Fill)
        .padding(16)
        .style(card_style(p))
        .into()
}

// ---- Sidebar --------------------------------------------------------------

fn sidebar<'a>(app: &'a App, p: Palette) -> Element<'a, Message> {
    let mut children: Vec<Element<'a, Message>> = vec![
        t("Essential Settings", 18.0, p.text).into(),
        text_input("Search settings", &app.state.search)
            .on_input(Message::Search)
            .on_submit(Message::SearchSubmit)
            .padding(8)
            .size(14)
            .into(),
    ];
    if let Some(message) = &app.status_message {
        children.push(
            container(
                Row::with_children(vec![
                    t(message.clone(), 12.0, p.danger)
                        .width(Length::Fill)
                        .into(),
                    action(p, "Dismiss", false, Some(Message::DismissMessage)),
                ])
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding(8)
            .style(move |_| container::Style {
                background: fill(with_alpha(p.card, 0.9)),
                border: Border {
                    radius: 10.0.into(),
                    width: 1.0,
                    color: p.danger,
                },
                ..Default::default()
            })
            .into(),
        );
    }
    for group in Group::ALL {
        let pages: Vec<Page> = app
            .state
            .pages
            .iter()
            .copied()
            .filter(|page| page.group() == group)
            .collect();
        if pages.is_empty() {
            continue;
        }
        children.push(
            container(t(group.title(), 11.0, p.muted))
                .padding([8, 4])
                .into(),
        );
        for page in pages {
            let selected = app.state.selected == page && !app.searching();
            let label_color = if selected { Color::WHITE } else { p.text };
            children.push(
                button(t(page.title(), 14.0, label_color))
                    .width(Length::Fill)
                    .padding([7, 10])
                    .on_press(Message::Select(page))
                    .style(move |_, status| button::Style {
                        background: match (selected, status) {
                            (true, _) => fill(p.accent),
                            (false, button::Status::Hovered | button::Status::Pressed) => {
                                fill(p.hover)
                            }
                            _ => None,
                        },
                        text_color: label_color,
                        border: Border {
                            radius: 8.0.into(),
                            ..Default::default()
                        },
                        ..Default::default()
                    })
                    .into(),
            );
        }
    }
    container(
        Column::with_children(children)
            .spacing(4)
            .width(Length::Fill),
    )
    .width(Length::Fixed(260.0))
    .height(Length::Fill)
    .padding(14)
    .style(move |_| container::Style {
        background: fill(p.panel),
        border: Border {
            radius: 0.0.into(),
            width: 0.0,
            ..Default::default()
        },
        ..Default::default()
    })
    .into()
}

// ---- Search results -------------------------------------------------------

fn hit_list<'a>(app: &'a App, p: Palette, hits: &'a [Hit]) -> Element<'a, Message> {
    if hits.is_empty() {
        return container(t("No matches.", 14.0, p.muted)).padding(8).into();
    }
    let mut children: Vec<Element<'a, Message>> = Vec::new();
    for (index, hit) in hits.iter().enumerate() {
        let cursor = app.state.cursor == index;
        children.push(
            button(
                Row::with_children(vec![
                    column![
                        t(
                            hit.title.clone(),
                            14.0,
                            if cursor { Color::WHITE } else { p.text }
                        ),
                        t(
                            format!("{} · {}", hit.detail, hit.page.title()),
                            12.0,
                            if cursor {
                                with_alpha(Color::WHITE, 0.85)
                            } else {
                                p.muted
                            },
                        ),
                    ]
                    .spacing(2)
                    .width(Length::Fill)
                    .into(),
                ])
                .width(Length::Fill),
            )
            .width(Length::Fill)
            .padding([8, 12])
            .on_press(Message::Select(hit.page))
            .style(move |_, status| button::Style {
                background: if cursor {
                    fill(p.accent)
                } else if matches!(status, button::Status::Hovered | button::Status::Pressed) {
                    fill(p.hover)
                } else {
                    None
                },
                text_color: if cursor { Color::WHITE } else { p.text },
                border: Border {
                    radius: 9.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            })
            .into(),
        );
    }
    scrollable(Column::with_children(children).spacing(4))
        .height(Length::Fill)
        .into()
}

fn search_view<'a>(app: &'a App, p: Palette) -> Element<'a, Message> {
    let query = app.state.search.trim();
    let hint = if query.is_empty() {
        "Type in the search field, then use Up and Down to pick a result and Enter to open it."
    } else {
        "Up and Down pick a result. Enter opens it. Escape clears the search."
    };
    let mut children: Vec<Element<'a, Message>> = vec![page_title(p, "Search", hint)];
    if !query.is_empty() {
        children.push(
            container(Column::with_children(vec![
                heading(p, &format!("{} results", app.state.hits.len())),
                hit_list(app, p, &app.state.hits),
            ]))
            .width(Length::Fill)
            .padding(12)
            .style(card_style(p))
            .into(),
        );
    }
    Column::with_children(children)
        .spacing(14)
        .height(Length::Fill)
        .into()
}

// ---- Appearance page ------------------------------------------------------

fn appearance_view<'a>(app: &'a App, p: Palette) -> Element<'a, Message> {
    let a = &app.state.appearance;
    let mode_choices = ThemeMode::ALL
        .into_iter()
        .map(|mode| {
            (
                mode.label().to_owned(),
                a.mode == mode,
                Message::Change(SettingsChange::SetMode(mode)),
            )
        })
        .collect();
    let material_choices = MaterialPreset::ALL
        .into_iter()
        .map(|preset| {
            (
                preset.label().to_owned(),
                a.material == preset,
                Message::Change(SettingsChange::SetMaterial(preset)),
            )
        })
        .collect();
    let quality_choices = QualityPreset::ALL
        .into_iter()
        .map(|quality| {
            (
                quality.label().to_owned(),
                a.quality == quality,
                Message::Change(SettingsChange::SetQuality(quality)),
            )
        })
        .collect();
    let tint_choices = SurfaceTint::ALL
        .into_iter()
        .map(|tint| {
            (
                tint.label().to_owned(),
                a.surface_tint == tint,
                Message::Change(SettingsChange::SetSurfaceTint(tint)),
            )
        })
        .collect();
    let motion_choices = MotionPreset::ALL
        .into_iter()
        .map(|preset| {
            (
                preset.label().to_owned(),
                a.motion_preset == preset,
                Message::Change(SettingsChange::SetMotionPreset(preset)),
            )
        })
        .collect();

    let look = card(
        p,
        "Look",
        vec![
            control_row(
                p,
                "Theme",
                "Dark, light or follow the system",
                segmented(p, mode_choices),
            ),
            control_row(
                p,
                "Accent color",
                "Used for controls only",
                swatches(p, a.accent, |accent| {
                    Message::Change(SettingsChange::SetAccent(accent))
                }),
            ),
            control_row(
                p,
                "Material preset",
                "Shared glass character",
                segmented(p, material_choices),
            ),
            control_row(
                p,
                "Quality",
                "Glass quality preset",
                segmented(p, quality_choices),
            ),
            control_row(
                p,
                "Surface tint",
                "Tint family of glass bodies",
                segmented(p, tint_choices),
            ),
        ],
    );
    let surface_materials = card(
        p,
        "Surface materials",
        GlassComponent::CURRENT
            .into_iter()
            .map(|component| {
                let selected = a.component_materials.get(&component).copied();
                let mut choices = vec![(
                    "Global".to_owned(),
                    selected.is_none(),
                    Message::Change(SettingsChange::SetComponentMaterial(component, None)),
                )];
                choices.extend(MaterialPreset::ALL.into_iter().map(|preset| {
                    (
                        preset.label().to_owned(),
                        selected == Some(preset),
                        Message::Change(SettingsChange::SetComponentMaterial(
                            component,
                            Some(preset),
                        )),
                    )
                }));
                let first_row = choices.drain(..3).collect();
                let material_choices =
                    Column::with_children(vec![segmented(p, first_row), segmented(p, choices)])
                        .spacing(4)
                        .into();
                control_row(
                    p,
                    component.label(),
                    "Use the global preset or override this surface",
                    material_choices,
                )
            })
            .collect(),
    );
    let glass = card(
        p,
        "Glass",
        vec![
            slider_row(
                p,
                "Transparency",
                "0 dense, 1 clear",
                0.0..=1.0,
                a.transparency,
                0.01,
                format!("{:.2}", a.transparency),
                |value| Message::Change(SettingsChange::SetTransparency(value)),
            ),
            slider_row(
                p,
                "Blur strength",
                "Backdrop blur amount",
                0.0..=1.0,
                a.blur,
                0.01,
                format!("{:.2}", a.blur),
                |value| Message::Change(SettingsChange::SetBlur(value)),
            ),
            slider_row(
                p,
                "Blur radius",
                "Radius in logical pixels",
                0.0..=64.0,
                a.blur_radius,
                1.0,
                format!("{:.0} px", a.blur_radius),
                |value| Message::Change(SettingsChange::SetBlurRadius(value)),
            ),
            slider_row(
                p,
                "Shine",
                "Rim light and inner highlight",
                0.0..=1.0,
                a.shine,
                0.01,
                format!("{:.2}", a.shine),
                |value| Message::Change(SettingsChange::SetShine(value)),
            ),
            slider_row(
                p,
                "Refraction",
                "Edge refraction (compositor)",
                0.0..=1.0,
                a.refraction,
                0.01,
                format!("{:.2}", a.refraction),
                |value| Message::Change(SettingsChange::SetRefraction(value)),
            ),
            slider_row(
                p,
                "Dispersion",
                "Chromatic dispersion (compositor)",
                0.0..=1.0,
                a.dispersion,
                0.01,
                format!("{:.2}", a.dispersion),
                |value| Message::Change(SettingsChange::SetDispersion(value)),
            ),
        ],
    );
    let shape = card(
        p,
        "Shape and hot corners",
        vec![
            slider_row(
                p,
                "Corner radius",
                "One radius for all surfaces",
                0.0..=48.0,
                a.corner_radius,
                1.0,
                format!("{:.0} px", a.corner_radius),
                |value| Message::Change(SettingsChange::SetCornerRadius(value)),
            ),
            toggle_row(
                p,
                "Hot corners",
                "Off by default",
                a.hot_corners,
                Message::Change(SettingsChange::SetHotCorners(!a.hot_corners)),
            ),
            slider_row(
                p,
                "Hot corner size",
                "Size in pixels",
                1.0..=64.0,
                a.hot_corner_size as f32,
                1.0,
                format!("{:.0} px", a.hot_corner_size),
                |value| Message::Change(SettingsChange::SetHotCornerSize(value.round() as u32)),
            ),
        ],
    );
    let motion = card(
        p,
        "Motion",
        vec![
            control_row(
                p,
                "Motion preset",
                "Shared spring character",
                segmented(p, motion_choices),
            ),
            slider_row(
                p,
                "Animation speed",
                "Speed multiplier",
                0.25..=4.0,
                a.motion_speed,
                0.05,
                format!("{:.2}x", a.motion_speed),
                |value| Message::Change(SettingsChange::SetMotionSpeed(value)),
            ),
            toggle_row(
                p,
                "Animations",
                "Allow motion",
                a.animations,
                Message::Change(SettingsChange::SetAnimations(!a.animations)),
            ),
            toggle_row(
                p,
                "Reduce motion",
                "Use short fades instead of springs",
                a.reduce_motion,
                Message::Change(SettingsChange::SetReduceMotion(!a.reduce_motion)),
            ),
        ],
    );
    let accessibility = card(
        p,
        "Accessibility",
        vec![
            toggle_row(
                p,
                "Reduce transparency",
                "Opaque, readable surfaces",
                a.reduce_transparency,
                Message::Change(SettingsChange::SetReduceTransparency(
                    !a.reduce_transparency,
                )),
            ),
            toggle_row(
                p,
                "Reduced effects",
                "Soften refraction, dispersion and blur",
                a.reduced_effects,
                Message::Change(SettingsChange::SetReducedEffects(!a.reduced_effects)),
            ),
            toggle_row(
                p,
                "Contrast guard",
                "Raise tint when text contrast is low",
                a.contrast_guard,
                Message::Change(SettingsChange::SetContrastGuard(!a.contrast_guard)),
            ),
        ],
    );
    let reset = match app.state.reset {
        ResetFlow::Idle => card(
            p,
            "Reset",
            vec![control_row(
                p,
                "Reset appearance",
                "Reset all appearance settings to defaults",
                action(p, "Reset appearance…", false, Some(Message::ResetRequest)),
            )],
        ),
        ResetFlow::Armed => card(
            p,
            "Confirm reset",
            vec![
                t("Reset all appearance settings to defaults? This writes the shared appearance file.", 13.0, p.danger).into(),
                Row::with_children(vec![
                    action(p, "Reset to defaults", true, Some(Message::ResetConfirm)),
                    action(p, "Cancel", false, Some(Message::ResetCancel)),
                ])
                .spacing(8)
                .into(),
            ],
        ),
    };
    let mut children: Vec<Element<'a, Message>> = vec![page_title(
        p,
        "Appearance",
        "One shared appearance model for the shell, apps and compositor.",
    )];
    if let Some(error) = &app.state.load_error {
        children.push(
            container(t(
                format!("appearance.toml could not be read: {error}"),
                13.0,
                p.danger,
            ))
            .padding(10)
            .style(card_style(p))
            .into(),
        );
    }
    children.extend([
        look,
        surface_materials,
        glass,
        shape,
        motion,
        accessibility,
        reset,
    ]);
    scrollable(Column::with_children(children).spacing(14))
        .height(Length::Fill)
        .into()
}

// ---- Generic pages --------------------------------------------------------

fn section_view<'a>(p: Palette, section: &'a Section) -> Element<'a, Message> {
    let mut rows: Vec<Element<'a, Message>> = Vec::new();
    for (index, item) in section.rows.iter().enumerate() {
        if index > 0 {
            rows.push(
                container(space().height(1))
                    .width(Length::Fill)
                    .style(move |_| container::Style {
                        background: fill(with_alpha(p.border, 0.55)),
                        ..Default::default()
                    })
                    .into(),
            );
        }
        rows.push(
            Row::with_children(vec![
                t(item.label.clone(), 13.0, p.muted)
                    .width(Length::Fixed(230.0))
                    .into(),
                t(item.value.clone(), 13.0, p.text)
                    .width(Length::Fill)
                    .into(),
            ])
            .spacing(12)
            .into(),
        );
    }
    card(p, &section.title, rows)
}

fn logo_view<'a>(distro: &Distro) -> Element<'a, Message> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let xdg_data_home = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from);
    let xdg_data_dirs = std::env::var("XDG_DATA_DIRS").ok();
    let dirs = distro::data_dirs(
        home.as_deref(),
        xdg_data_home.as_deref(),
        xdg_data_dirs.as_deref(),
    );
    if let Some(path) = distro::logo_path(distro, &dirs) {
        match path.extension().and_then(|ext| ext.to_str()) {
            Some("svg") => {
                return svg(svg::Handle::from_path(path))
                    .width(96)
                    .height(96)
                    .into();
            }
            Some("png") => {
                if let Some(decoded) = std::fs::read(&path)
                    .ok()
                    .and_then(|bytes| ::image::load_from_memory(&bytes).ok())
                {
                    let rgba = decoded.to_rgba8();
                    let (width, height) = rgba.dimensions();
                    let handle = image_widget::Handle::from_rgba(width, height, rgba.into_raw());
                    return image(handle)
                        .width(96)
                        .height(96)
                        .content_fit(iced::ContentFit::Contain)
                        .into();
                }
            }
            _ => {}
        }
    }
    let (initials, color) = distro::tile(distro);
    container(t(initials, 32.0, Color::WHITE))
        .width(96)
        .height(96)
        .center_x(96)
        .center_y(96)
        .style(move |_| container::Style {
            background: fill(rgb(color)),
            border: Border {
                radius: 24.0.into(),
                ..Default::default()
            },
            ..Default::default()
        })
        .into()
}

fn generic_page<'a>(app: &'a App, p: Palette, page: Page) -> Element<'a, Message> {
    let mut children: Vec<Element<'a, Message>> = vec![
        Row::with_children(vec![
            page_title(
                p,
                page.title(),
                "System information from real system files. Read-only except Appearance.",
            ),
            space().width(Length::Fill).into(),
            action(p, "Refresh", false, Some(Message::Refresh)),
        ])
        .align_y(Alignment::Start)
        .into(),
    ];
    if page == Page::Overview {
        children.push(
            Row::with_children(vec![
                logo_view(&app.distro),
                column![
                    t(
                        if app.distro.pretty.is_empty() {
                            "Linux".to_owned()
                        } else {
                            app.distro.pretty.clone()
                        },
                        20.0,
                        p.text,
                    ),
                    t("Essential DE", 13.0, p.muted),
                ]
                .spacing(4)
                .into(),
            ])
            .spacing(16)
            .align_y(Alignment::Center)
            .into(),
        );
    }
    if page == Page::Compositor {
        children.push(
            container(t(
                if app.compositor.available() {
                    "essential-glass-v1 detected; capabilities are not reported by protocol v1."
                } else {
                    "essential-glass-v1 is not available in this Wayland session."
                },
                13.0,
                if app.compositor.available() {
                    p.text
                } else {
                    p.danger
                },
            ))
            .padding(10)
            .style(card_style(p))
            .into(),
        );
    }
    if page == Page::Plasma {
        if let Some(error) = &app.plasma_error {
            children.push(
                container(t(format!("kcmshell6: {error}"), 13.0, p.danger))
                    .padding(10)
                    .style(card_style(p))
                    .into(),
            );
        }
        if !app.plasma_modules.is_empty() {
            let buttons: Vec<Element<'a, Message>> = app
                .plasma_modules
                .iter()
                .map(|(id, title)| {
                    action(
                        p,
                        &format!("Open {title}"),
                        false,
                        Some(Message::OpenPlasma(id.clone())),
                    )
                })
                .collect();
            children.push(card(
                p,
                "Open native Plasma module",
                vec![Row::with_children(buttons).spacing(8).wrap().into()],
            ));
        }
    }
    match app.state.sections.get(&page) {
        Some(sections) if !sections.is_empty() => {
            for section in sections {
                children.push(section_view(p, section));
            }
        }
        Some(_) if page == Page::Appearance => {}
        _ => children.push(
            container(t("Loading system information…", 13.0, p.muted))
                .padding(10)
                .into(),
        ),
    }
    scrollable(Column::with_children(children).spacing(14))
        .height(Length::Fill)
        .into()
}

// ---- MuliOS Profiles page -------------------------------------------------

fn profiles_view<'a>(app: &'a App, p: Palette) -> Element<'a, Message> {
    let mut children: Vec<Element<'a, Message>> = vec![page_title(
        p,
        "MuliOS Profiles",
        "Kernel profiles through mulios-profile. Apply opens a pkexec prompt; Settings never runs as root.",
    )];
    match &app.state.profiles {
        None => {
            children.push(
                container(t("Loading profiles…", 13.0, p.muted))
                    .padding(10)
                    .into(),
            );
        }
        Some(Err(error)) => {
            children.push(
                container(
                    Column::with_children(vec![
                        t("Profiles are unavailable.", 14.0, p.danger).into(),
                        t(error.clone(), 13.0, p.text).into(),
                    ])
                    .spacing(6),
                )
                .padding(12)
                .style(card_style(p))
                .into(),
            );
        }
        Some(Ok(profiles)) => {
            let active = profiles.active.clone().unwrap_or_else(|| "Unknown".into());
            children.push(
                container(
                    Row::with_children(vec![
                        t("Active profile", 13.0, p.muted).into(),
                        t(active, 14.0, p.text).into(),
                    ])
                    .spacing(10),
                )
                .padding(12)
                .style(card_style(p))
                .into(),
            );
            for profile in &profiles.list {
                let mut rows: Vec<Element<'a, Message>> = Vec::new();
                rows.push(t(profile.description.clone(), 13.0, p.text).into());
                if !profile.settings.is_empty() {
                    let preview: Vec<Element<'a, Message>> = profile
                        .settings
                        .iter()
                        .map(|(key, value)| t(format!("{key} = {value}"), 12.0, p.muted).into())
                        .collect();
                    rows.push(
                        container(Column::with_children(preview).spacing(2))
                            .padding(8)
                            .width(Length::Fill)
                            .style(move |_| container::Style {
                                background: fill(p.field),
                                border: Border {
                                    radius: 8.0.into(),
                                    ..Default::default()
                                },
                                ..Default::default()
                            })
                            .into(),
                    );
                }
                match &app.profiles_flow {
                    ProfileFlow::DryRunRunning(name) if name == &profile.name => {
                        rows.push(t("Running dry run…", 13.0, p.muted).into());
                    }
                    ProfileFlow::Applying(name) if name == &profile.name => {
                        rows.push(
                            t(
                                "Applying profile… (pkexec prompt may appear)",
                                13.0,
                                p.muted,
                            )
                            .into(),
                        );
                    }
                    ProfileFlow::ConfirmApply { name, preview } if name == &profile.name => {
                        rows.push(t("Dry run preview", 13.0, p.muted).into());
                        rows.push(
                            container(t(preview.clone(), 12.0, p.text))
                                .padding(8)
                                .width(Length::Fill)
                                .style(move |_| container::Style {
                                    background: fill(p.field),
                                    border: Border {
                                        radius: 8.0.into(),
                                        ..Default::default()
                                    },
                                    ..Default::default()
                                })
                                .into(),
                        );
                        rows.push(
                            t(
                                "No rollback command exists. Apply this profile now?",
                                13.0,
                                p.danger,
                            )
                            .into(),
                        );
                        rows.push(
                            Row::with_children(vec![
                                action(
                                    p,
                                    "Apply now",
                                    true,
                                    Some(Message::ProfileApply(profile.name.clone())),
                                ),
                                action(p, "Cancel", false, Some(Message::ProfileCancel)),
                            ])
                            .spacing(8)
                            .into(),
                        );
                    }
                    ProfileFlow::Result { name, result } if name == &profile.name => {
                        let (label, color) = match result {
                            Ok(output) if output.trim().is_empty() => ("Done.".to_owned(), p.text),
                            Ok(output) => (output.trim().to_owned(), p.text),
                            Err(error) => (format!("Failed: {error}"), p.danger),
                        };
                        rows.push(t(label, 13.0, color).into());
                        rows.push(action(p, "Back", false, Some(Message::ProfileCancel)));
                    }
                    _ => {
                        rows.push(action(
                            p,
                            "Dry run",
                            false,
                            Some(Message::ProfileDryRun(profile.name.clone())),
                        ));
                    }
                }
                children.push(card(p, &profile.name, rows));
            }
        }
    }
    scrollable(Column::with_children(children).spacing(14))
        .height(Length::Fill)
        .into()
}

// ---- Root view ------------------------------------------------------------

pub fn view(app: &App) -> Element<'_, Message> {
    let p = app.palette();
    let content: Element<'_, Message> = if app.searching() {
        search_view(app, p)
    } else {
        match app.state.selected {
            Page::Appearance => appearance_view(app, p),
            Page::Profiles => profiles_view(app, p),
            page => generic_page(app, p, page),
        }
    };
    let body = Row::with_children(vec![
        sidebar(app, p),
        container(
            Column::with_children(vec![content])
                .padding(22)
                .width(Length::Fill)
                .height(Length::Fill),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .into(),
    ])
    .height(Length::Fill);
    container(body)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_| container::Style {
            background: fill(p.bg),
            text_color: Some(p.text),
            ..Default::default()
        })
        .into()
}
