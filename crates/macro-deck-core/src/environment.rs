use crate::R;
use std::{
    env,
    os::unix::{
        fs::PermissionsExt,
        net::{UnixDatagram, UnixStream},
    },
    path::PathBuf,
    process::Command,
};

pub fn executable(name: &str) -> bool {
    env::split_paths(&env::var_os("PATH").unwrap_or_default()).any(|p| {
        p.join(name)
            .metadata()
            .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    })
}
pub fn desktop() -> &'static str {
    let names = env::var("XDG_CURRENT_DESKTOP")
        .unwrap_or_default()
        .to_ascii_lowercase();
    let mut parts = names.split(':');
    if parts.clone().any(|d| d == "hyprland")
        || (names.is_empty() && env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some())
    {
        "hyprland"
    } else if parts.any(|d| d == "gnome") {
        "gnome"
    } else {
        "unsupported"
    }
}
pub fn events() -> R<PathBuf> {
    let sig = env::var("HYPRLAND_INSTANCE_SIGNATURE")
        .map_err(|_| "HYPRLAND_INSTANCE_SIGNATURE is unset")?;
    if sig.is_empty() || sig.contains('/') || sig == "." || sig == ".." {
        return Err("Invalid Hyprland signature".into());
    }
    Ok(
        PathBuf::from(env::var_os("XDG_RUNTIME_DIR").ok_or("XDG_RUNTIME_DIR is unset")?)
            .join("hypr")
            .join(sig)
            .join(".socket2.sock"),
    )
}
fn hyprland_supported() -> bool {
    let Some(info) = Command::new("hyprctl")
        .args(["-j", "version"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| serde_json::from_slice::<serde_json::Value>(&o.stdout).ok())
    else {
        return false;
    };
    let Some(version) = info["version"].as_str() else {
        return false;
    };
    let mut parts = version
        .trim_start_matches('v')
        .split('.')
        .take(2)
        .map(str::parse::<u32>);
    matches!((parts.next(),parts.next()),(Some(Ok(major)),Some(Ok(minor))) if (major,minor)>=(0,57))
}
pub fn check(install: bool) -> Vec<String> {
    let mut errors = vec![];
    let runtime = env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from);
    if !runtime.as_ref().is_some_and(|p| p.is_dir()) {
        errors.push("XDG_RUNTIME_DIR must name the session runtime directory".into());
    }
    if env::var("XDG_SESSION_TYPE").is_ok_and(|s| s != "wayland")
        || !runtime
            .as_ref()
            .zip(env::var_os("WAYLAND_DISPLAY"))
            .is_some_and(|(dir, name)| UnixStream::connect(dir.join(name)).is_ok())
    {
        errors.push("A running Wayland session and reachable WAYLAND_DISPLAY are required".into());
    }
    let mut required = vec!["gtk-launch", "ydotool"];
    match desktop() {
        "gnome" => {
            required.push("gnome-extensions");
            if !Command::new("gnome-shell")
                .arg("--version")
                .output()
                .is_ok_and(|o| {
                    o.status.success()
                        && String::from_utf8_lossy(&o.stdout)
                            .split_whitespace()
                            .any(|v| v.split('.').next() == Some("51"))
                })
            {
                errors.push("GNOME Shell 51 required by macro-deck@local".into());
            }
            if let Ok(output) = Command::new("gnome-extensions")
                .args(["list", "--enabled"])
                .output()
            {
                if !output.status.success() {
                    errors.push("GNOME Shell is unavailable on the session bus".into());
                } else if !install
                    && !String::from_utf8_lossy(&output.stdout)
                        .lines()
                        .any(|id| id == "macro-deck@local")
                {
                    errors.push("Install the extension, log in again and run gnome-extensions enable macro-deck@local".into());
                }
            }
        }
        "hyprland" => {
            required.push("hyprctl");
            let panel = if executable("qs") { "qs" } else { "quickshell" };
            if !Command::new(panel)
                .arg("--version")
                .output()
                .is_ok_and(|o| o.status.success())
            {
                errors.push("Install Quickshell (qs) for the Hyprland panel".into());
            }
            if !events().is_ok_and(|p| UnixStream::connect(p).is_ok()) {
                errors.push("Hyprland socket2 unavailable. Check HYPRLAND_INSTANCE_SIGNATURE and XDG_RUNTIME_DIR".into());
            } else if !hyprland_supported() {
                errors.push(
                    "Hyprland 0.57+ with Lua dispatchers and a working hyprctl connection required"
                        .into(),
                );
            }
        }
        _ => errors
            .push("Unsupported XDG_CURRENT_DESKTOP. Use GNOME 51 or Hyprland on Wayland".into()),
    }
    for name in required {
        if !executable(name) {
            errors.push(format!("Missing executable: {name}"));
        }
    }
    let editor_probe = "import gi
gi.require_version('Gtk','4.0')
gi.require_version('Adw','1')
from gi.repository import Gtk, Adw
assert hasattr(Gtk,'FileDialog') and hasattr(Adw,'AlertDialog')";
    if !Command::new("/usr/bin/python3")
        .args(["-I", "-c", editor_probe])
        .output()
        .is_ok_and(|o| o.status.success())
    {
        errors.push("Editor requires /usr/bin/python3, PyGObject, GTK 4.10+ and libadwaita 1.5+ with introspection data".into());
    }
    let input = env::var_os("YDOTOOL_SOCKET")
        .map(PathBuf::from)
        .or_else(|| runtime.map(|p| p.join(".ydotool_socket")));
    if !input.is_some_and(|p| UnixDatagram::unbound().and_then(|s| s.connect(p)).is_ok()) {
        errors.push(
            "Cannot reach ydotoold. Start it with uinput access and check YDOTOOL_SOCKET".into(),
        );
    }
    errors
}
