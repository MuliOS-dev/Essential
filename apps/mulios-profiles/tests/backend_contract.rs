use mulios_profiles::backend::{
    find_executable_in, parse_diff_json, parse_preview_json, parse_profile_list,
    parse_status_json, BackendError, ProfileManager,
};
use std::ffi::OsStr;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

const LIST_FIXTURE: &str = include_str!("fixtures/list.txt");
const STATUS_FIXTURE: &str = include_str!("fixtures/status.json");
const PREVIEW_FIXTURE: &str = include_str!("fixtures/preview_gaming.json");
const DIFF_FIXTURE: &str = include_str!("fixtures/diff_gaming.json");

fn temp_dir(tag: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!(
        "mulios-profiles-test-{}-{}",
        std::process::id(),
        tag
    ));
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(&path).expect("create test directory");
    path
}

fn write_executable(dir: &Path, name: &str, body: &str) -> PathBuf {
    let path = dir.join(name);
    fs::write(&path, body).expect("write test script");
    let mut permissions = fs::metadata(&path).expect("stat test script").permissions();
    permissions.set_mode(0o755);
    fs::set_permissions(&path, permissions).expect("chmod test script");
    path
}

fn fake_manager_script(log_path: &Path) -> String {
    format!(
        r#"#!/bin/sh
printf '%s\n' "$*" >> "{log}"
case "$1" in
  list)
    printf 'gaming\ncode\nai\nstudy\nprivacy\ncasual\ncustom\n'
    ;;
  status)
    cat <<'JSON'
{status}
JSON
    ;;
  preview)
    cat <<'JSON'
{preview}
JSON
    ;;
  diff)
    cat <<'JSON'
{diff}
JSON
    ;;
  apply)
    printf 'Profile: %s\n' "$2"
    ;;
  *)
    printf 'unknown command: %s\n' "$1" >&2
    exit 2
    ;;
esac
"#,
        log = log_path.display(),
        status = STATUS_FIXTURE,
        preview = PREVIEW_FIXTURE,
        diff = DIFF_FIXTURE,
    )
}

#[test]
fn real_fixtures_parse_with_the_observed_contract() {
    let profiles = parse_profile_list(LIST_FIXTURE).expect("parse list fixture");
    assert_eq!(
        profiles,
        vec!["gaming", "code", "ai", "study", "privacy", "casual", "custom"]
    );

    let status = parse_status_json(STATUS_FIXTURE).expect("parse status fixture");
    assert_eq!(status.schema_version, 1);
    assert_eq!(status.active_profile, "none");
    assert_eq!(status.active_source, None);
    assert_eq!(status.scheduler.active, None);
    assert_eq!(status.scheduler.profile, None);
    assert!(!status.scheduler.scxctl_available);
    assert!(!status.pending);

    let preview = parse_preview_json(PREVIEW_FIXTURE).expect("parse preview fixture");
    assert_eq!(preview.profile, "gaming");
    assert_eq!(preview.name, "Gaming");
    assert_eq!(preview.settings.get("vm.swappiness"), Some(&"10".to_string()));
    assert_eq!(preview.packages.repo.len(), 6);
    assert_eq!(preview.packages.aur, vec!["protonup-qt"]);
    assert!(preview.packages.optional_groups.contains_key("32bit"));
    assert_eq!(
        preview.scheduler.profile.as_deref(),
        Some("scx_lavd")
    );
    assert_eq!(preview.warnings.len(), 2);

    let diff = parse_diff_json(DIFF_FIXTURE).expect("parse diff fixture");
    assert_eq!(diff.len(), 4);
    assert_eq!(diff[0].key, "vm.dirty_background_ratio");
    assert_eq!(diff[0].before, "10");
    assert_eq!(diff[0].after, "5");
}

#[test]
fn empty_profile_list_is_an_error() {
    let error = parse_profile_list(" \n\n\t\n").expect_err("empty list must fail");
    assert!(matches!(
        error,
        BackendError::InvalidOutput { ref command, .. } if command == "list"
    ));
}

#[test]
fn invalid_json_is_an_error() {
    let error = parse_status_json("{not json").expect_err("bad JSON must fail");
    assert!(matches!(
        error,
        BackendError::InvalidOutput { ref command, .. } if command == "status --json"
    ));
}

#[test]
fn find_executable_in_finds_named_script_and_reports_missing() {
    let dir = temp_dir("find");
    let script = write_executable(&dir, "mulios-profile", "#!/bin/sh\nexit 0\n");
    let found = find_executable_in("mulios-profile", dir.as_os_str()).expect("find script");
    assert_eq!(found, fs::canonicalize(&script).unwrap());
    assert!(find_executable_in("other-command", dir.as_os_str()).is_none());
    let empty = temp_dir("empty");
    assert!(find_executable_in("mulios-profile", empty.as_os_str()).is_none());

    let _ = fs::remove_dir_all(&dir);
    let _ = fs::remove_dir_all(&empty);
}

#[test]
fn manager_uses_real_arguments_and_parses_outputs() {
    let dir = temp_dir("manager");
    let log = dir.join("calls.log");
    let script = write_executable(&dir, "mulios-profile", &fake_manager_script(&log));
    let manager = ProfileManager::new(&script);

    assert_eq!(manager.list().expect("list"), parse_profile_list(LIST_FIXTURE).unwrap());
    assert_eq!(manager.status().expect("status"), parse_status_json(STATUS_FIXTURE).unwrap());
    assert_eq!(manager.preview("gaming").expect("preview"), parse_preview_json(PREVIEW_FIXTURE).unwrap());
    assert_eq!(manager.diff("gaming").expect("diff"), parse_diff_json(DIFF_FIXTURE).unwrap());
    assert_eq!(manager.apply_dry_run("gaming").expect("dry run").trim_end(), "Profile: gaming");

    let calls = fs::read_to_string(&log).expect("read call log");
    let expected = [
        "list",
        "status --json",
        "preview gaming --json",
        "diff gaming --json",
        "apply gaming --dry-run",
    ];
    assert_eq!(calls.lines().collect::<Vec<_>>(), expected);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn apply_with_helper_passes_program_and_profile_to_helper() {
    let dir = temp_dir("helper");
    let log = dir.join("helper.log");
    let manager_script = write_executable(&dir, "mulios-profile", "#!/bin/sh\nexit 0\n");
    let helper_script = write_executable(
        &dir,
        "fake-helper",
        &format!(
            "#!/bin/sh\nprintf '%s\\n' \"$*\" >> \"{}\"\nprintf 'Applied MuliOS gaming profile\\n'\n",
            log.display()
        ),
    );
    let manager = ProfileManager::new(&manager_script);

    let output = manager
        .apply_with_helper(&helper_script, "gaming")
        .expect("privileged apply via helper");
    assert_eq!(output, "Applied MuliOS gaming profile");
    let calls = fs::read_to_string(&log).expect("read helper log");
    assert_eq!(
        calls.trim_end(),
        format!("{} apply gaming", manager_script.display())
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn command_failure_exposes_stderr_and_status() {
    let dir = temp_dir("failure");
    let script = write_executable(
        &dir,
        "mulios-profile",
        "#!/bin/sh\nprintf 'mulios-profile: applying a profile requires root\\n' >&2\nexit 2\n",
    );
    let manager = ProfileManager::new(&script);
    let error = manager.list().expect_err("failure must be reported");
    match &error {
        BackendError::CommandFailed {
            status, message, ..
        } => {
            assert_eq!(*status, Some(2));
            assert_eq!(message, "mulios-profile: applying a profile requires root");
        }
        other => panic!("unexpected error: {other:?}"),
    }
    let text = error.to_string();
    assert!(text.contains("exit 2"));
    assert!(text.contains("requires root"));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn missing_manager_and_helper_have_clear_messages() {
    let manager_error = BackendError::MissingManager("mulios-profile".to_string());
    assert!(manager_error.to_string().contains("not installed"));
    assert!(manager_error.to_string().contains("mulios-profile"));
    let helper_error = BackendError::MissingHelper("pkexec".to_string());
    assert!(helper_error.to_string().contains("pkexec"));
    assert!(find_executable_in("pkexec", OsStr::new("")).is_none());
}
