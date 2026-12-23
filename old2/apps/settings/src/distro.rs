//! Distribution identity from `/etc/os-release` and distro logo lookup.
//! No distro logos are bundled (trademarks). A readable file in the data
//! directory wins; otherwise a generated tile is used.

use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Distro {
    pub id: String,
    pub id_like: Vec<String>,
    pub name: String,
    pub pretty: String,
    pub version: String,
    pub build_id: String,
    pub logo: Option<String>,
    pub home_url: Option<String>,
}

fn parse_fields(text: &str) -> Vec<(String, String)> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .filter_map(|line| {
            let (key, value) = line.split_once('=')?;
            let value = value.trim();
            let unquoted = if value.len() >= 2
                && ((value.starts_with('"') && value.ends_with('"'))
                    || (value.starts_with('\'') && value.ends_with('\'')))
            {
                &value[1..value.len() - 1]
            } else {
                value
            };
            Some((key.trim().to_owned(), unquoted.to_owned()))
        })
        .collect()
}

pub fn parse(text: &str) -> Distro {
    let fields = parse_fields(text);
    let get = |key: &str| {
        fields
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.clone())
            .unwrap_or_default()
    };
    let version = {
        let value = get("VERSION_ID");
        if value.is_empty() {
            get("VERSION")
        } else {
            value
        }
    };
    Distro {
        id: get("ID").to_lowercase(),
        id_like: get("ID_LIKE")
            .split_whitespace()
            .map(str::to_lowercase)
            .collect(),
        name: get("NAME"),
        pretty: get("PRETTY_NAME"),
        version,
        build_id: get("BUILD_ID"),
        logo: Some(get("LOGO")).filter(|value| !value.is_empty()),
        home_url: Some(get("HOME_URL")).filter(|value| !value.is_empty()),
    }
}

/// True only when `/etc/os-release` has the exact line `NAME="MuliOS"`.
pub fn is_mulios(os_release: &str) -> bool {
    os_release
        .lines()
        .any(|line| line.trim() == "NAME=\"MuliOS\"")
}

pub fn load() -> Distro {
    std::fs::read_to_string("/etc/os-release")
        .map(|text| parse(&text))
        .unwrap_or_default()
}

/// Candidate data dirs: user data dir first, then XDG_DATA_DIRS, then /usr/share.
pub fn data_dirs(
    home: Option<&Path>,
    xdg_data_home: Option<&Path>,
    xdg_data_dirs: Option<&str>,
) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    match xdg_data_home {
        Some(path) if !path.as_os_str().is_empty() => dirs.push(path.to_path_buf()),
        _ => {
            if let Some(home) = home {
                dirs.push(home.join(".local/share"));
            }
        }
    }
    let dirs_env = xdg_data_dirs.unwrap_or("/usr/local/share:/usr/share");
    for entry in dirs_env.split(':').filter(|entry| !entry.is_empty()) {
        let path = PathBuf::from(entry);
        if !dirs.contains(&path) {
            dirs.push(path);
        }
    }
    dirs
}

fn safe_id(id: &str) -> String {
    let cleaned: String = id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        .collect::<String>()
        .to_lowercase();
    if cleaned.is_empty() || cleaned == "." || cleaned == ".." {
        "linux".to_owned()
    } else {
        cleaned
    }
}

/// Look for `<data dir>/essential-de/distros/<id>.svg|png`. A non-empty
/// `LOGO=` path is accepted when it points to a readable regular file.
pub fn logo_path(distro: &Distro, data_dirs: &[PathBuf]) -> Option<PathBuf> {
    if let Some(logo) = &distro.logo {
        let candidate = PathBuf::from(logo);
        if candidate.is_absolute() && candidate.is_file() && std::fs::File::open(&candidate).is_ok()
        {
            return Some(candidate);
        }
    }
    let id = safe_id(&distro.id);
    for dir in data_dirs {
        for ext in ["svg", "png"] {
            let candidate = dir
                .join("essential-de")
                .join("distros")
                .join(format!("{id}.{ext}"));
            if candidate.is_file() && std::fs::File::open(&candidate).is_ok() {
                return Some(candidate);
            }
        }
    }
    None
}

/// Deterministic fallback tile: initials plus a stable muted color.
pub fn tile(distro: &Distro) -> (String, [f32; 3]) {
    let source = if distro.name.is_empty() {
        "Linux"
    } else {
        &distro.name
    };
    let initials: String = if distro.name.is_empty() {
        "LX".to_owned()
    } else {
        let initials: String = source
            .split_whitespace()
            .filter_map(|word| word.chars().next())
            .take(2)
            .collect::<String>()
            .to_uppercase();
        if initials.is_empty() {
            "LX".to_owned()
        } else {
            initials
        }
    };
    let hash = source.bytes().fold(2166136261u32, |acc, byte| {
        (acc ^ u32::from(byte)).wrapping_mul(16777619)
    });
    let hue = (hash % 360) as f32;
    let (r, g, b) = hsl_to_rgb(hue, 0.45, 0.42);
    (initials, [r, g, b])
}

fn hsl_to_rgb(h: f32, s: f32, l: f32) -> (f32, f32, f32) {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let hp = h / 60.0;
    let x = c * (1.0 - (hp % 2.0 - 1.0).abs());
    let (r, g, b) = match hp as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = l - c / 2.0;
    (r + m, g + m, b + m)
}
