//! Explorer integration: a "FlowKVM (send to PC)" entry in the Send to menu, which runs
//! `FlowKVM --send <files>` (see cli.rs).

/// Add the Send to entry if it's missing (or remove it). Runs in the background.
pub(crate) fn sync(enabled: bool) {
    #[cfg(windows)]
    std::thread::spawn(move || {
        let Some(appdata) = std::env::var_os("APPDATA") else {
            return;
        };
        let link = std::path::PathBuf::from(appdata)
            .join(r"Microsoft\Windows\SendTo\FlowKVM (other PC).lnk");
        if !enabled {
            let _ = std::fs::remove_file(&link);
            return;
        }
        // A development build never takes over the menu (it would point it at itself).
        if cfg!(debug_assertions) {
            return;
        }
        let Ok(exe) = std::env::current_exe() else {
            return;
        };
        // Always written again: it may point at an older install or a development build.
        let ps = format!(
            "$s=(New-Object -ComObject WScript.Shell).CreateShortcut('{}');$s.TargetPath='{}';$s.Arguments='--send';$s.IconLocation='{},0';$s.Description='Send to the PC connected with FlowKVM';$s.Save()",
            link.display().to_string().replace('\'', "''"),
            exe.display().to_string().replace('\'', "''"),
            exe.display().to_string().replace('\'', "''"),
        );
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let r = std::process::Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", &ps])
            .creation_flags(CREATE_NO_WINDOW)
            .status();
        if !r.is_ok_and(|s| s.success()) {
            tracing::warn!("couldn't add FlowKVM to the Send to menu");
        }
    });
    #[cfg(not(windows))]
    let _ = enabled;
}
