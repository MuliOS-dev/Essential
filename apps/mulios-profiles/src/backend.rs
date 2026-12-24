use crate::model::{DiffEntry, Preview, Status};
use serde::de::DeserializeOwned;
use std::ffi::{OsStr, OsString};
use std::fmt;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const MANAGER_NAME: &str = "mulios-profile";
pub const PRIVILEGE_HELPER: &str = "pkexec";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BackendError {
    MissingManager(String),
    MissingHelper(String),
    SpawnFailed {
        program: String,
        message: String,
    },
    CommandFailed {
        program: String,
        args: Vec<String>,
        status: Option<i32>,
        message: String,
    },
    InvalidOutput {
        command: String,
        message: String,
    },
}

impl fmt::Display for BackendError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingManager(name) => write!(
                formatter,
                "MuliOS profile manager is not installed: '{name}' was not found in PATH."
            ),
            Self::MissingHelper(name) => write!(
                formatter,
                "Privilege helper is not available: '{name}' was not found in PATH."
            ),
            Self::SpawnFailed { program, message } => {
                write!(formatter, "Could not run '{program}': {message}")
            }
            Self::CommandFailed {
                program,
                args,
                status,
                message,
            } => {
                let code = status
                    .map(|value| value.to_string())
                    .unwrap_or_else(|| "signal".to_string());
                let detail = if message.is_empty() {
                    "no error output"
                } else {
                    message.as_str()
                };
                write!(
                    formatter,
                    "'{program} {}' failed (exit {code}): {detail}",
                    args.join(" ")
                )
            }
            Self::InvalidOutput { command, message } => {
                write!(formatter, "'{command}' returned invalid output: {message}")
            }
        }
    }
}

impl std::error::Error for BackendError {}

#[derive(Clone, Debug)]
pub struct ProfileManager {
    program: PathBuf,
}

impl ProfileManager {
    pub fn discover() -> Result<Self, BackendError> {
        let path = std::env::var_os("PATH");
        let program = path
            .as_deref()
            .and_then(|value| find_executable_in(MANAGER_NAME, value))
            .ok_or_else(|| BackendError::MissingManager(MANAGER_NAME.to_string()))?;
        Ok(Self::new(program))
    }

    pub fn new(program: impl Into<PathBuf>) -> Self {
        Self {
            program: program.into(),
        }
    }

    pub fn program(&self) -> &Path {
        &self.program
    }

    pub fn list(&self) -> Result<Vec<String>, BackendError> {
        let output = run(&self.program, &[OsString::from("list")])?;
        parse_profile_list(&output)
    }

    pub fn status(&self) -> Result<Status, BackendError> {
        let output = run(
            &self.program,
            &[OsString::from("status"), OsString::from("--json")],
        )?;
        parse_status_json(&output)
    }

    pub fn preview(&self, profile: &str) -> Result<Preview, BackendError> {
        let output = run(
            &self.program,
            &[
                OsString::from("preview"),
                OsString::from(profile),
                OsString::from("--json"),
            ],
        )?;
        parse_preview_json(&output)
    }

    pub fn diff(&self, profile: &str) -> Result<Vec<DiffEntry>, BackendError> {
        let output = run(
            &self.program,
            &[
                OsString::from("diff"),
                OsString::from(profile),
                OsString::from("--json"),
            ],
        )?;
        parse_diff_json(&output)
    }

    pub fn apply_dry_run(&self, profile: &str) -> Result<String, BackendError> {
        run(
            &self.program,
            &[
                OsString::from("apply"),
                OsString::from(profile),
                OsString::from("--dry-run"),
            ],
        )
    }

    pub fn apply_privileged(&self, profile: &str) -> Result<String, BackendError> {
        let path = std::env::var_os("PATH");
        let helper = path
            .as_deref()
            .and_then(|value| find_executable_in(PRIVILEGE_HELPER, value))
            .ok_or_else(|| BackendError::MissingHelper(PRIVILEGE_HELPER.to_string()))?;
        self.apply_with_helper(&helper, profile)
    }

    /// Runs `pkexec <mulios-profile> apply <profile>` with the given helper.
    pub fn apply_with_helper(&self, helper: &Path, profile: &str) -> Result<String, BackendError> {
        let output = run(
            helper,
            &[
                self.program.as_os_str().to_os_string(),
                OsString::from("apply"),
                OsString::from(profile),
            ],
        )?;
        Ok(output.trim_end().to_string())
    }
}

pub fn find_executable_in(name: &str, path: &OsStr) -> Option<PathBuf> {
    let candidate = std::env::split_paths(path)
        .map(|directory| directory.join(name))
        .find(|candidate| candidate.is_file() && is_executable(candidate))?;
    Some(std::fs::canonicalize(&candidate).unwrap_or(candidate))
}

#[cfg(unix)]
fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path)
        .map(|metadata| metadata.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

pub fn parse_profile_list(output: &str) -> Result<Vec<String>, BackendError> {
    let profiles: Vec<String> = output
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(ToOwned::to_owned)
        .collect();
    if profiles.is_empty() {
        return Err(BackendError::InvalidOutput {
            command: "list".to_string(),
            message: "the command returned no profiles".to_string(),
        });
    }
    Ok(profiles)
}

pub fn parse_status_json(output: &str) -> Result<Status, BackendError> {
    parse_json("status --json", output)
}

pub fn parse_preview_json(output: &str) -> Result<Preview, BackendError> {
    parse_json("preview --json", output)
}

pub fn parse_diff_json(output: &str) -> Result<Vec<DiffEntry>, BackendError> {
    parse_json("diff --json", output)
}

fn parse_json<T: DeserializeOwned>(command: &str, output: &str) -> Result<T, BackendError> {
    serde_json::from_str(output).map_err(|error| BackendError::InvalidOutput {
        command: command.to_string(),
        message: format!("invalid JSON: {error}"),
    })
}

fn run(program: &Path, args: &[OsString]) -> Result<String, BackendError> {
    let output = Command::new(program)
        .args(args)
        .output()
        .map_err(|error| BackendError::SpawnFailed {
            program: program.display().to_string(),
            message: error.to_string(),
        })?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
        let message = if stderr.is_empty() { stdout } else { stderr };
        return Err(BackendError::CommandFailed {
            program: program.display().to_string(),
            args: args
                .iter()
                .map(|argument| argument.to_string_lossy().into_owned())
                .collect(),
            status: output.status.code(),
            message,
        });
    }

    String::from_utf8(output.stdout).map_err(|error| BackendError::InvalidOutput {
        command: format!(
            "{} {}",
            program.display(),
            args.iter()
                .map(|argument| argument.to_string_lossy())
                .collect::<Vec<_>>()
                .join(" ")
        ),
        message: format!("standard output is not UTF-8: {error}"),
    })
}
