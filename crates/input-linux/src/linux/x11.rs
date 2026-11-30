//! Thin helpers around an X11 connection (x11rb, pure Rust: no libX11 needed).

use x11rb::connection::Connection;
use x11rb::protocol::xproto::Window;
use x11rb::rust_connection::RustConnection;

pub struct X11 {
    pub conn: RustConnection,
    pub root: Window,
}

impl X11 {
    /// Connect to `$DISPLAY` (also works through XWayland for read-only queries).
    pub fn connect() -> Option<Self> {
        std::env::var_os("DISPLAY")?;
        let (conn, screen) = x11rb::connect(None).ok()?;
        let root = conn.setup().roots.get(screen)?.root;
        Some(Self { conn, root })
    }

    pub fn flush(&self) {
        let _ = self.conn.flush();
    }
}
