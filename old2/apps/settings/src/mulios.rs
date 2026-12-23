//! MuliOS Profiles integration. This module is only shown when
//! `/etc/os-release` has the exact line `NAME="MuliOS"`.
//!
//! It uses the real `mulios-profile` commands and nothing else:
//! `list`, `show <name>`, `describe <name>`, `apply <name> --dry-run`, and
//! `pkexec <mulios-profile> apply <name>`. Settings never runs as root.

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const COMMAND: &str = "mulios-profile";
pub const ACTIVE_FILE: &str = "/etc/mulios-profile/active.json";

#[derive(Clone, Debug, PartialEq)]
pub struct Profile {
    pub name: String,
    pub description: String,
    pub settings: Vec<(String, String)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Profiles {
    pub exe: PathBuf,
    pub list: Vec<Profile>,
    /// `None` means no profile is recorded: the UI shows `Unknown`.
    pub active: Option<String>,
}

/// Only plain lowercase names are ever passed back to the command.
pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 32
        && name
            .bytes()
            .next()
            .map(|first| first.is_ascii_lowercase() || first.is_ascii_digit())
            .unwrap_or(false)
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
}

pub fn validate_profile_name(name: &str) -> Result<(), String> {
    if valid_name(name) {
        Ok(())
    } else {
        Err(format!("invalid profile name: {name:?}"))
    }
}

pub fn parse_list(text: &str) -> Result<Vec<String>, String> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(|line| {
            valid_name(line)
                .then(|| line.to_owned())
                .ok_or_else(|| format!("{COMMAND} list printed an unexpected name: {line:?}"))
        })
        .collect()
}

pub fn parse_show(json: &str) -> Result<Vec<(String, String)>, String> {
    let value: Value =
        serde_json::from_str(json).map_err(|error| format!("{COMMAND} show: {error}"))?;
    let object = value.as_object().ok_or("show did not print an object")?;
    let mut settings: Vec<(String, String)> = object
        .iter()
        .map(|(key, value)| {
            (
                key.clone(),
                value
                    .as_str()
                    .map_or_else(|| value.to_string(), str::to_owned),
            )
        })
        .collect();
    settings.sort();
    Ok(settings)
}

/// Parse `active.json`. A missing, invalid or unexpected file is `None`
/// (shown as `Unknown`), never a guess.
pub fn parse_active(json: &str) -> Option<String> {
    let value: Value = serde_json::from_str(json).ok()?;
    value
        .get("profile")
        .and_then(Value::as_str)
        .filter(|name| valid_name(name))
        .map(str::to_owned)
}

pub fn read_active(path: &Path) -> Option<String> {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| parse_active(&text))
}

/// One exact command line. No shell, no word splitting.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandSpec {
    pub program: PathBuf,
    pub args: Vec<String>,
}

impl CommandSpec {
    pub fn new(program: impl Into<PathBuf>, args: &[&str]) -> Self {
        Self {
            program: program.into(),
            args: args.iter().map(|arg| (*arg).to_owned()).collect(),
        }
    }

    pub fn display(&self) -> String {
        let mut parts = vec![self.program.display().to_string()];
        parts.extend(self.args.iter().cloned());
        parts.join(" ")
    }

    pub fn command(&self) -> Command {
        let mut command = Command::new(&self.program);
        command.args(&self.args);
        command
    }
}

pub fn list_spec(exe: &Path) -> CommandSpec {
    CommandSpec::new(exe, &["list"])
}

pub fn describe_spec(exe: &Path, name: &str) -> Result<CommandSpec, String> {
    validate_profile_name(name)?;
    Ok(CommandSpec::new(exe, &["describe", name]))
}

pub fn show_spec(exe: &Path, name: &str) -> Result<CommandSpec, String> {
    validate_profile_name(name)?;
    Ok(CommandSpec::new(exe, &["show", name]))
}

pub fn dry_run_spec(exe: &Path, name: &str) -> Result<CommandSpec, String> {
    validate_profile_name(name)?;
    Ok(CommandSpec::new(exe, &["apply", name, "--dry-run"]))
}

/// Apply through pkexec. The executable path and the validated name are
/// separate arguments; there is no shell and no PATH lookup for the name.
pub fn apply_spec(exe: &Path, name: &str) -> Result<CommandSpec, String> {
    validate_profile_name(name)?;
    if !exe.is_absolute() {
        return Err(format!(
            "{} must be an absolute path for pkexec",
            exe.display()
        ));
    }
    Ok(CommandSpec {
        program: PathBuf::from("pkexec"),
        args: vec![
            exe.display().to_string(),
            "apply".to_owned(),
            name.to_owned(),
        ],
    })
}

fn run_spec(spec: &CommandSpec) -> Result<String, String> {
    let output = spec
        .command()
        .output()
        .map_err(|error| format!("{}: {error}", spec.program.display()))?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        Err(format!("{}: {}", spec.display(), stderr.trim()))
    }
}

/// Load with an injected runner so tests use the real command arguments
/// without needing `mulios-profile` installed.
pub fn load_with(
    exe: &Path,
    active_file: &Path,
    run: &mut dyn FnMut(&CommandSpec) -> Result<String, String>,
) -> Result<Profiles, String> {
    let names = parse_list(&run(&list_spec(exe))?)?;
    let mut list = Vec::with_capacity(names.len());
    for name in names {
        let description = run(&describe_spec(exe, &name)?)?.trim().to_owned();
        let settings = parse_show(&run(&show_spec(exe, &name)?)?)?;
        list.push(Profile {
            name,
            description,
            settings,
        });
    }
    Ok(Profiles {
        exe: exe.to_path_buf(),
        list,
        active: read_active(active_file),
    })
}

pub fn load_installed() -> Result<Profiles, String> {
    let exe = crate::info::which(COMMAND)
        .ok_or_else(|| format!("{COMMAND} is not installed (not found on PATH)"))?;
    load_with(&exe, Path::new(ACTIVE_FILE), &mut run_spec)
}

pub fn dry_run(profiles: &Profiles, name: &str) -> Result<String, String> {
    let spec = dry_run_spec(&profiles.exe, name)?;
    run_spec(&spec)
}

pub fn apply(profiles: &Profiles, name: &str) -> Result<String, String> {
    let spec = apply_spec(&profiles.exe, name)?;
    run_spec(&spec)
}
