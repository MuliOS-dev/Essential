use cosmic::app::Settings;
use cosmic::iced::Size;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();
    let settings = Settings::default().size(Size::new(1020.0, 700.0));
    cosmic::app::run::<mulios_profiles::app::ProfilesApp>(settings, ())?;
    Ok(())
}
