use crate::backend::ProfileManager;
use crate::model::{DiffEntry, Preview, Status};
use cosmic::app::Task;
use cosmic::iced::{Alignment, Length};
use cosmic::prelude::*;
use cosmic::widget::{self, button};
use cosmic::{executor, Core, Element};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OperationKind {
    DryRun,
    Apply,
}

#[derive(Clone, Debug)]
struct Operation {
    kind: OperationKind,
    running: bool,
    result: Option<Result<String, String>>,
}

#[derive(Clone, Debug)]
pub enum Message {
    Retry,
    Refresh,
    SelectProfile(String),
    Loaded {
        profiles: Vec<String>,
        status: Status,
        selected: Option<String>,
        preview: Option<Preview>,
        diff: Vec<DiffEntry>,
    },
    LoadFailed(String),
    ProfileDetailsLoaded {
        profile: String,
        result: Result<(Preview, Vec<DiffEntry>), String>,
    },
    DryRun,
    DryRunFinished(Result<String, String>),
    Apply,
    ApplyFinished(Result<String, String>),
    DismissOperation,
}

pub struct ProfilesApp {
    core: Core,
    manager: Option<ProfileManager>,
    missing_manager: Option<String>,
    loading: bool,
    details_loading: bool,
    profiles: Vec<String>,
    selected: Option<String>,
    status: Option<Status>,
    preview: Option<Preview>,
    diff: Vec<DiffEntry>,
    error: Option<String>,
    operation: Option<Operation>,
}

impl cosmic::Application for ProfilesApp {
    type Executor = executor::Default;
    type Flags = ();
    type Message = Message;

    const APP_ID: &'static str = "io.mulios.Profiles";

    fn core(&self) -> &Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }

    fn init(core: Core, _flags: ()) -> (Self, Task<Self::Message>) {
        let mut app = Self {
            core,
            manager: None,
            missing_manager: None,
            loading: false,
            details_loading: false,
            profiles: Vec::new(),
            selected: None,
            status: None,
            preview: None,
            diff: Vec::new(),
            error: None,
            operation: None,
        };
        app.set_header_title("MuliOS Profiles".to_string());
        let task = app.begin_load();
        (app, task)
    }

    fn update(&mut self, message: Self::Message) -> Task<Self::Message> {
        match message {
            Message::Retry | Message::Refresh => self.begin_load(),
            Message::SelectProfile(profile) => self.select_profile(profile),
            Message::Loaded {
                profiles,
                status,
                selected,
                preview,
                diff,
            } => {
                self.loading = false;
                self.details_loading = false;
                self.error = None;
                self.profiles = profiles;
                self.status = Some(status);
                self.selected = selected;
                self.preview = preview;
                self.diff = diff;
                Task::none()
            }
            Message::LoadFailed(message) => {
                self.loading = false;
                self.details_loading = false;
                self.error = Some(message);
                Task::none()
            }
            Message::ProfileDetailsLoaded { profile, result } => {
                if self.selected.as_deref() != Some(profile.as_str()) {
                    return Task::none();
                }
                self.details_loading = false;
                match result {
                    Ok((preview, diff)) => {
                        self.preview = Some(preview);
                        self.diff = diff;
                        self.error = None;
                    }
                    Err(message) => self.error = Some(message),
                }
                Task::none()
            }
            Message::DryRun => self.start_dry_run(),
            Message::Apply => self.start_apply(),
            Message::DryRunFinished(result) => {
                if let Some(operation) = &mut self.operation {
                    operation.running = false;
                    operation.result = Some(result);
                }
                Task::none()
            }
            Message::ApplyFinished(result) => {
                let succeeded = result.is_ok();
                if let Some(operation) = &mut self.operation {
                    operation.running = false;
                    operation.result = Some(result);
                }
                if succeeded {
                    self.begin_load()
                } else {
                    Task::none()
                }
            }
            Message::DismissOperation => {
                self.operation = None;
                Task::none()
            }
        }
    }

    fn view(&self) -> Element<'_, Self::Message> {
        if let Some(message) = &self.missing_manager {
            return self.missing_manager_view(message);
        }

        if self.loading && self.profiles.is_empty() {
            return centered_card(column(vec![
                widget::text::title2("Loading profiles...").into(),
                widget::text::body("Reading profiles from mulios-profile.").into(),
            ]));
        }

        if let Some(error) = &self.error {
            if self.profiles.is_empty() {
                return centered_card(column(vec![
                    widget::text::title2("Could not load profiles").into(),
                    widget::text::body(error.clone()).into(),
                    widget::button::standard("Retry")
                        .on_press(Message::Retry)
                        .into(),
                ]));
            }
        }

        let mut root_items = vec![self.status_view()];
        if let Some(error) = &self.error {
            root_items.push(card(column(vec![
                widget::text::heading("Error").into(),
                widget::text::body(error.clone()).into(),
            ])));
        }

        let mut profile_buttons = Vec::new();
        let active_profile = self
            .status
            .as_ref()
            .map(|status| status.active_profile.clone())
            .unwrap_or_else(|| "none".to_string());
        for profile in &self.profiles {
            let label = if profile == &active_profile {
                format!("{profile} (active)")
            } else {
                profile.clone()
            };
            let button = if self.selected.as_deref() == Some(profile.as_str()) {
                button::suggested(label)
            } else {
                button::standard(label)
            };
            profile_buttons.push(
                button
                    .on_press(Message::SelectProfile(profile.clone()))
                    .width(Length::Fill)
                    .into(),
            );
        }
        let list_card = widget::container(column(profile_buttons))
            .class(cosmic::theme::Container::Card)
            .padding(16)
            .width(Length::Fixed(230.0))
            .height(Length::Fill);

        let details_card = widget::container(widget::scrollable(self.details_view()))
            .class(cosmic::theme::Container::Card)
            .padding(16)
            .width(Length::FillPortion(3))
            .height(Length::Fill);

        let main_row = widget::row::with_capacity(2)
            .push(list_card)
            .push(details_card)
            .spacing(cosmic::theme::spacing().space_s)
            .height(Length::Fill)
            .width(Length::Fill);
        root_items.push(main_row.into());

        if let Some(operation) = &self.operation {
            root_items.push(self.operation_view(operation));
        }

        widget::container(column(root_items))
            .padding(16)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }
}

impl ProfilesApp {
    fn begin_load(&mut self) -> Task<Message> {
        self.error = None;
        let manager = match ProfileManager::discover() {
            Ok(manager) => manager,
            Err(error) => {
                self.loading = false;
                self.details_loading = false;
                self.missing_manager = Some(error.to_string());
                return Task::none();
            }
        };
        self.missing_manager = None;
        self.manager = Some(manager.clone());
        self.loading = true;
        cosmic::task::future(async move {
            let profiles = match manager.list() {
                Ok(profiles) => profiles,
                Err(error) => return Message::LoadFailed(error.to_string()),
            };
            let status = match manager.status() {
                Ok(status) => status,
                Err(error) => return Message::LoadFailed(error.to_string()),
            };
            let selected = profiles.first().cloned();
            let (preview, diff) = match &selected {
                Some(profile) => {
                    let preview = match manager.preview(profile) {
                        Ok(preview) => preview,
                        Err(error) => return Message::LoadFailed(error.to_string()),
                    };
                    let diff = match manager.diff(profile) {
                        Ok(diff) => diff,
                        Err(error) => return Message::LoadFailed(error.to_string()),
                    };
                    (Some(preview), diff)
                }
                None => (None, Vec::new()),
            };
            Message::Loaded {
                profiles,
                status,
                selected,
                preview,
                diff,
            }
        })
    }

    fn select_profile(&mut self, profile: String) -> Task<Message> {
        if self.selected.as_deref() == Some(profile.as_str()) && self.preview.is_some() {
            return Task::none();
        }
        let Some(manager) = self.manager.clone() else {
            return Task::none();
        };
        self.selected = Some(profile.clone());
        self.preview = None;
        self.diff.clear();
        self.details_loading = true;
        self.error = None;
        cosmic::task::future(async move {
            let result = (|| {
                let preview = manager.preview(&profile).map_err(|e| e.to_string())?;
                let diff = manager.diff(&profile).map_err(|e| e.to_string())?;
                Ok((preview, diff))
            })();
            Message::ProfileDetailsLoaded { profile, result }
        })
    }

    fn start_dry_run(&mut self) -> Task<Message> {
        if self.is_busy() {
            return Task::none();
        }
        let (Some(manager), Some(profile)) = (self.manager.clone(), self.selected.clone()) else {
            return Task::none();
        };
        self.operation = Some(Operation {
            kind: OperationKind::DryRun,
            running: true,
            result: None,
        });
        cosmic::task::future(async move {
            Message::DryRunFinished(
                manager
                    .apply_dry_run(&profile)
                    .map_err(|error| error.to_string()),
            )
        })
    }

    fn start_apply(&mut self) -> Task<Message> {
        if self.is_busy() {
            return Task::none();
        }
        let (Some(manager), Some(profile)) = (self.manager.clone(), self.selected.clone()) else {
            return Task::none();
        };
        self.operation = Some(Operation {
            kind: OperationKind::Apply,
            running: true,
            result: None,
        });
        cosmic::task::future(async move {
            Message::ApplyFinished(
                manager
                    .apply_privileged(&profile)
                    .map_err(|error| error.to_string()),
            )
        })
    }

    fn is_busy(&self) -> bool {
        self.loading
            || self.details_loading
            || self
                .operation
                .as_ref()
                .map(|operation| operation.running)
                .unwrap_or(false)
    }

    fn missing_manager_view(&self, message: &str) -> Element<'_, Message> {
        centered_card(column(vec![
            widget::text::title2("MuliOS profile manager is not installed").into(),
            widget::text::body(
                "The mulios-profile command was not found in PATH. No profiles are shown.",
            )
            .into(),
            widget::text::body(message.to_string()).into(),
            widget::button::standard("Retry")
                .on_press(Message::Retry)
                .into(),
        ]))
    }

    fn status_view(&self) -> Element<'_, Message> {
        let mut items = vec![widget::text::title3("MuliOS Profiles").into()];
        if let Some(status) = &self.status {
            let scheduler = if let Some(active) = &status.scheduler.active {
                format!(
                    "{} (target: {})",
                    active,
                    status.scheduler.profile.as_deref().unwrap_or("EEVDF")
                )
            } else {
                format!(
                    "EEVDF (target: {})",
                    status.scheduler.profile.as_deref().unwrap_or("EEVDF")
                )
            };
            items.push(
                widget::text::body(format!("Active profile: {}", status.active_profile)).into(),
            );
            items.push(widget::text::body(format!("Kernel: {}", status.kernel_release)).into());
            items.push(widget::text::body(format!("Scheduler: {scheduler}")).into());
            if status.pending {
                items.push(widget::text::body("Pending actions:").into());
                for action in &status.pending_actions {
                    items.push(widget::text::body(format!("  - {action}")).into());
                }
            }
            if !status.groups.is_empty() {
                items.push(
                    widget::text::body(format!("Optional groups: {}", status.groups.join(", ")))
                        .into(),
                );
            }
            if !status.unavailable_keys.is_empty() {
                items.push(
                    widget::text::body(format!(
                        "Unavailable keys: {}",
                        status.unavailable_keys.join(", ")
                    ))
                    .into(),
                );
            }
            for (file, keys) in &status.conflicts {
                items.push(
                    widget::text::body(format!("Conflict in {file}: {}", keys.join(", "))).into(),
                );
            }
        }
        items.push(
            widget::button::standard("Refresh")
                .on_press(Message::Refresh)
                .into(),
        );
        card(column(items))
    }

    fn details_view(&self) -> Element<'_, Message> {
        let Some(profile) = &self.selected else {
            return column(vec![widget::text::body("Select a profile.").into()]);
        };
        let mut items: Vec<Element<'_, Message>> = Vec::new();
        let mut actions = widget::row::with_capacity(2)
            .push(widget::button::standard("Dry run").on_press(Message::DryRun));
        let mut apply = widget::button::suggested("Apply profile");
        if !self.is_busy() {
            apply = apply.on_press(Message::Apply);
        }
        actions = actions.push(apply);
        items.push(
            actions
                .spacing(cosmic::theme::spacing().space_s)
                .into(),
        );

        if self.details_loading {
            items.push(widget::text::body("Loading profile details...").into());
        }

        if let Some(preview) = &self.preview {
            items.push(widget::text::title2(preview.name.clone()).into());
            items.push(widget::text::caption(format!("Profile: {}", preview.profile)).into());
            items.push(widget::text::body(preview.description.clone()).into());

            items.push(widget::text::heading("Settings").into());
            for (key, value) in &preview.settings {
                items.push(widget::text::body(format!("{key} = {value}")).into());
            }

            items.push(widget::text::heading("Packages").into());
            items.push(
                widget::text::body(format!(
                    "Repo: {}",
                    if preview.packages.repo.is_empty() {
                        "none".to_string()
                    } else {
                        preview.packages.repo.join(", ")
                    }
                ))
                .into(),
            );
            if !preview.packages.aur.is_empty() {
                items.push(
                    widget::text::body(format!(
                        "AUR (manual): {}",
                        preview.packages.aur.join(", ")
                    ))
                    .into(),
                );
            }
            for (group, packages) in &preview.packages.optional_groups {
                items.push(
                    widget::text::body(format!(
                        "Optional group {group}: {}",
                        if packages.is_empty() {
                            "empty".to_string()
                        } else {
                            packages.join(", ")
                        }
                    ))
                    .into(),
                );
            }
            if !preview.groups.is_empty() {
                items.push(
                    widget::text::body(format!(
                        "Available groups: {}",
                        preview.groups.join(", ")
                    ))
                    .into(),
                );
            }

            items.push(widget::text::heading("Services").into());
            items.push(
                widget::text::body(format!(
                    "Enable: {}",
                    if preview.services.enable.is_empty() {
                        "none".to_string()
                    } else {
                        preview.services.enable.join(", ")
                    }
                ))
                .into(),
            );
            items.push(
                widget::text::body(format!(
                    "Disable: {}",
                    if preview.services.disable.is_empty() {
                        "none".to_string()
                    } else {
                        preview.services.disable.join(", ")
                    }
                ))
                .into(),
            );

            items.push(widget::text::heading("Scheduler").into());
            let scheduler = match &preview.scheduler.profile {
                Some(profile) => match &preview.scheduler.command {
                    Some(command) => format!("{profile} ({})", command.join(" ")),
                    None => profile.clone(),
                },
                None => "kernel default (EEVDF)".to_string(),
            };
            items.push(widget::text::body(scheduler).into());

            if !preview.warnings.is_empty() {
                items.push(widget::text::heading("Warnings").into());
                for warning in &preview.warnings {
                    items.push(widget::text::body(warning.clone()).into());
                }
            }
        } else if !self.details_loading {
            items.push(widget::text::body(format!("Selected profile: {profile}")).into());
        }

        if !self.diff.is_empty() {
            items.push(widget::text::heading("Runtime differences").into());
            for entry in &self.diff {
                items.push(
                    widget::text::body(format!(
                        "{}: {} -> {}",
                        entry.key, entry.before, entry.after
                    ))
                    .into(),
                );
                items.push(widget::text::caption(entry.description.clone()).into());
            }
        }

        column(items)
    }

    fn operation_view(&self, operation: &Operation) -> Element<'_, Message> {
        let title = match operation.kind {
            OperationKind::DryRun => "Dry run",
            OperationKind::Apply => "Apply profile",
        };
        let mut items: Vec<Element<'_, Message>> = vec![widget::text::heading(title).into()];
        if operation.running {
            items.push(widget::text::body("Running...").into());
        }
        if let Some(result) = &operation.result {
            match result {
                Ok(output) => items.push(widget::text::monotext(output.clone()).into()),
                Err(error) => items.push(widget::text::body(error.clone()).into()),
            }
        }
        items.push(
            widget::button::text("Dismiss")
                .on_press(Message::DismissOperation)
                .into(),
        );
        card(column(items))
    }
}

fn centered_card<'a>(content: Element<'a, Message>) -> Element<'a, Message> {
    widget::container(card(content))
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .padding(32)
        .into()
}

fn card<'a>(content: Element<'a, Message>) -> Element<'a, Message> {
    widget::container(content)
        .class(cosmic::theme::Container::Card)
        .padding(16)
        .width(Length::Fill)
        .into()
}

fn column<'a>(items: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    let mut column = widget::column::with_capacity(items.len());
    for item in items {
        column = column.push(item);
    }
    column
        .spacing(cosmic::theme::spacing().space_s)
        .width(Length::Fill)
        .into()
}
