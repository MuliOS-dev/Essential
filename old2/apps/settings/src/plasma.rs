//! KDE Plasma integration. Plasma owns its config files; Settings only opens
//! native modules when `kcmshell6` exists. Nothing is written here.

use crate::info::{run_capture, which};

pub const MODULES: &[(&str, &str)] = &[
    ("kcm_lookandfeel", "Global theme"),
    ("kcm_colors", "Colours"),
    ("kcm_style", "Application style"),
    ("kcm_fonts", "Fonts"),
    ("kcm_icons", "Icons"),
    ("kcm_cursortheme", "Cursor"),
    ("kcm_wallpaper", "Wallpaper"),
    ("kcm_kwindecoration", "Window decorations"),
    ("kcm_animations", "Animations"),
    ("kcm_kwin_effects", "Desktop effects"),
    ("kcm_kwin_virtualdesktops", "Virtual desktops"),
    ("kcm_keys", "Shortcuts"),
    ("kcm_kscreen", "Display"),
];

pub fn available() -> bool {
    which("kcmshell6").is_some()
}

/// Only modules reported by `kcmshell6 --list` are offered, and only from the
/// fixed list above.
pub fn parse_list(text: &str) -> Vec<(String, String)> {
    let words: std::collections::HashSet<&str> = text
        .split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .collect();
    MODULES
        .iter()
        .filter(|(id, _)| words.contains(id))
        .map(|(id, title)| ((*id).to_owned(), (*title).to_owned()))
        .collect()
}

pub fn installed_modules() -> Result<Vec<(String, String)>, String> {
    if !available() {
        return Err("kcmshell6 is not installed".into());
    }
    run_capture("kcmshell6", &["--list"]).map(|text| parse_list(&text))
}

pub fn open(id: &str) -> Result<(), String> {
    if !MODULES.iter().any(|(known, _)| *known == id) {
        return Err(format!("{id} is not a known Plasma module"));
    }
    let mut child = std::process::Command::new("kcmshell6")
        .arg(id)
        .spawn()
        .map_err(|error| format!("kcmshell6: {error}"))?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}
