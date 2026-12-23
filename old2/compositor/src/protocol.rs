use std::sync::{Arc, Mutex};

use wayland_server;
use wayland_server::protocol::*;

pub mod essential_glass {
    use wayland_server;
    use wayland_server::protocol::*;

    pub mod __interfaces {
        use wayland_server::protocol::__interfaces::*;
        wayland_scanner::generate_interfaces!("../protocols/essential-glass-v1.xml");
    }

    use self::__interfaces::*;
    wayland_scanner::generate_server_code!("../protocols/essential-glass-v1.xml");
}

#[derive(Debug, Clone, Default)]
pub struct GlassRequest {
    pub material: Option<String>,
    pub corner_radius: Option<f32>,
}

pub struct GlassSurfaceData {
    pub target: wl_surface::WlSurface,
    pub state: Arc<Mutex<GlassRequest>>,
}
