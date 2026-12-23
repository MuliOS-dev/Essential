//! Generated Wayland bindings for Essential's compositor-owned glass materials.
//!
//! Bind `EssentialGlassManagerV1` from the registry, create a glass object for a
//! `wl_surface`, and select one of the compositor's advertised material names. The
//! application provides only surface content and a material name; backdrop sampling
//! and rendering stay in the compositor.

pub mod protocol {
    use wayland_client;
    use wayland_client::protocol::*;

    pub mod __interfaces {
        use wayland_client::protocol::__interfaces::*;
        wayland_scanner::generate_interfaces!("../../protocols/essential-glass-v1.xml");
    }

    use self::__interfaces::*;
    wayland_scanner::generate_client_code!("../../protocols/essential-glass-v1.xml");
}

pub use protocol::{
    essential_glass_manager_v1::EssentialGlassManagerV1,
    essential_glass_surface_v1::EssentialGlassSurfaceV1,
};
