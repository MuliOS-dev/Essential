//! Page catalogue, sidebar groups and searchable setting descriptors.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Page {
    Overview,
    Appearance,
    Displays,
    Processor,
    Graphics,
    Memory,
    Storage,
    Firmware,
    Pci,
    Sensors,
    Kernel,
    Services,
    Components,
    Compositor,
    Plasma,
    Profiles,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Group {
    General,
    Desktop,
    Hardware,
    Advanced,
}

impl Group {
    pub const ALL: [Group; 4] = [
        Group::General,
        Group::Desktop,
        Group::Hardware,
        Group::Advanced,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Group::General => "General",
            Group::Desktop => "Desktop",
            Group::Hardware => "Hardware",
            Group::Advanced => "Advanced",
        }
    }
}

impl Page {
    pub const ALL: [Page; 16] = [
        Page::Overview,
        Page::Appearance,
        Page::Compositor,
        Page::Displays,
        Page::Processor,
        Page::Graphics,
        Page::Memory,
        Page::Storage,
        Page::Firmware,
        Page::Pci,
        Page::Sensors,
        Page::Kernel,
        Page::Services,
        Page::Components,
        Page::Plasma,
        Page::Profiles,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Page::Overview => "Overview",
            Page::Appearance => "Appearance",
            Page::Compositor => "Compositor",
            Page::Displays => "Displays",
            Page::Processor => "Processor",
            Page::Graphics => "Graphics",
            Page::Memory => "Memory",
            Page::Storage => "Storage",
            Page::Firmware => "Firmware",
            Page::Pci => "PCI devices",
            Page::Sensors => "Sensors",
            Page::Kernel => "Kernel and boot",
            Page::Services => "Services",
            Page::Components => "System components",
            Page::Plasma => "KDE Plasma",
            Page::Profiles => "MuliOS Profiles",
        }
    }

    pub fn group(self) -> Group {
        match self {
            Page::Overview | Page::Appearance => Group::General,
            Page::Compositor | Page::Displays | Page::Plasma | Page::Profiles => Group::Desktop,
            Page::Processor
            | Page::Graphics
            | Page::Memory
            | Page::Storage
            | Page::Firmware
            | Page::Pci
            | Page::Sensors => Group::Hardware,
            Page::Kernel | Page::Services | Page::Components => Group::Advanced,
        }
    }

    pub fn keywords(self) -> &'static str {
        match self {
            Page::Overview => "about distribution version hostname uptime system",
            Page::Appearance => {
                "theme dark light accent glass blur shine refraction dispersion tint radius motion reduce transparency material quality surface materials windows menus popups dock hot corners"
            }
            Page::Compositor => {
                "essential compositor essential-glass-v1 quality blur refraction glass status"
            }
            Page::Displays => "display monitor output drm resolution mode",
            Page::Processor => "cpu processor cores model load",
            Page::Graphics => "gpu graphics vulkan video card pci",
            Page::Memory => "ram memory swap",
            Page::Storage => "disk storage mount filesystem block devices",
            Page::Firmware => "bios uefi firmware motherboard dmi",
            Page::Pci => "pci devices bus",
            Page::Sensors => "temperature fan voltage hwmon thermal",
            Page::Kernel => "kernel boot cmdline version",
            Page::Services => "services systemd units running",
            Page::Components => "components installed running processes",
            Page::Plasma => "kde plasma kcmshell system settings modules",
            Page::Profiles => "mulios profile profiles sysctl active kernel",
        }
    }
}

/// Pages visible in this session. Profiles needs MuliOS; Plasma needs kcmshell6.
pub fn visible_pages(mulios: bool, plasma_available: bool) -> Vec<Page> {
    Page::ALL
        .into_iter()
        .filter(|page| match page {
            Page::Profiles => mulios,
            Page::Plasma => plasma_available,
            _ => true,
        })
        .collect()
}

/// A control on a page. Global search finds these even before loading.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SettingDescriptor {
    pub page: Page,
    pub title: &'static str,
    pub detail: &'static str,
}

pub const SETTINGS: &[SettingDescriptor] = &[
    SettingDescriptor {
        page: Page::Appearance,
        title: "Theme",
        detail: "Dark, light or system mode",
    },
    SettingDescriptor {
        page: Page::Appearance,
        title: "Accent color",
        detail: "Color of controls",
    },
    SettingDescriptor {
        page: Page::Appearance,
        title: "Transparency",
        detail: "Glass density",
    },
    SettingDescriptor {
        page: Page::Appearance,
        title: "Blur strength",
        detail: "Backdrop blur amount",
    },
    SettingDescriptor {
        page: Page::Appearance,
        title: "Blur radius",
        detail: "Blur radius in pixels",
    },
    SettingDescriptor {
        page: Page::Appearance,
        title: "Shine",
        detail: "Rim light and inner highlight",
    },
    SettingDescriptor {
        page: Page::Appearance,
        title: "Refraction",
        detail: "Edge refraction strength",
    },
    SettingDescriptor {
        page: Page::Appearance,
        title: "Dispersion",
        detail: "Chromatic dispersion",
    },
    SettingDescriptor {
        page: Page::Appearance,
        title: "Surface tint",
        detail: "Neutral, cool, warm or graphite",
    },
    SettingDescriptor {
        page: Page::Appearance,
        title: "Material preset",
        detail: "Clear, liquid, frosted, smoked, liquid glass",
    },
    SettingDescriptor {
        page: Page::Appearance,
        title: "Surface materials",
        detail: "Independent presets for window, menu, popup and dock material profiles",
    },
    SettingDescriptor {
        page: Page::Appearance,
        title: "Quality",
        detail: "Quality, balanced, performance or battery",
    },
    SettingDescriptor {
        page: Page::Appearance,
        title: "Corner radius",
        detail: "Shared corner radius",
    },
    SettingDescriptor {
        page: Page::Appearance,
        title: "Motion preset",
        detail: "Calm, normal or snappy springs",
    },
    SettingDescriptor {
        page: Page::Appearance,
        title: "Animation speed",
        detail: "Motion speed multiplier",
    },
    SettingDescriptor {
        page: Page::Appearance,
        title: "Reduce motion",
        detail: "Use short fades",
    },
    SettingDescriptor {
        page: Page::Appearance,
        title: "Reduce transparency",
        detail: "Opaque surfaces",
    },
    SettingDescriptor {
        page: Page::Appearance,
        title: "Reduced effects",
        detail: "Soften refraction and blur",
    },
    SettingDescriptor {
        page: Page::Appearance,
        title: "Contrast guard",
        detail: "Raise tint for readable text",
    },
    SettingDescriptor {
        page: Page::Appearance,
        title: "Hot corners",
        detail: "Configurable hot corners, off by default",
    },
    SettingDescriptor {
        page: Page::Appearance,
        title: "Reset appearance",
        detail: "Two-step reset to defaults",
    },
    SettingDescriptor {
        page: Page::Compositor,
        title: "Compositor status",
        detail: "Essential and essential-glass-v1",
    },
    SettingDescriptor {
        page: Page::Displays,
        title: "Displays",
        detail: "Connected outputs and modes",
    },
    SettingDescriptor {
        page: Page::Processor,
        title: "Processor",
        detail: "CPU model and cores",
    },
    SettingDescriptor {
        page: Page::Graphics,
        title: "Graphics",
        detail: "Graphics devices and Vulkan",
    },
    SettingDescriptor {
        page: Page::Memory,
        title: "Memory",
        detail: "RAM and swap",
    },
    SettingDescriptor {
        page: Page::Storage,
        title: "Storage",
        detail: "Mounted filesystems",
    },
    SettingDescriptor {
        page: Page::Firmware,
        title: "Firmware",
        detail: "BIOS and UEFI",
    },
    SettingDescriptor {
        page: Page::Pci,
        title: "PCI devices",
        detail: "PCI bus devices",
    },
    SettingDescriptor {
        page: Page::Sensors,
        title: "Sensors",
        detail: "Hardware monitor readings",
    },
    SettingDescriptor {
        page: Page::Kernel,
        title: "Kernel and boot",
        detail: "Kernel version and command line",
    },
    SettingDescriptor {
        page: Page::Services,
        title: "Services",
        detail: "Read-only service list",
    },
    SettingDescriptor {
        page: Page::Components,
        title: "System components",
        detail: "Installed versus running",
    },
    SettingDescriptor {
        page: Page::Plasma,
        title: "KDE Plasma",
        detail: "Native Plasma modules",
    },
    SettingDescriptor {
        page: Page::Profiles,
        title: "MuliOS Profiles",
        detail: "Kernel profiles",
    },
];
