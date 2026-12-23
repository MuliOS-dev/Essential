//! Settings UI model: search, keyboard navigation, two-step reset and all
//! appearance writes through `essential-appearance`. No iced types here so
//! the logic is unit-tested directly.

use crate::distro::Distro;
use crate::info::{Row, Section};
use crate::mulios::Profiles;
use crate::pages::{Page, SETTINGS, visible_pages};
use essential_appearance::{
    Accent, Appearance, AppearanceError, GlassComponent, MaterialPreset, MotionPreset,
    QualityPreset, SurfaceTint, ThemeMode, load_or_default, save,
};
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hit {
    pub page: Page,
    pub title: String,
    pub detail: String,
}

const HIT_LIMIT: usize = 40;

/// Search pages, setting controls, loaded hardware rows and MuliOS profiles.
pub fn search(
    query: &str,
    pages: &[Page],
    sections: &BTreeMap<Page, Vec<Section>>,
    profiles: Option<&Result<Profiles, String>>,
) -> Vec<Hit> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return Vec::new();
    }
    let matches = |text: &str| text.to_lowercase().contains(&query);
    let mut hits = Vec::new();
    for &page in pages {
        if matches(page.title()) || matches(page.keywords()) {
            hits.push(Hit {
                page,
                title: page.title().into(),
                detail: format!("{} page", page.group().title()),
            });
        }
    }
    for descriptor in SETTINGS {
        if pages.contains(&descriptor.page)
            && (matches(descriptor.title) || matches(descriptor.detail))
        {
            hits.push(Hit {
                page: descriptor.page,
                title: descriptor.title.into(),
                detail: descriptor.detail.into(),
            });
        }
    }
    for &page in pages {
        for section in sections.get(&page).into_iter().flatten() {
            if matches(&section.title) {
                hits.push(Hit {
                    page,
                    title: section.title.clone(),
                    detail: page.title().into(),
                });
            }
            for row in &section.rows {
                if matches(&row.label) || matches(&row.value) {
                    hits.push(Hit {
                        page,
                        title: row.label.clone(),
                        detail: format!("{} · {}", row.value, page.title()),
                    });
                }
            }
        }
    }
    if pages.contains(&Page::Profiles)
        && let Some(Ok(profiles)) = profiles
    {
        for profile in &profiles.list {
            if matches(&profile.name) || matches(&profile.description) {
                hits.push(Hit {
                    page: Page::Profiles,
                    title: profile.name.clone(),
                    detail: if profile.description.is_empty() {
                        "MuliOS profile".into()
                    } else {
                        profile.description.clone()
                    },
                });
            }
        }
    }
    hits.truncate(HIT_LIMIT);
    hits
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyAction {
    Up,
    Down,
    Enter,
    Escape,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeyOutcome {
    None,
    PageSelected(Page),
    SearchChanged,
    ResetCancelled,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ResetFlow {
    #[default]
    Idle,
    Armed,
}

/// Every appearance control writes one of these. The shared model applies
/// it, clamps it and saves `appearance.toml` atomically.
#[derive(Clone, Debug, PartialEq)]
pub enum SettingsChange {
    SetMode(ThemeMode),
    SetAccent(Accent),
    SetTransparency(f32),
    SetBlur(f32),
    SetBlurRadius(f32),
    SetShine(f32),
    SetRefraction(f32),
    SetDispersion(f32),
    SetSurfaceTint(SurfaceTint),
    SetMaterial(MaterialPreset),
    SetComponentMaterial(GlassComponent, Option<MaterialPreset>),
    SetQuality(QualityPreset),
    SetCornerRadius(f32),
    SetMotionPreset(MotionPreset),
    SetMotionSpeed(f32),
    SetReduceMotion(bool),
    SetReduceTransparency(bool),
    SetReducedEffects(bool),
    SetAnimations(bool),
    SetContrastGuard(bool),
    SetHotCorners(bool),
    SetHotCornerSize(u32),
}

impl SettingsChange {
    pub fn apply_to(&self, appearance: &mut Appearance) {
        match self {
            SettingsChange::SetMode(value) => appearance.mode = *value,
            SettingsChange::SetAccent(value) => appearance.accent = *value,
            SettingsChange::SetTransparency(value) => appearance.transparency = *value,
            SettingsChange::SetBlur(value) => appearance.blur = *value,
            SettingsChange::SetBlurRadius(value) => appearance.blur_radius = *value,
            SettingsChange::SetShine(value) => appearance.shine = *value,
            SettingsChange::SetRefraction(value) => appearance.refraction = *value,
            SettingsChange::SetDispersion(value) => appearance.dispersion = *value,
            SettingsChange::SetSurfaceTint(value) => appearance.surface_tint = *value,
            SettingsChange::SetMaterial(value) => appearance.material = *value,
            SettingsChange::SetComponentMaterial(component, value) => {
                if let Some(value) = value {
                    appearance.component_materials.insert(*component, *value);
                } else {
                    appearance.component_materials.remove(component);
                }
            }
            SettingsChange::SetQuality(value) => appearance.quality = *value,
            SettingsChange::SetCornerRadius(value) => appearance.corner_radius = *value,
            SettingsChange::SetMotionPreset(value) => appearance.motion_preset = *value,
            SettingsChange::SetMotionSpeed(value) => appearance.motion_speed = *value,
            SettingsChange::SetReduceMotion(value) => appearance.reduce_motion = *value,
            SettingsChange::SetReduceTransparency(value) => appearance.reduce_transparency = *value,
            SettingsChange::SetReducedEffects(value) => appearance.reduced_effects = *value,
            SettingsChange::SetAnimations(value) => appearance.animations = *value,
            SettingsChange::SetContrastGuard(value) => appearance.contrast_guard = *value,
            SettingsChange::SetHotCorners(value) => appearance.hot_corners = *value,
            SettingsChange::SetHotCornerSize(value) => appearance.hot_corner_size = *value,
        }
    }
}

#[derive(Clone, Debug)]
pub struct SettingsState {
    pub appearance: Appearance,
    pub path: PathBuf,
    pub distro: Distro,
    pub pages: Vec<Page>,
    pub selected: Page,
    pub search: String,
    pub search_active: bool,
    pub hits: Vec<Hit>,
    pub cursor: usize,
    pub reset: ResetFlow,
    pub sections: BTreeMap<Page, Vec<Section>>,
    pub profiles: Option<Result<Profiles, String>>,
    pub load_error: Option<String>,
}

impl SettingsState {
    /// Load `appearance.toml` from `path`. A missing file uses defaults; a
    /// broken file keeps defaults and records `load_error`.
    pub fn new(
        path: impl Into<PathBuf>,
        distro: Distro,
        richer_distro: bool,
        plasma_available: bool,
    ) -> Self {
        let path = path.into();
        let (appearance, load_error) = match load_or_default(&path) {
            Ok(appearance) => (appearance, None),
            Err(error) => (Appearance::default(), Some(error.to_string())),
        };
        let pages = visible_pages(richer_distro, plasma_available);
        let selected = if pages.contains(&Page::Appearance) {
            Page::Appearance
        } else {
            pages[0]
        };
        Self {
            appearance,
            path,
            distro,
            pages,
            selected,
            search: String::new(),
            search_active: false,
            hits: Vec::new(),
            cursor: 0,
            reset: ResetFlow::Idle,
            sections: BTreeMap::new(),
            profiles: None,
            load_error,
        }
    }

    pub fn recompute_hits(&mut self) {
        self.hits = search(
            &self.search,
            &self.pages,
            &self.sections,
            self.profiles.as_ref(),
        );
        if self.cursor >= self.hits.len() {
            self.cursor = self.hits.len().saturating_sub(1);
        }
    }

    pub fn set_search(&mut self, value: String) {
        self.search = value;
        self.cursor = 0;
        self.recompute_hits();
    }

    pub fn open_search(&mut self) {
        self.search_active = true;
    }

    pub fn set_sections(&mut self, page: Page, sections: Vec<Section>) {
        self.sections.insert(page, sections);
        self.recompute_hits();
    }

    pub fn set_profiles(&mut self, profiles: Result<Profiles, String>) {
        self.profiles = Some(profiles);
        self.recompute_hits();
    }

    /// Select a visible page. Closes search and clears its query.
    pub fn select(&mut self, page: Page) {
        if self.pages.contains(&page) {
            self.selected = page;
        }
        self.search_active = false;
        self.search.clear();
        self.hits.clear();
        self.cursor = 0;
    }

    /// Keyboard navigation: Up/Down over search hits or sidebar; Enter opens
    /// the hit; Escape clears search, leaves search, or cancels reset.
    pub fn key(&mut self, action: KeyAction) -> KeyOutcome {
        let searching = self.search_active && !self.search.trim().is_empty();
        match action {
            KeyAction::Up | KeyAction::Down if searching => {
                if self.hits.is_empty() {
                    return KeyOutcome::None;
                }
                let delta = if matches!(action, KeyAction::Down) {
                    1isize
                } else {
                    -1
                };
                let len = self.hits.len() as isize;
                self.cursor = ((self.cursor as isize + delta).rem_euclid(len)) as usize;
                KeyOutcome::SearchChanged
            }
            KeyAction::Up | KeyAction::Down => {
                let len = self.pages.len();
                if len == 0 {
                    return KeyOutcome::None;
                }
                let current = self
                    .pages
                    .iter()
                    .position(|page| *page == self.selected)
                    .unwrap_or(0) as isize;
                let delta = if matches!(action, KeyAction::Down) {
                    1
                } else {
                    -1
                };
                let next = (current + delta).rem_euclid(len as isize) as usize;
                self.selected = self.pages[next];
                KeyOutcome::PageSelected(self.selected)
            }
            KeyAction::Enter => {
                if searching {
                    if let Some(hit) = self.hits.get(self.cursor).cloned() {
                        self.select(hit.page);
                        return KeyOutcome::PageSelected(hit.page);
                    }
                    KeyOutcome::None
                } else {
                    self.open_search();
                    KeyOutcome::SearchChanged
                }
            }
            KeyAction::Escape => {
                if !self.search.is_empty() {
                    self.search.clear();
                    self.hits.clear();
                    self.cursor = 0;
                    KeyOutcome::SearchChanged
                } else if self.search_active {
                    self.search_active = false;
                    KeyOutcome::SearchChanged
                } else if self.reset == ResetFlow::Armed {
                    self.reset = ResetFlow::Idle;
                    KeyOutcome::ResetCancelled
                } else {
                    KeyOutcome::None
                }
            }
        }
    }

    /// Apply one appearance control change, sanitize and save atomically.
    /// On a save error the previous value is restored.
    pub fn apply_change(&mut self, change: SettingsChange) -> Result<(), AppearanceError> {
        let previous = self.appearance.clone();
        change.apply_to(&mut self.appearance);
        self.appearance.sanitize();
        if let Err(error) = save(&self.path, &self.appearance) {
            self.appearance = previous;
            return Err(error);
        }
        Ok(())
    }

    /// Apply a change from another process via `AppearanceWatcher`.
    pub fn apply_external(&mut self, mut appearance: Appearance) {
        appearance.sanitize();
        self.appearance = appearance;
        self.reset = ResetFlow::Idle;
    }

    pub fn reset_request(&mut self) {
        if self.reset == ResetFlow::Idle {
            self.reset = ResetFlow::Armed;
        }
    }

    pub fn reset_cancel(&mut self) {
        self.reset = ResetFlow::Idle;
    }

    /// Second step of the reset. Only an armed reset writes defaults.
    pub fn reset_confirm(&mut self) -> Result<bool, AppearanceError> {
        if self.reset != ResetFlow::Armed {
            return Ok(false);
        }
        let defaults = Appearance::default();
        save(&self.path, &defaults)?;
        self.appearance = defaults;
        self.reset = ResetFlow::Idle;
        Ok(true)
    }

    pub fn is_dark(&self, system_dark: bool) -> bool {
        self.appearance.mode.is_dark(system_dark)
    }
}

/// Rows for one plain section, useful to the UI and tests.
pub fn section_rows(section: &Section) -> Vec<Row> {
    section.rows.clone()
}
