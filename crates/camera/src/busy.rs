//! Finding out which other program has the camera open.
//!
//! On Linux a program using a USB device holds `/dev/bus/usb/BBB/DDD` open,
//! which shows up under `/proc/<pid>/fd`. Other systems: not implemented yet.

/// Name of a process holding the device, e.g. "gvfsd-gphoto2 (pid 2314)".
#[cfg(target_os = "linux")]
pub fn who_holds(bus: u8, address: u8) -> Option<String> {
    let target = format!("/dev/bus/usb/{bus:03}/{address:03}");
    let me = std::process::id();
    let mut found = Vec::new();
    for entry in std::fs::read_dir("/proc").ok()?.flatten() {
        let Some(pid) = entry.file_name().to_str().and_then(|s| s.parse::<u32>().ok()) else {
            continue;
        };
        if pid == me {
            continue;
        }
        let Ok(fds) = std::fs::read_dir(entry.path().join("fd")) else { continue };
        let holds = fds
            .flatten()
            .any(|fd| std::fs::read_link(fd.path()).map(|l| l.to_string_lossy() == target).unwrap_or(false));
        if holds {
            let name = std::fs::read_to_string(entry.path().join("comm"))
                .map(|s| s.trim().to_string())
                .unwrap_or_else(|_| "unknown".into());
            found.push(format!("{name} (pid {pid})"));
        }
    }
    if found.is_empty() {
        None
    } else {
        Some(found.join(", "))
    }
}

#[cfg(not(target_os = "linux"))]
pub fn who_holds(_bus: u8, _address: u8) -> Option<String> {
    None
}

/// True when the holder is the desktop's automatic camera mounting (GNOME gvfs).
pub fn is_desktop_service(holder: &str) -> bool {
    holder.contains("gvfs")
}

/// True when the app runs inside a Flatpak sandbox. There it cannot see the
/// desktop's programs, and reaches them through `flatpak-spawn --host`.
pub fn in_flatpak() -> bool {
    std::path::Path::new("/.flatpak-info").exists()
}

/// What to say holds the camera when the sandbox hides who it is: on Linux
/// desktops that is nearly always the file manager's camera service.
pub const PROBABLY_DESKTOP_SERVICE: &str = "the desktop's camera service (gvfs, probably)";

/// A command for a program on the desktop itself, through the Flatpak
/// sandbox's door when the app runs in one.
#[cfg(target_os = "linux")]
fn host_command(program: &str) -> std::process::Command {
    if in_flatpak() {
        let mut c = std::process::Command::new("flatpak-spawn");
        c.args(["--host", program]);
        c
    } else {
        std::process::Command::new(program)
    }
}

/// Stops the desktop's camera mounting until the next login, so the camera is free.
/// Only does anything on Linux desktops that use gvfs.
pub fn release_from_desktop_service() -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        let stop = host_command("systemctl")
            .args([
                "--user",
                "stop",
                "gvfs-gphoto2-volume-monitor.service",
                "gvfs-mtp-volume-monitor.service",
            ])
            .status();
        let _ = host_command("pkill").arg("gvfsd-gphoto2").status();
        let _ = host_command("pkill").arg("gvfsd-mtp").status();
        match stop {
            Ok(_) => Ok(()),
            Err(e) => Err(format!("Could not stop the desktop camera service: {e}")),
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        Err("Not available on this system.".into())
    }
}
