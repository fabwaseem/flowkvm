//! Operating-system permissions FlowKVM needs, for the setup checklist in the app.
//!
//! * macOS: Accessibility (to be controlled: posting input) and Input Monitoring (to control
//!   other PCs: the event tap). Both are granted per app in System Settings and survive updates
//!   only for a stably signed app.
//! * Linux: on Wayland (or without X11) being controlled needs write access to `/dev/uinput`;
//!   controlling other PCs from a Wayland session isn't available yet.
//! * Windows: nothing to grant.

use serde::Serialize;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct PermissionItem {
    pub id: &'static str,
    pub title: &'static str,
    pub description: String,
    pub granted: bool,
    /// Label for the button that helps (opens settings); `None` when there's no button.
    pub action: Option<&'static str>,
}

/// Everything the user may need to allow on this PC (empty on Windows).
pub fn status() -> Vec<PermissionItem> {
    #[cfg(target_os = "macos")]
    {
        let p = flowkvm_input_macos::permissions();
        vec![
            PermissionItem {
                id: "accessibility",
                title: "Accessibility",
                description: "Lets your other PCs control this Mac. Turn on FlowKVM in System Settings → Privacy & Security → Accessibility.".into(),
                granted: p.accessibility,
                action: Some("Open Accessibility settings"),
            },
            PermissionItem {
                id: "input_monitoring",
                title: "Input Monitoring",
                description: "Lets this Mac's keyboard and mouse control your other PCs. Turn on FlowKVM in System Settings → Privacy & Security → Input Monitoring, then restart FlowKVM.".into(),
                granted: p.input_monitoring,
                action: Some("Open Input Monitoring settings"),
            },
        ]
    }
    #[cfg(target_os = "linux")]
    {
        use flowkvm_input_linux::{session, uinput_writable, Session};
        let mut items = Vec::new();
        let x11 = session() == Session::X11;
        if !x11 {
            items.push(PermissionItem {
                id: "uinput",
                title: "Virtual input device",
                description: if uinput_writable() {
                    "FlowKVM can type and move the pointer on this PC.".into()
                } else {
                    "To be controlled by your other PCs, FlowKVM needs access to /dev/uinput. The .deb package sets this up; otherwise run: echo 'KERNEL==\"uinput\", TAG+=\"uaccess\"' | sudo tee /etc/udev/rules.d/60-flowkvm.rules && sudo udevadm control --reload && sudo udevadm trigger, then log out and back in.".into()
                },
                granted: uinput_writable(),
                action: None,
            });
            items.push(PermissionItem {
                id: "wayland_capture",
                title: "Controlling other PCs from this PC",
                description: "On Wayland, this PC can be controlled but can't yet control others. Log in with an X11 session (\"Ubuntu on Xorg\") to use this PC's keyboard and mouse everywhere.".into(),
                granted: false,
                action: None,
            });
        }
        items
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        Vec::new()
    }
}

/// Show the system prompts for missing permissions (macOS shows them once per app).
pub fn request() {
    #[cfg(target_os = "macos")]
    flowkvm_input_macos::request_permissions();
}

/// Open the settings page for a permission. Returns false if there is none.
pub fn open_settings(id: &str) -> bool {
    #[cfg(target_os = "macos")]
    {
        let pane = match id {
            "accessibility" => "Privacy_Accessibility",
            "input_monitoring" => "Privacy_ListenEvent",
            _ => return false,
        };
        let url = format!("x-apple.systempreferences:com.apple.preference.security?{pane}");
        std::process::Command::new("open").arg(url).spawn().is_ok()
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = id;
        false
    }
}
