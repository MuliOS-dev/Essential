//! Essential Settings entry point. Refuses to run as root; appearance writes
//! go to the user's `~/.config/essential-de/appearance.toml`.

fn main() -> iced::Result {
    // Never run Settings as root.
    // SAFETY: geteuid has no preconditions.
    if unsafe { libc::geteuid() } == 0 && std::env::var_os("ESSENTIAL_ALLOW_ROOT").is_none() {
        eprintln!("essential-settings: do not run as root; start it as your desktop user.");
        std::process::exit(1);
    }
    essential_settings::app::run()
}
