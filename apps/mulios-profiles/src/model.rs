use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct SchedulerStatus {
    pub active: Option<String>,
    pub profile: Option<String>,
    pub scxctl_available: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct Status {
    pub schema_version: u32,
    pub generated_at: String,
    pub active_profile: String,
    pub kernel_release: String,
    pub scheduler: SchedulerStatus,
    pub pending: bool,
    pub pending_actions: Vec<String>,
    pub active_source: Option<String>,
    pub groups: Vec<String>,
    pub unavailable_keys: Vec<String>,
    pub conflicts: BTreeMap<String, Vec<String>>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct Packages {
    pub repo: Vec<String>,
    pub aur: Vec<String>,
    pub optional_groups: BTreeMap<String, Vec<String>>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct Services {
    pub enable: Vec<String>,
    pub disable: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct Scheduler {
    pub profile: Option<String>,
    pub command: Option<Vec<String>>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct Preview {
    pub profile: String,
    pub name: String,
    pub description: String,
    pub settings: BTreeMap<String, String>,
    pub packages: Packages,
    pub groups: Vec<String>,
    pub services: Services,
    pub scheduler: Scheduler,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct DiffEntry {
    pub key: String,
    pub before: String,
    pub after: String,
    pub description: String,
}
