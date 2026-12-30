const _: &[u8] = include_bytes!("../protocols/vde-shell-v1.xml");

#[cfg(feature = "client")]
pub mod client {
    use wayland_client::{self, protocol::*};

    pub mod __interfaces {
        use wayland_client::protocol::__interfaces::*;

        wayland_scanner::generate_interfaces!("protocols/vde-shell-v1.xml");
    }

    use self::__interfaces::*;

    wayland_scanner::generate_client_code!("protocols/vde-shell-v1.xml");
}

#[cfg(feature = "server")]
pub mod server {
    use wayland_server::{self, protocol::*};

    pub mod __interfaces {
        use wayland_server::protocol::__interfaces::*;

        wayland_scanner::generate_interfaces!("protocols/vde-shell-v1.xml");
    }

    use self::__interfaces::*;

    wayland_scanner::generate_server_code!("protocols/vde-shell-v1.xml");
}
