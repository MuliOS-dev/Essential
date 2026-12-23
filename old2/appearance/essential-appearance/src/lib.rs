//! The one authoritative appearance model: `~/.config/essential-de/appearance.toml`.
//!
//! Every app (shell, settings, vitrine, greeter, lock) and the Aluminium
//! compositor use this crate. There is one corner-radius value, one material
//! preset set and one motion preset set. Changes arrive as events from an
//! inotify watcher; there is no polling.

use serde::{Deserialize, Deserializer, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::JoinHandle;
use std::time::Duration;
use thiserror::Error;

pub const CONFIG_DIR: &str = "essential-de";
pub const CONFIG_FILE: &str = "appearance.toml";
pub const DEFAULT_CORNER_RADIUS: f32 = 22.0;
pub const DEFAULT_BLUR_RADIUS: f32 = 24.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeMode {
    #[default]
    #[serde(alias = "auto")]
    System,
    Light,
    Dark,
}

impl ThemeMode {
    pub const ALL: [ThemeMode; 3] = [ThemeMode::System, ThemeMode::Light, ThemeMode::Dark];
    pub fn label(self) -> &'static str {
        match self {
            ThemeMode::System => "System",
            ThemeMode::Light => "Light",
            ThemeMode::Dark => "Dark",
        }
    }
    /// Resolve the active theme. `system_dark` comes from the platform once.
    pub fn is_dark(self, system_dark: bool) -> bool {
        match self {
            ThemeMode::System => system_dark,
            ThemeMode::Light => false,
            ThemeMode::Dark => true,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Accent {
    #[default]
    Blue,
    Purple,
    Pink,
    Red,
    Orange,
    Yellow,
    Green,
    Graphite,
}

impl Accent {
    pub const ALL: [Accent; 8] = [
        Accent::Blue,
        Accent::Purple,
        Accent::Pink,
        Accent::Red,
        Accent::Orange,
        Accent::Yellow,
        Accent::Green,
        Accent::Graphite,
    ];
    /// sRGB accent colour in 0..=1, used for controls only.
    pub fn rgb(self) -> [f32; 3] {
        let (r, g, b) = match self {
            Accent::Blue => (0x0A, 0x84, 0xFF),
            Accent::Purple => (0xBF, 0x5A, 0xF2),
            Accent::Pink => (0xFF, 0x37, 0x5F),
            Accent::Red => (0xFF, 0x45, 0x3A),
            Accent::Orange => (0xFF, 0x9F, 0x0A),
            Accent::Yellow => (0xFF, 0xD6, 0x0A),
            Accent::Green => (0x30, 0xD1, 0x58),
            Accent::Graphite => (0x8E, 0x8E, 0x93),
        };
        [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0]
    }
    pub fn label(self) -> &'static str {
        match self {
            Accent::Blue => "Blue",
            Accent::Purple => "Purple",
            Accent::Pink => "Pink",
            Accent::Red => "Red",
            Accent::Orange => "Orange",
            Accent::Yellow => "Yellow",
            Accent::Green => "Green",
            Accent::Graphite => "Graphite",
        }
    }
}

/// Surface tint family for glass bodies. Accent stays on controls.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SurfaceTint {
    #[default]
    Neutral,
    Cool,
    Warm,
    Graphite,
}

impl SurfaceTint {
    pub const ALL: [SurfaceTint; 4] = [
        SurfaceTint::Neutral,
        SurfaceTint::Cool,
        SurfaceTint::Warm,
        SurfaceTint::Graphite,
    ];
    pub fn label(self) -> &'static str {
        match self {
            SurfaceTint::Neutral => "Neutral",
            SurfaceTint::Cool => "Cool",
            SurfaceTint::Warm => "Warm",
            SurfaceTint::Graphite => "Graphite",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MaterialPreset {
    Clear,
    #[default]
    Liquid,
    Frosted,
    Smoked,
    LiquidGlass,
}

impl MaterialPreset {
    pub const ALL: [MaterialPreset; 5] = [
        MaterialPreset::Clear,
        MaterialPreset::Liquid,
        MaterialPreset::Frosted,
        MaterialPreset::Smoked,
        MaterialPreset::LiquidGlass,
    ];
    pub fn label(self) -> &'static str {
        match self {
            MaterialPreset::Clear => "Clear",
            MaterialPreset::Liquid => "Liquid",
            MaterialPreset::Frosted => "Frosted",
            MaterialPreset::Smoked => "Smoked",
            MaterialPreset::LiquidGlass => "Liquid Glass",
        }
    }
    /// (tint multiplier, blur multiplier, refraction multiplier).
    pub fn factors(self) -> (f32, f32, f32) {
        match self {
            MaterialPreset::Clear => (0.55, 0.80, 0.70),
            MaterialPreset::Liquid => (1.00, 1.00, 1.00),
            MaterialPreset::Frosted => (1.35, 1.35, 0.40),
            MaterialPreset::Smoked => (1.60, 1.10, 0.60),
            MaterialPreset::LiquidGlass => (0.85, 1.15, 1.25),
        }
    }
}

/// A compositor surface role with a named material profile. Component choices
/// are optional overrides; when absent, the global material preset is used.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GlassComponent {
    Window,
    Menu,
    Popup,
    Dock,
    Panel,
    Notification,
    Launcher,
    Widget,
}

impl GlassComponent {
    /// Roles that have named material profiles in the current compositor.
    pub const CURRENT: [GlassComponent; 4] = [
        GlassComponent::Window,
        GlassComponent::Menu,
        GlassComponent::Popup,
        GlassComponent::Dock,
    ];

    pub const ALL: [GlassComponent; 8] = [
        GlassComponent::Window,
        GlassComponent::Menu,
        GlassComponent::Popup,
        GlassComponent::Dock,
        GlassComponent::Panel,
        GlassComponent::Notification,
        GlassComponent::Launcher,
        GlassComponent::Widget,
    ];

    pub fn label(self) -> &'static str {
        match self {
            GlassComponent::Window => "Windows",
            GlassComponent::Menu => "Menus",
            GlassComponent::Popup => "Popups",
            GlassComponent::Dock => "Dock",
            GlassComponent::Panel => "Panels",
            GlassComponent::Notification => "Notifications",
            GlassComponent::Launcher => "Launcher",
            GlassComponent::Widget => "Widgets",
        }
    }

    /// Map an advertised compositor material profile to its settings role.
    pub fn from_material_name(name: &str) -> Option<Self> {
        match name {
            "window-chrome" => Some(GlassComponent::Window),
            "floating-menu" => Some(GlassComponent::Menu),
            "glass-popup" => Some(GlassComponent::Popup),
            "dock" => Some(GlassComponent::Dock),
            "panel" => Some(GlassComponent::Panel),
            "notification" => Some(GlassComponent::Notification),
            "launcher" => Some(GlassComponent::Launcher),
            "widget" => Some(GlassComponent::Widget),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QualityPreset {
    Quality,
    #[default]
    Balanced,
    Performance,
    Battery,
}

impl QualityPreset {
    pub const ALL: [QualityPreset; 4] = [
        QualityPreset::Quality,
        QualityPreset::Balanced,
        QualityPreset::Performance,
        QualityPreset::Battery,
    ];
    pub fn label(self) -> &'static str {
        match self {
            QualityPreset::Quality => "Quality",
            QualityPreset::Balanced => "Balanced",
            QualityPreset::Performance => "Performance",
            QualityPreset::Battery => "Battery",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MotionPreset {
    Calm,
    #[default]
    Normal,
    Snappy,
}

impl MotionPreset {
    pub const ALL: [MotionPreset; 3] = [
        MotionPreset::Calm,
        MotionPreset::Normal,
        MotionPreset::Snappy,
    ];
    pub fn label(self) -> &'static str {
        match self {
            MotionPreset::Calm => "Calm",
            MotionPreset::Normal => "Normal",
            MotionPreset::Snappy => "Snappy",
        }
    }
    /// (stiffness, damping) for the shared spring solver.
    pub fn spring(self) -> (f32, f32) {
        match self {
            MotionPreset::Calm => (140.0, 24.0),
            MotionPreset::Normal => (260.0, 30.0),
            MotionPreset::Snappy => (460.0, 34.0),
        }
    }
}

fn yes() -> bool {
    true
}
fn default_radius() -> f32 {
    DEFAULT_CORNER_RADIUS
}
fn default_blur() -> f32 {
    DEFAULT_BLUR_RADIUS
}
fn default_motion_speed() -> f32 {
    1.0
}
fn default_hot_corner_size() -> u32 {
    8
}

/// Shared appearance settings. All sliders are normalised 0..=1 unless noted.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Appearance {
    pub mode: ThemeMode,
    #[serde(default, deserialize_with = "deserialize_accent")]
    pub accent: Accent,
    /// 0 = densest glass, 1 = clearest.
    pub transparency: f32,
    /// Normalised blur strength, 0..=1.
    pub blur: f32,
    /// Rim light and inner highlight strength, 0..=1 (client side).
    pub shine: f32,
    /// Edge refraction strength, 0..=1 (compositor side).
    pub refraction: f32,
    /// Chromatic dispersion, 0..=1 (compositor side; capped below 0.02 UV).
    pub dispersion: f32,
    pub surface_tint: SurfaceTint,
    /// Blur radius in logical pixels, 0..=64.
    #[serde(default = "default_blur")]
    pub blur_radius: f32,
    /// One corner radius in logical pixels, shared everywhere, 0..=48.
    #[serde(default = "default_radius")]
    pub corner_radius: f32,
    pub material: MaterialPreset,
    /// Optional per-role presets. An absent key inherits `material`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub component_materials: BTreeMap<GlassComponent, MaterialPreset>,
    pub quality: QualityPreset,
    pub motion_preset: MotionPreset,
    /// Speed multiplier for the motion system, 0.25..=4.
    #[serde(default = "default_motion_speed", rename = "animation_speed")]
    pub motion_speed: f32,
    /// Replace springs with short fades.
    #[serde(alias = "reduced_motion")]
    pub reduce_motion: bool,
    /// Opaque readable surfaces; blur, refraction and dispersion stop.
    #[serde(alias = "reduced_transparency")]
    pub reduce_transparency: bool,
    /// Raise tint when text contrast on glass is below 4.5:1.
    #[serde(default = "yes")]
    pub contrast_guard: bool,
    #[serde(default = "yes")]
    pub animations: bool,
    /// Soften refraction, dispersion and blur.
    pub reduced_effects: bool,
    /// Configurable hot corners, off by default.
    pub hot_corners: bool,
    #[serde(default = "default_hot_corner_size")]
    pub hot_corner_size: u32,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum AccentValue {
    Named(Accent),
    Rgb([f32; 3]),
}

fn deserialize_accent<'de, D>(deserializer: D) -> Result<Accent, D::Error>
where
    D: Deserializer<'de>,
{
    let value = AccentValue::deserialize(deserializer)?;
    Ok(match value {
        AccentValue::Named(accent) => accent,
        AccentValue::Rgb(rgb) => {
            if rgb.iter().all(|channel| channel.is_finite()) {
                Accent::ALL
                    .into_iter()
                    .min_by(|a, b| {
                        let distance = |accent: Accent| {
                            let colors = accent.rgb();
                            (0..3).map(|i| (colors[i] - rgb[i]).powi(2)).sum::<f32>()
                        };
                        distance(*a)
                            .partial_cmp(&distance(*b))
                            .unwrap_or(std::cmp::Ordering::Equal)
                    })
                    .unwrap_or_default()
            } else {
                Accent::default()
            }
        }
    })
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            mode: ThemeMode::System,
            accent: Accent::Blue,
            transparency: 0.82,
            blur: 0.5,
            shine: 0.5,
            refraction: 0.8,
            dispersion: 1.0,
            surface_tint: SurfaceTint::Neutral,
            blur_radius: DEFAULT_BLUR_RADIUS,
            corner_radius: DEFAULT_CORNER_RADIUS,
            material: MaterialPreset::Liquid,
            component_materials: BTreeMap::new(),
            quality: QualityPreset::Balanced,
            motion_preset: MotionPreset::Normal,
            motion_speed: 1.0,
            reduce_motion: false,
            reduce_transparency: false,
            contrast_guard: true,
            animations: true,
            reduced_effects: false,
            hot_corners: false,
            hot_corner_size: 8,
        }
    }
}

fn lerp(from: f32, to: f32, t: f32) -> f32 {
    from + (to - from) * t.clamp(0.0, 1.0)
}

impl Appearance {
    /// Clamp every value into its supported range. Never panics.
    pub fn sanitize(&mut self) {
        for value in [
            &mut self.transparency,
            &mut self.blur,
            &mut self.shine,
            &mut self.refraction,
            &mut self.dispersion,
        ] {
            if !value.is_finite() {
                *value = 0.5;
            }
            *value = value.clamp(0.0, 1.0);
        }
        if !self.blur_radius.is_finite() {
            self.blur_radius = DEFAULT_BLUR_RADIUS;
        }
        self.blur_radius = self.blur_radius.clamp(0.0, 64.0);
        if !self.corner_radius.is_finite() {
            self.corner_radius = DEFAULT_CORNER_RADIUS;
        }
        self.corner_radius = self.corner_radius.clamp(0.0, 48.0);
        if !self.motion_speed.is_finite() || self.motion_speed <= 0.0 {
            self.motion_speed = 1.0;
        }
        self.motion_speed = self.motion_speed.clamp(0.25, 4.0);
        self.hot_corner_size = self.hot_corner_size.clamp(1, 64);
    }

    /// Target blur radius in logical pixels after preset and reduce switches.
    pub fn effective_blur_radius(&self) -> f32 {
        self.effective_blur_radius_for(self.material)
    }

    /// Target blur radius for one component, including its material preset.
    pub fn effective_blur_radius_for(&self, material: MaterialPreset) -> f32 {
        if self.reduce_transparency {
            return 0.0;
        }
        let (_, blur_factor, _) = material.factors();
        let radius = self.blur_radius.clamp(0.0, 64.0) * lerp(0.35, 1.2, self.blur) * blur_factor;
        let mut radius = radius.clamp(0.0, 64.0);
        if self.reduced_effects {
            radius *= 0.5;
        }
        radius
    }

    /// Tint alpha: 0.05 (clearest) to 0.62 (densest); 0.96 when opaque.
    pub fn tint_alpha(&self) -> f32 {
        self.tint_alpha_for(self.material)
    }

    /// Tint alpha for one component, including its material preset.
    pub fn tint_alpha_for(&self, material: MaterialPreset) -> f32 {
        if self.reduce_transparency {
            return 0.96;
        }
        let (tint_factor, _, _) = material.factors();
        let base = lerp(0.62, 0.05, self.transparency);
        (base * tint_factor).clamp(0.05, 0.85)
    }

    /// Raise tint when measured text contrast is below 4.5:1.
    pub fn effective_tint_alpha(&self, text_contrast: Option<f32>) -> f32 {
        let base = self.tint_alpha();
        if self.contrast_guard
            && let Some(contrast) = text_contrast
            && contrast < 4.5
        {
            let deficit = ((4.5 - contrast) / 4.5).clamp(0.0, 1.0);
            (base + deficit * (0.97 - base)).min(0.97)
        } else {
            base
        }
    }

    /// Glass tint RGB: quiet graphite in dark mode, pearl white in light mode.
    /// Surface tint adds a small cool, warm or graphite bias.
    pub fn tint_rgb(&self, dark: bool) -> [f32; 3] {
        let base: [f32; 3] = if dark {
            [0.050, 0.058, 0.076]
        } else {
            [0.955, 0.960, 0.970]
        };
        let bias: [f32; 3] = match self.surface_tint {
            SurfaceTint::Neutral => [0.0, 0.0, 0.0],
            SurfaceTint::Cool => [-0.020, 0.004, 0.022],
            SurfaceTint::Warm => [0.022, 0.004, -0.022],
            SurfaceTint::Graphite => [-0.020, -0.018, -0.012],
        };
        [
            (base[0] + bias[0]).clamp(0.0, 1.0),
            (base[1] + bias[1]).clamp(0.0, 1.0),
            (base[2] + bias[2]).clamp(0.0, 1.0),
        ]
    }

    /// Normalised refraction sent to the compositor; 0 when opaque/reduced.
    pub fn effective_refraction(&self) -> f32 {
        self.effective_refraction_for(self.material)
    }

    /// Refraction for one component, including its material preset.
    pub fn effective_refraction_for(&self, material: MaterialPreset) -> f32 {
        if self.reduce_transparency {
            return 0.0;
        }
        let (_, _, refraction_factor) = material.factors();
        let value = (self.refraction * refraction_factor).clamp(0.0, 1.0);
        if self.reduced_effects {
            value * 0.5
        } else {
            value
        }
    }

    /// Normalised dispersion; 0 when opaque. Reduced effects halves it.
    pub fn effective_dispersion(&self) -> f32 {
        if self.reduce_transparency {
            return 0.0;
        }
        if self.reduced_effects {
            self.dispersion * 0.5
        } else {
            self.dispersion
        }
    }

    /// Normalised blur strength sent to the compositor.
    pub fn effective_blur_strength(&self) -> f32 {
        if self.reduce_transparency {
            0.0
        } else {
            (self.blur * self.material.factors().1 * 0.75).clamp(0.0, 1.0)
        }
    }

    pub fn effective_corner_radius(&self) -> f32 {
        self.corner_radius.clamp(0.0, 48.0)
    }

    /// Client rim/specular strength, 0..=1.
    pub fn effective_shine(&self) -> f32 {
        (self.shine * 0.65 + 0.15).clamp(0.0, 1.0)
    }

    /// Backdrop-dependent shadow strength, 0.12..=0.5.
    pub fn shadow_strength(&self) -> f32 {
        if self.reduce_transparency {
            0.20
        } else {
            lerp(0.38, 0.16, self.transparency)
        }
    }

    /// (preset, speed, reduced) for the shared motion system.
    pub fn motion(&self) -> (MotionPreset, f32, bool) {
        (
            self.motion_preset,
            self.motion_speed.clamp(0.25, 4.0),
            self.reduce_motion || self.reduced_effects || !self.animations,
        )
    }

    /// Duration of a reduced-motion fade in seconds.
    pub fn reduced_fade_seconds(&self) -> f32 {
        0.12
    }
}

#[derive(Debug, Error)]
pub enum AppearanceError {
    #[error("I/O error at {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("invalid TOML in {path}: {source}")]
    Parse {
        path: PathBuf,
        #[source]
        source: toml::de::Error,
    },
    #[error("could not serialize appearance settings: {0}")]
    Serialize(String),
    #[error("no config directory (set XDG_CONFIG_HOME or HOME)")]
    NoConfigDir,
}

/// `$XDG_CONFIG_HOME/essential-de/appearance.toml` or `~/.config/...`.
pub fn config_path() -> Result<PathBuf, AppearanceError> {
    let xdg = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from);
    let home = std::env::var_os("HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from);
    config_path_in(xdg.as_deref(), home.as_deref())
}

pub fn config_path_in(
    xdg_config_home: Option<&Path>,
    home: Option<&Path>,
) -> Result<PathBuf, AppearanceError> {
    if let Some(xdg) = xdg_config_home.filter(|path| !path.as_os_str().is_empty()) {
        return Ok(xdg.join(CONFIG_DIR).join(CONFIG_FILE));
    }
    if let Some(home) = home.filter(|path| !path.as_os_str().is_empty()) {
        return Ok(home.join(".config").join(CONFIG_DIR).join(CONFIG_FILE));
    }
    Err(AppearanceError::NoConfigDir)
}

/// Load settings. A missing file returns defaults; a broken file is an error.
pub fn load(path: &Path) -> Result<Appearance, AppearanceError> {
    let text = std::fs::read_to_string(path).map_err(|source| AppearanceError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    let mut appearance: Appearance =
        toml::from_str(&text).map_err(|source| AppearanceError::Parse {
            path: path.to_path_buf(),
            source,
        })?;
    appearance.sanitize();
    Ok(appearance)
}

/// Load settings, using defaults only when the file does not exist.
pub fn load_or_default(path: &Path) -> Result<Appearance, AppearanceError> {
    match load(path) {
        Ok(appearance) => Ok(appearance),
        Err(AppearanceError::Io { source, .. })
            if source.kind() == std::io::ErrorKind::NotFound =>
        {
            Ok(Appearance::default())
        }
        Err(error) => Err(error),
    }
}

pub fn load_user() -> Result<Appearance, AppearanceError> {
    load_or_default(&config_path()?)
}

/// Save atomically: write a temp file in the same directory, then rename.
pub fn save(path: &Path, appearance: &Appearance) -> Result<(), AppearanceError> {
    let parent = path.parent().ok_or_else(|| AppearanceError::Io {
        path: path.to_path_buf(),
        source: std::io::Error::new(std::io::ErrorKind::InvalidInput, "path has no parent"),
    })?;
    std::fs::create_dir_all(parent).map_err(|source| AppearanceError::Io {
        path: parent.to_path_buf(),
        source,
    })?;
    let mut clean = appearance.clone();
    clean.sanitize();
    let text = toml::to_string_pretty(&clean)
        .map_err(|error| AppearanceError::Serialize(error.to_string()))?;
    let tmp = path.with_extension(format!("toml.{}.tmp", std::process::id()));
    std::fs::write(&tmp, text).map_err(|source| AppearanceError::Io {
        path: tmp.clone(),
        source,
    })?;
    std::fs::rename(&tmp, path).map_err(|source| {
        let _ = std::fs::remove_file(&tmp);
        AppearanceError::Io {
            path: path.to_path_buf(),
            source,
        }
    })
}

/// Inotify watcher for the appearance file. Sends a new [`Appearance`] on each
/// valid change. Invalid partial files are ignored so a bad edit does not
/// flash defaults on screen. No polling.
pub struct AppearanceWatcher {
    receiver: Receiver<Appearance>,
    stop_write: i32,
    thread: Option<JoinHandle<()>>,
}

impl AppearanceWatcher {
    pub fn watch(path: &Path) -> Result<Self, AppearanceError> {
        let parent = path.parent().ok_or_else(|| AppearanceError::Io {
            path: path.to_path_buf(),
            source: std::io::Error::new(std::io::ErrorKind::InvalidInput, "path has no parent"),
        })?;
        std::fs::create_dir_all(parent).map_err(|source| AppearanceError::Io {
            path: parent.to_path_buf(),
            source,
        })?;
        let name = path
            .file_name()
            .map(|value| value.to_os_string())
            .ok_or_else(|| AppearanceError::Io {
                path: path.to_path_buf(),
                source: std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    "path has no file name",
                ),
            })?;

        // SAFETY: libc calls with valid arguments; fds are checked below.
        let inotify = unsafe { libc::inotify_init1(libc::IN_CLOEXEC | libc::IN_NONBLOCK) };
        if inotify < 0 {
            return Err(AppearanceError::Io {
                path: parent.to_path_buf(),
                source: std::io::Error::last_os_error(),
            });
        }
        let parent_c = path_to_cstr(parent).map_err(|source| AppearanceError::Io {
            path: parent.to_path_buf(),
            source,
        })?;
        // SAFETY: parent_c is a valid NUL-terminated path.
        let wd = unsafe {
            libc::inotify_add_watch(
                inotify,
                parent_c.as_ptr(),
                (libc::IN_CLOSE_WRITE
                    | libc::IN_MOVED_TO
                    | libc::IN_CREATE
                    | libc::IN_DELETE
                    | libc::IN_ATTRIB) as u32,
            )
        };
        if wd < 0 {
            let error = std::io::Error::last_os_error();
            // SAFETY: inotify is an open fd we own.
            unsafe { libc::close(inotify) };
            return Err(AppearanceError::Io {
                path: parent.to_path_buf(),
                source: error,
            });
        }

        let mut pipe = [-1i32; 2];
        // SAFETY: pipe points to two valid ints.
        if unsafe { libc::pipe2(pipe.as_mut_ptr(), libc::O_CLOEXEC) } != 0 {
            let error = std::io::Error::last_os_error();
            // SAFETY: inotify is an open fd we own.
            unsafe { libc::close(inotify) };
            return Err(AppearanceError::Io {
                path: path.to_path_buf(),
                source: error,
            });
        }
        let (stop_read, stop_write) = (pipe[0], pipe[1]);
        let (sender, receiver) = mpsc::channel();
        let watch_path = path.to_path_buf();
        let watch_name = name.as_encoded_bytes().to_vec();
        let thread = std::thread::Builder::new()
            .name("essential-appearance-watch".into())
            .spawn(move || {
                watcher_loop(inotify, stop_read, watch_path, watch_name, sender);
            })
            .map_err(|source| {
                // SAFETY: all three fds are open and owned here.
                unsafe {
                    libc::close(inotify);
                    libc::close(stop_read);
                    libc::close(stop_write);
                }
                AppearanceError::Io {
                    path: path.to_path_buf(),
                    source,
                }
            })?;
        Ok(Self {
            receiver,
            stop_write,
            thread: Some(thread),
        })
    }

    /// Wait for the next valid appearance change.
    pub fn recv_timeout(&self, timeout: Duration) -> Result<Appearance, RecvTimeoutError> {
        self.receiver.recv_timeout(timeout)
    }

    /// Return the newest pending change without waiting.
    pub fn try_recv_latest(&self) -> Option<Appearance> {
        let mut latest = None;
        while let Ok(value) = self.receiver.try_recv() {
            latest = Some(value);
        }
        latest
    }
}

impl Drop for AppearanceWatcher {
    fn drop(&mut self) {
        // Wake the blocking poll in the watcher thread.
        let byte: u8 = 1;
        // SAFETY: stop_write is a valid fd until this block ends.
        unsafe {
            let _ = libc::write(self.stop_write, (&byte as *const u8).cast(), 1);
            libc::close(self.stop_write);
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn path_to_cstr(path: &Path) -> Result<std::ffi::CString, std::io::Error> {
    use std::os::unix::ffi::OsStrExt;
    std::ffi::CString::new(path.as_os_str().as_bytes())
        .map_err(|_| std::io::Error::new(std::io::ErrorKind::InvalidInput, "path contains NUL"))
}

fn watcher_loop(
    inotify: i32,
    stop_read: i32,
    path: PathBuf,
    file_name: Vec<u8>,
    sender: Sender<Appearance>,
) {
    let mut last = load_or_default(&path).ok();
    let mut buffer = [0u8; 4096];
    loop {
        // Wait for inotify data or the stop pipe, with no timeout.
        let mut fds = [
            libc::pollfd {
                fd: inotify,
                events: libc::POLLIN,
                revents: 0,
            },
            libc::pollfd {
                fd: stop_read,
                events: libc::POLLIN,
                revents: 0,
            },
        ];
        // SAFETY: fds points to two initialized pollfd values.
        let ready = unsafe { libc::poll(fds.as_mut_ptr(), 2, -1) };
        if ready < 0 {
            if std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted {
                continue;
            }
            break;
        }
        if fds[1].revents & libc::POLLIN != 0 {
            break;
        }
        if fds[0].revents & libc::POLLIN == 0 {
            continue;
        }
        // Drain all queued events. IN_NONBLOCK prevents a stuck read.
        let mut relevant = false;
        loop {
            // SAFETY: buffer is valid writable memory for buffer.len() bytes.
            let read = unsafe { libc::read(inotify, buffer.as_mut_ptr().cast(), buffer.len()) };
            if read <= 0 {
                break;
            }
            let mut offset = 0usize;
            let event_size = std::mem::size_of::<libc::inotify_event>();
            while offset + event_size <= read as usize {
                // SAFETY: offset is inside the read buffer and inotify_event is POD.
                let event = unsafe {
                    std::ptr::read_unaligned(
                        buffer[offset..].as_ptr().cast::<libc::inotify_event>(),
                    )
                };
                let name_start = offset + event_size;
                let name_len = event.len as usize;
                let name_end = (name_start + name_len).min(read as usize);
                let raw_name = &buffer[name_start..name_end];
                let trimmed = raw_name
                    .iter()
                    .position(|byte| *byte == 0)
                    .map_or(raw_name, |end| &raw_name[..end]);
                if trimmed == file_name.as_slice() {
                    relevant = true;
                }
                offset = name_end;
            }
        }
        if !relevant {
            continue;
        }
        match load_or_default(&path) {
            Ok(value) => {
                if last.as_ref() != Some(&value) {
                    last = Some(value.clone());
                    if sender.send(value).is_err() {
                        break;
                    }
                }
            }
            Err(_) => {
                // Keep the last valid settings during a partial write.
            }
        }
    }
    // SAFETY: both fds are owned by this thread.
    unsafe {
        libc::close(inotify);
        libc::close(stop_read);
    }
}
