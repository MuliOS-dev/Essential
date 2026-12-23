//! Essential Settings: a iced 0.14 app over the shared appearance model.
//!
//! Logic (search, navigation, appearance writes, MuliOS integration, distro
//! identity, compositor status) is in plain modules with unit tests. `app`
//! draws the window and routes messages. No polling: the appearance file is
//! watched through `essential_appearance::AppearanceWatcher` events and system
//! pages load once, asynchronously, or on explicit refresh.

pub mod app;
pub mod compositor;
pub mod distro;
pub mod info;
pub mod model;
pub mod mulios;
pub mod pages;
pub mod plasma;

pub use model::{Hit, KeyAction, KeyOutcome, ResetFlow, SettingsChange, SettingsState, search};
pub use pages::{Group, Page, SETTINGS, SettingDescriptor, visible_pages};
