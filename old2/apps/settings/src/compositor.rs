//! Essential compositor status from the live Wayland glass global.

use essential_glass_client::EssentialGlassManagerV1;
use std::path::{Path, PathBuf};
use wayland_client::{
    Connection, Dispatch, QueueHandle, delegate_noop,
    globals::{GlobalListContents, registry_queue_init},
    protocol::wl_registry,
};

pub const STATUS_DIR: &str = "essential-compositor";
pub const STATUS_FILE: &str = "status.json";

#[derive(Clone, Debug, PartialEq)]
pub struct CompositorCapabilities {
    pub flags: u32,
    pub max_corner_radius: u32,
    pub max_squircle_exponent_milli: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CompositorQuality {
    pub level: u32,
    pub cost_micros: u32,
    pub blur_passes: u32,
    pub blur_scale: u32,
}

impl CompositorQuality {
    pub fn level_label(&self) -> &'static str {
        match self.level {
            0 => "Normal",
            1 => "Reduced",
            2 => "Emergency",
            _ => "Unknown",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum CompositorState {
    Unavailable(String),
    Connected {
        session: String,
        capabilities: Option<CompositorCapabilities>,
        quality: Option<CompositorQuality>,
        note: Option<String>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct CompositorStatus {
    pub state: CompositorState,
}

impl CompositorStatus {
    pub fn available(&self) -> bool {
        matches!(self.state, CompositorState::Connected { .. })
    }

    pub fn summary_lines(&self) -> Vec<(String, String)> {
        match &self.state {
            CompositorState::Unavailable(reason) => vec![
                ("Compositor".into(), "Unavailable".into()),
                ("Reason".into(), reason.clone()),
                ("essential-glass-v1".into(), "Unavailable".into()),
            ],
            CompositorState::Connected {
                session,
                capabilities,
                quality,
                note,
            } => {
                let mut lines = vec![
                    ("Compositor".into(), "Connected".into()),
                    ("Wayland glass protocol".into(), session.clone()),
                ];
                if let Some(capabilities) = capabilities {
                    lines.push(("Glass effects".into(), capability_text(capabilities.flags)));
                    lines.push((
                        "Maximum corner radius".into(),
                        format!("{} px", capabilities.max_corner_radius),
                    ));
                }
                if let Some(quality) = quality {
                    lines.push(("Quality level".into(), quality.level_label().into()));
                    lines.push((
                        "Frame cost".into(),
                        format!("{:.2} ms", quality.cost_micros as f32 / 1000.0),
                    ));
                    lines.push(("Blur passes".into(), quality.blur_passes.to_string()));
                    lines.push(("Blur scale".into(), format!("1/{}", quality.blur_scale)));
                } else {
                    lines.push(("Quality telemetry".into(), "Not reported".into()));
                }
                if let Some(note) = note {
                    lines.push(("Note".into(), note.clone()));
                }
                lines
            }
        }
    }
}

pub fn capability_text(flags: u32) -> String {
    let mut names = Vec::new();
    for (bit, name) in [
        (1, "blur"),
        (2, "refraction"),
        (4, "dispersion"),
        (8, "rounded shapes"),
    ] {
        if flags & bit != 0 {
            names.push(name);
        }
    }
    if names.is_empty() {
        "none".into()
    } else {
        names.join(", ")
    }
}

pub fn status_path(runtime_dir: &Path) -> PathBuf {
    runtime_dir.join(STATUS_DIR).join(STATUS_FILE)
}

struct CompositorProbe;

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for CompositorProbe {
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

delegate_noop!(CompositorProbe: ignore EssentialGlassManagerV1);

pub fn probe() -> CompositorStatus {
    let unavailable = |reason: String| CompositorStatus {
        state: CompositorState::Unavailable(reason),
    };
    let Ok(connection) = Connection::connect_to_env() else {
        return unavailable("No active Wayland session".into());
    };
    let Ok((globals, _event_queue)) = registry_queue_init::<CompositorProbe>(&connection) else {
        return unavailable("Could not read the Wayland registry".into());
    };
    let queue_handle = _event_queue.handle();
    if globals
        .bind::<EssentialGlassManagerV1, _, _>(&queue_handle, 1..=1, ())
        .is_err()
    {
        return unavailable("essential-glass-v1 is not advertised by this compositor".into());
    }

    CompositorStatus {
        state: CompositorState::Connected {
            session: "essential-glass-v1, version 1".into(),
            // Version 1 has no capability query. Avoid reporting implementation
            // details as negotiated compositor capabilities.
            capabilities: None,
            quality: None,
            note: Some(
                "Protocol v1 does not report effect or performance capabilities. Glass appearance is loaded from the shared user settings file.".into(),
            ),
        },
    }
}
