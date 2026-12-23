//! Read-only system information loaders for the hardware and system pages.
//! Everything reads real files or runs read-only commands; nothing is
//! invented. Loading happens on worker threads, never by polling.

use crate::compositor::CompositorStatus;
use crate::distro::Distro;
use crate::pages::Page;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub label: String,
    pub value: String,
}

impl Row {
    pub fn new(label: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            value: value.into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Section {
    pub title: String,
    pub rows: Vec<Row>,
}

impl Section {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            rows: Vec::new(),
        }
    }

    pub fn row(mut self, label: impl Into<String>, value: impl Into<String>) -> Self {
        self.rows.push(Row::new(label, value));
        self
    }

    pub fn empty_note(title: &str, note: &str) -> Self {
        Self::new(title).row("Note", note)
    }
}

pub fn read_text(path: &Path) -> Option<String> {
    std::fs::read_to_string(path).ok()
}

pub fn read_trim(path: &Path) -> Option<String> {
    read_text(path)
        .map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty())
}

/// Find an executable on `PATH`, without running a shell.
pub fn which_in(path_var: &str, name: &str) -> Option<PathBuf> {
    path_var
        .split(':')
        .filter(|dir| !dir.is_empty())
        .map(|dir| Path::new(dir).join(name))
        .find(|candidate| {
            candidate.is_file()
                && std::fs::metadata(candidate)
                    .map(|meta| meta.permissions().mode() & 0o111 != 0)
                    .unwrap_or(false)
        })
}

#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;

pub fn which(name: &str) -> Option<PathBuf> {
    which_in(&std::env::var("PATH").unwrap_or_default(), name)
}

pub fn run_capture(program: &str, args: &[&str]) -> Result<String, String> {
    let output = std::process::Command::new(program)
        .args(args)
        .output()
        .map_err(|error| format!("{program}: {error}"))?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        Err(format!("{program} {}: {}", args.join(" "), stderr.trim()))
    }
}

fn format_bytes(bytes: u64) -> String {
    const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
    const MIB: f64 = 1024.0 * 1024.0;
    let value = bytes as f64;
    if value >= GIB {
        format!("{:.1} GiB", value / GIB)
    } else if value >= MIB {
        format!("{:.0} MiB", value / MIB)
    } else {
        format!("{bytes} B")
    }
}

/// (MemTotal bytes, MemAvailable bytes, SwapTotal bytes) from /proc/meminfo.
pub fn parse_meminfo(text: &str) -> (u64, u64, u64) {
    let mut total = 0;
    let mut available = 0;
    let mut swap = 0;
    for line in text.lines() {
        let Some((key, rest)) = line.split_once(':') else {
            continue;
        };
        let kib = rest
            .split_whitespace()
            .next()
            .and_then(|value| value.parse::<u64>().ok())
            .unwrap_or(0);
        match key.trim() {
            "MemTotal" => total = kib * 1024,
            "MemAvailable" => available = kib * 1024,
            "SwapTotal" => swap = kib * 1024,
            _ => {}
        }
    }
    (total, available, swap)
}

/// (model name, logical CPU count) from /proc/cpuinfo.
pub fn parse_cpuinfo(text: &str) -> (String, usize) {
    let model = text
        .lines()
        .find_map(|line| {
            let (key, value) = line.split_once(':')?;
            (key.trim() == "model name").then(|| value.trim().to_owned())
        })
        .unwrap_or_else(|| "Unknown".into());
    let count = text
        .lines()
        .filter(|line| line.trim_start().starts_with("processor"))
        .count()
        .max(1);
    (model, count)
}

/// Parse `systemctl list-units --type=service --no-pager --plain --no-legend`.
pub fn parse_systemctl_units(text: &str) -> Vec<Row> {
    text.lines()
        .filter_map(|line| {
            let line = line.trim();
            if line.is_empty() {
                return None;
            }
            let mut parts = line.split_whitespace();
            let unit = parts.next()?;
            let _load = parts.next()?;
            let active = parts.next()?;
            let sub = parts.next()?;
            Some(Row::new(unit, format!("{active} ({sub})")))
        })
        .take(40)
        .collect()
}

/// Installed versus running for the Essential components.
pub fn component_rows(installed: &[(&str, bool)], running: &[String]) -> Vec<Row> {
    installed
        .iter()
        .map(|(name, is_installed)| {
            let is_running = running.iter().any(|process| process == name);
            Row::new(
                *name,
                format!(
                    "installed {} · running {}",
                    if *is_installed { "Yes" } else { "No" },
                    if is_running { "Yes" } else { "No" }
                ),
            )
        })
        .collect()
}

pub fn running_processes() -> Vec<String> {
    let mut names = Vec::new();
    if let Ok(entries) = std::fs::read_dir("/proc") {
        for entry in entries.flatten() {
            let file_name = entry.file_name();
            let name = file_name.to_string_lossy();
            if !name.bytes().all(|byte| byte.is_ascii_digit()) {
                continue;
            }
            if let Some(comm) = read_trim(&entry.path().join("comm")) {
                names.push(comm);
            }
        }
    }
    names
}

fn drm_sections() -> Vec<Section> {
    let mut sections = Vec::new();
    if let Some(version) = read_trim(Path::new("/sys/class/drm/version")) {
        sections.push(Section::new("DRM").row("Version", version));
    }
    let mut found = false;
    if let Ok(entries) = std::fs::read_dir("/sys/class/drm") {
        let mut names: Vec<String> = entries
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| name.starts_with("card") && name.contains('-'))
            .collect();
        names.sort();
        for name in names {
            let dir = Path::new("/sys/class/drm").join(&name);
            let status = read_trim(&dir.join("status")).unwrap_or_else(|| "unknown".into());
            let enabled = read_trim(&dir.join("enabled")).unwrap_or_else(|| "unknown".into());
            let modes = read_text(&dir.join("modes"))
                .map(|text| text.split_whitespace().next().unwrap_or("none").to_owned())
                .unwrap_or_else(|| "none".into());
            sections.push(
                Section::new(name)
                    .row("Status", status)
                    .row("Enabled", enabled)
                    .row("Preferred mode", modes),
            );
            found = true;
        }
    }
    if !found {
        sections.push(Section::empty_note(
            "Displays",
            "No DRM outputs found in /sys/class/drm.",
        ));
    }
    sections
}

fn storage_sections() -> Vec<Section> {
    let mut sections = Vec::new();
    let mut block_rows = Vec::new();
    if let Ok(entries) = std::fs::read_dir("/sys/block") {
        let mut names: Vec<String> = entries
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        for name in names {
            let dir = Path::new("/sys/block").join(&name);
            let sectors = read_trim(&dir.join("size"))
                .and_then(|value| value.parse::<u64>().ok())
                .unwrap_or(0);
            let removable = read_trim(&dir.join("removable")).unwrap_or_else(|| "0".into());
            block_rows.push(Row::new(
                name,
                format!(
                    "{} · removable {}",
                    format_bytes(sectors * 512),
                    if removable == "1" { "Yes" } else { "No" }
                ),
            ));
        }
    }
    if !block_rows.is_empty() {
        sections.push(Section {
            title: "Block devices".into(),
            rows: block_rows,
        });
    }
    let mut mounts = Vec::new();
    if let Some(text) = read_text(Path::new("/proc/mounts")) {
        for line in text.lines() {
            let mut parts = line.split_whitespace();
            let device = parts.next().unwrap_or("");
            let mount = parts.next().unwrap_or("");
            let fs = parts.next().unwrap_or("");
            if mount.starts_with("/sys") || mount.starts_with("/proc") || mount.starts_with("/dev")
            {
                continue;
            }
            if mounts.len() < 16 {
                mounts.push(Row::new(mount, format!("{device} ({fs})")));
            }
        }
    }
    sections.push(Section {
        title: "Mounted filesystems".into(),
        rows: mounts,
    });
    sections
}

fn graphics_sections() -> Vec<Section> {
    let mut sections = Vec::new();
    let mut rows = Vec::new();
    if let Ok(entries) = std::fs::read_dir("/sys/bus/pci/devices") {
        let mut names: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
        names.sort();
        for dir in names {
            let class = read_trim(&dir.join("class")).unwrap_or_default();
            if !class.starts_with("0x03") {
                continue;
            }
            let vendor = read_trim(&dir.join("vendor")).unwrap_or_else(|| "unknown".into());
            let device = read_trim(&dir.join("device")).unwrap_or_else(|| "unknown".into());
            let driver = std::fs::read_link(dir.join("driver"))
                .ok()
                .and_then(|path| {
                    path.file_name()
                        .map(|name| name.to_string_lossy().into_owned())
                })
                .unwrap_or_else(|| "none".into());
            rows.push(Row::new(
                dir.file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
                format!("vendor {vendor} device {device} class {class} driver {driver}"),
            ));
        }
    }
    if rows.is_empty() {
        rows.push(Row::new(
            "Graphics",
            "No PCI display devices found in /sys/bus/pci.",
        ));
    }
    sections.push(Section {
        title: "Graphics devices".into(),
        rows,
    });
    let mut icds = Vec::new();
    if let Ok(entries) = std::fs::read_dir("/usr/share/vulkan/icd.d") {
        let mut names: Vec<String> = entries
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        for name in names {
            icds.push(Row::new(name, "Vulkan ICD"));
        }
    }
    if !icds.is_empty() {
        sections.push(Section {
            title: "Vulkan ICDs".into(),
            rows: icds,
        });
    }
    sections
}

fn pci_sections() -> Vec<Section> {
    let mut rows = Vec::new();
    if let Ok(entries) = std::fs::read_dir("/sys/bus/pci/devices") {
        let mut dirs: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
        dirs.sort();
        for dir in dirs.into_iter().take(60) {
            let class = read_trim(&dir.join("class")).unwrap_or_else(|| "?".into());
            let vendor = read_trim(&dir.join("vendor")).unwrap_or_else(|| "?".into());
            let device = read_trim(&dir.join("device")).unwrap_or_else(|| "?".into());
            rows.push(Row::new(
                dir.file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
                format!("class {class} vendor {vendor} device {device}"),
            ));
        }
    }
    if rows.is_empty() {
        rows.push(Row::new("PCI", "No PCI devices found in /sys/bus/pci."));
    }
    vec![Section {
        title: "PCI devices".into(),
        rows,
    }]
}

fn sensors_sections() -> Vec<Section> {
    let mut sections = Vec::new();
    if let Ok(entries) = std::fs::read_dir("/sys/class/hwmon") {
        let mut dirs: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
        dirs.sort();
        for dir in dirs {
            let name = read_trim(&dir.join("name")).unwrap_or_else(|| "hwmon".into());
            let mut rows = Vec::new();
            if let Ok(files) = std::fs::read_dir(&dir) {
                let mut names: Vec<String> = files
                    .flatten()
                    .map(|entry| entry.file_name().to_string_lossy().into_owned())
                    .collect();
                names.sort();
                for file in names {
                    if let Some(stem) = file.strip_suffix("_input")
                        && let Some(value) =
                            read_trim(&dir.join(&file)).and_then(|v| v.parse::<i64>().ok())
                    {
                        if stem.starts_with("temp") {
                            rows.push(Row::new(stem, format!("{:.1} °C", value as f64 / 1000.0)));
                        } else if stem.starts_with("fan") {
                            rows.push(Row::new(stem, format!("{value} RPM")));
                        } else if stem.starts_with("in") {
                            rows.push(Row::new(stem, format!("{:.2} V", value as f64 / 1000.0)));
                        }
                    }
                }
            }
            if !rows.is_empty() {
                sections.push(Section { title: name, rows });
            }
        }
    }
    let mut thermal = Vec::new();
    if let Ok(entries) = std::fs::read_dir("/sys/class/thermal") {
        let mut dirs: Vec<PathBuf> = entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|dir| {
                dir.file_name()
                    .map(|n| n.to_string_lossy().starts_with("thermal_zone"))
                    .unwrap_or(false)
            })
            .collect();
        dirs.sort();
        for dir in dirs {
            let name = read_trim(&dir.join("type")).unwrap_or_else(|| "thermal".into());
            let temp = read_trim(&dir.join("temp")).and_then(|v| v.parse::<f64>().ok());
            thermal.push(Row::new(
                dir.file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
                match temp {
                    Some(value) => format!("{name} · {:.1} °C", value / 1000.0),
                    None => format!("{name} · temperature unavailable"),
                },
            ));
        }
    }
    if !thermal.is_empty() {
        sections.push(Section {
            title: "Thermal zones".into(),
            rows: thermal,
        });
    }
    if sections.is_empty() {
        sections.push(Section::empty_note(
            "Sensors",
            "No hwmon or thermal sensors found.",
        ));
    }
    sections
}

fn firmware_sections() -> Vec<Section> {
    let uefi = Path::new("/sys/firmware/efi").exists();
    let mut system =
        Section::new("Firmware").row("Boot mode", if uefi { "UEFI" } else { "Legacy BIOS" });
    for (label, file) in [
        ("System vendor", "/sys/class/dmi/id/sys_vendor"),
        ("Product name", "/sys/class/dmi/id/product_name"),
        ("Board vendor", "/sys/class/dmi/id/board_vendor"),
        ("Board name", "/sys/class/dmi/id/board_name"),
    ] {
        if let Some(value) = read_trim(Path::new(file)) {
            system = system.row(label, value);
        }
    }
    let mut bios = Section::new("BIOS");
    for (label, file) in [
        ("Vendor", "/sys/class/dmi/id/bios_vendor"),
        ("Version", "/sys/class/dmi/id/bios_version"),
        ("Date", "/sys/class/dmi/id/bios_date"),
    ] {
        if let Some(value) = read_trim(Path::new(file)) {
            bios = bios.row(label, value);
        }
    }
    vec![system, bios]
}

fn overview_sections(distro: &Distro) -> Vec<Section> {
    let mut section = Section::new("System");
    if !distro.pretty.is_empty() {
        section = section.row("Distribution", distro.pretty.clone());
    } else if !distro.name.is_empty() {
        section = section.row("Distribution", distro.name.clone());
    }
    if !distro.id.is_empty() {
        section = section.row("ID", distro.id.clone());
    }
    if !distro.version.is_empty() {
        section = section.row("Version", distro.version.clone());
    }
    if !distro.build_id.is_empty() {
        section = section.row("Build", distro.build_id.clone());
    }
    if let Some(home) = &distro.home_url {
        section = section.row("Home", home.clone());
    }
    if let Some(kernel) = read_trim(Path::new("/proc/sys/kernel/osrelease")) {
        section = section.row("Kernel", kernel);
    }
    if let Some(hostname) = read_trim(Path::new("/proc/sys/kernel/hostname")) {
        section = section.row("Hostname", hostname);
    }
    if let Some(uptime) = read_trim(Path::new("/proc/uptime")) {
        let seconds = uptime
            .split_whitespace()
            .next()
            .and_then(|value| value.parse::<f64>().ok())
            .unwrap_or(0.0);
        let minutes = (seconds / 60.0) as u64;
        section = section.row("Uptime", format!("{} h {} min", minutes / 60, minutes % 60));
    }
    vec![section]
}

fn processor_sections() -> Vec<Section> {
    let text = read_text(Path::new("/proc/cpuinfo")).unwrap_or_default();
    let (model, count) = parse_cpuinfo(&text);
    let mut section = Section::new("Processor")
        .row("Model", model)
        .row("Logical CPUs", count.to_string());
    let load = read_trim(Path::new("/proc/loadavg")).unwrap_or_default();
    if !load.is_empty() {
        let short: Vec<&str> = load.split_whitespace().take(3).collect();
        section = section.row("Load (1/5/15 min)", short.join(" "));
    }
    vec![section]
}

fn memory_sections() -> Vec<Section> {
    let text = read_text(Path::new("/proc/meminfo")).unwrap_or_default();
    let (total, available, swap) = parse_meminfo(&text);
    vec![
        Section::new("Memory")
            .row("Total", format_bytes(total))
            .row("Available", format_bytes(available))
            .row("Used", format_bytes(total.saturating_sub(available)))
            .row("Swap total", format_bytes(swap)),
    ]
}

fn kernel_sections() -> Vec<Section> {
    let mut section = Section::new("Kernel");
    if let Some(version) = read_trim(Path::new("/proc/version")) {
        section = section.row("Version", version);
    }
    if let Some(release) = read_trim(Path::new("/proc/sys/kernel/osrelease")) {
        section = section.row("Release", release);
    }
    if let Some(cmdline) = read_trim(Path::new("/proc/cmdline")) {
        section = section.row("Command line", cmdline);
    }
    vec![section]
}

fn services_sections() -> Vec<Section> {
    if which("systemctl").is_none() {
        return vec![Section::empty_note(
            "Services",
            "systemctl is not installed.",
        )];
    }
    match run_capture(
        "systemctl",
        &[
            "list-units",
            "--type=service",
            "--no-pager",
            "--plain",
            "--no-legend",
        ],
    ) {
        Ok(text) => {
            let rows = parse_systemctl_units(&text);
            if rows.is_empty() {
                vec![Section::empty_note(
                    "Services",
                    "systemctl reported no services.",
                )]
            } else {
                vec![Section {
                    title: "Services (read-only)".into(),
                    rows,
                }]
            }
        }
        Err(error) => vec![Section::empty_note("Services", &error)],
    }
}

fn components_sections() -> Vec<Section> {
    let names = [
        "essential-compositor",
        "essential-shell",
        "essential-settings",
        "essential-greeter",
        "essential-lock",
        "vitrine",
    ];
    let installed: Vec<(&str, bool)> = names
        .iter()
        .map(|name| {
            (
                *name,
                which(name).is_some() || Path::new("/usr/bin").join(name).is_file(),
            )
        })
        .collect();
    let running = running_processes();
    let rows = component_rows(&installed, &running);
    vec![Section {
        title: "System components (installed vs running)".into(),
        rows,
    }]
}

/// Load the read-only sections for a page. Appearance and Profiles are custom
/// UI pages and return no sections. Blocking I/O: run on a worker thread.
pub fn load_page(
    page: Page,
    distro: &Distro,
    compositor: &CompositorStatus,
    plasma_modules: &[(String, String)],
) -> Vec<Section> {
    match page {
        Page::Overview => overview_sections(distro),
        Page::Appearance | Page::Profiles => Vec::new(),
        Page::Displays => drm_sections(),
        Page::Processor => processor_sections(),
        Page::Graphics => graphics_sections(),
        Page::Memory => memory_sections(),
        Page::Storage => storage_sections(),
        Page::Firmware => firmware_sections(),
        Page::Pci => pci_sections(),
        Page::Sensors => sensors_sections(),
        Page::Kernel => kernel_sections(),
        Page::Services => services_sections(),
        Page::Components => components_sections(),
        Page::Compositor => {
            let rows = compositor
                .summary_lines()
                .into_iter()
                .map(|(label, value)| Row::new(label, value))
                .collect();
            vec![Section {
                title: "Compositor".into(),
                rows,
            }]
        }
        Page::Plasma => {
            if plasma_modules.is_empty() {
                vec![Section::empty_note(
                    "KDE Plasma",
                    "No known Plasma modules were reported.",
                )]
            } else {
                vec![Section {
                    title: "KDE Plasma modules".into(),
                    rows: plasma_modules
                        .iter()
                        .map(|(id, title)| Row::new(title.clone(), id.clone()))
                        .collect(),
                }]
            }
        }
    }
}
