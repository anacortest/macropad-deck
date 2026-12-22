use macro_deck_core::{
    R, default_path,
    diagnostics::{GENERATIONS, Health, LIMIT, Record, log_dir, log_file, now_ms, private_dir},
    expand,
};
use macro_deck_protocol::socket;
use serde_json::{Value as V, json};
use std::{
    env,
    fs::{self, OpenOptions},
    io::{self, BufRead, BufReader, Read, Write},
    os::unix::{
        fs::{FileTypeExt, OpenOptionsExt, PermissionsExt},
        net::{UnixDatagram, UnixStream},
    },
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

use macro_deck_core::environment::{self, executable};
fn probe(path: &Path) -> io::Result<Health> {
    let mut stream = UnixStream::connect(path)?;
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    stream.set_write_timeout(Some(Duration::from_secs(2)))?;
    writeln!(stream, "{}", json!({"cmd":"diagnostics","id":1}))?;
    let mut line = String::new();
    BufReader::new(stream.take(8192)).read_line(&mut line)?;
    let msg: V = serde_json::from_str(&line)?;
    Ok(serde_json::from_value(msg["result"].clone())?)
}
fn doctor() -> V {
    let path = socket().ok();
    let mode = path
        .as_ref()
        .and_then(|p| fs::symlink_metadata(p).ok())
        .filter(|m| m.file_type().is_socket())
        .map(|m| format!("{:04o}", m.permissions().mode() & 0o777));
    let health = path.as_ref().and_then(|p| probe(p).ok());
    let runtime = env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from);
    let input = env::var_os("YDOTOOL_SOCKET")
        .map(PathBuf::from)
        .or_else(|| runtime.as_ref().map(|d| d.join(".ydotool_socket")));
    let reachable =
        input.is_some_and(|p| UnixDatagram::unbound().and_then(|s| s.connect(p)).is_ok());
    let installed = env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| expand("~/.local/share"))
        .join("gnome-shell/extensions/macro-deck@local/metadata.json")
        .is_file();
    let mut advice = Vec::new();
    if health.is_none() {
        advice.push("Start macro-deckd with --mock and check XDG_RUNTIME_DIR.")
    }
    if mode.as_deref().is_some_and(|m| m != "0600") {
        advice.push("Check daemon socket permissions. Expected 0600.")
    }
    if let Some(h) = &health {
        if !h.config_valid {
            advice.push("Configuration reload failed. Run macro-deckctl validate FILE.")
        }
        if h.log_write_failed {
            advice.push("Check free space and write permissions under XDG_STATE_HOME.")
        }
        if !h.bridge_connected && environment::desktop() == "gnome" {
            advice.push("For the GNOME sidebar, install and enable macro-deck@local.")
        }
    }
    if !reachable || !executable("ydotool") {
        advice.push("For real shortcuts check ydotool, ydotoold and YDOTOOL_SOCKET.")
    }
    if !executable("gtk-launch") {
        advice.push("Install gtk-launch for desktop launchers.")
    }
    if !executable("tar") || !executable("gzip") {
        advice.push("Install tar and gzip for report-bug.")
    }
    json!({
        "desktop":environment::desktop(),"startup_errors":environment::check(false),
        "version":env!("CARGO_PKG_VERSION"),"architecture":env::consts::ARCH,
        "timestamp_ms":now_ms(),"wayland":env::var_os("WAYLAND_DISPLAY").is_some(),
        "runtime_directory":runtime.is_some_and(|p|p.is_dir()),
        "daemon_reachable":health.is_some(),"socket_mode":mode,"daemon":health,
        "gnome_user_extension_installed":installed,"ydotool_socket_reachable":reachable,
        "dependencies":{"ydotool":executable("ydotool"),"gtk-launch":executable("gtk-launch"),
            "gnome-shell":executable("gnome-shell"),"gnome-extensions":executable("gnome-extensions"),
            "hyprctl":executable("hyprctl"),"quickshell":executable("qs") || executable("quickshell"),
            "python3":executable("/usr/bin/python3"),"tar":executable("tar"),"gzip":executable("gzip")},
        "suggestions":advice
    })
}
// Re-parse and re-serialize records, never copy raw logs or an IPC snapshot.
fn collect(dir: &Path) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    for index in (0..GENERATIONS).rev() {
        let path = log_file(dir, index);
        match fs::symlink_metadata(&path) {
            Ok(m) if m.is_file() && m.len() <= LIMIT => (),
            Ok(_) => continue,
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e),
        }
        let file = fs::File::open(path)?;
        for line in BufReader::new(file.take(LIMIT)).split(b'\n') {
            if let Ok(entry) = serde_json::from_slice::<Record>(&line?) {
                serde_json::to_writer(&mut bytes, &entry)?;
                bytes.push(b'\n');
            }
        }
    }
    Ok(bytes)
}
fn report(data: &V) -> io::Result<PathBuf> {
    let root = default_path("XDG_STATE_HOME", "~/.local/state", "reports");
    private_dir(&root)?;
    let name = format!("macro-deck-{}-{}", now_ms(), std::process::id());
    let dir = root.join(&name);
    let archive = root.join(format!("{name}.tar.gz"));
    let file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(&archive)?;
    let result = (|| -> io::Result<()> {
        use std::os::unix::fs::DirBuilderExt;
        fs::DirBuilder::new().mode(0o700).create(&dir)?;
        let packed = (|| -> io::Result<()> {
            fs::write(dir.join("doctor.json"), serde_json::to_vec_pretty(data)?)?;
            fs::write(dir.join("events.jsonl"), collect(&log_dir())?)?;
            fs::write(
                dir.join("BUG.md"),
                include_str!("../../../config/bug-template.md"),
            )?;
            let status = Command::new("tar")
                .env_remove("TAR_OPTIONS")
                .env_remove("GZIP")
                .current_dir(&dir)
                .args([
                    "--owner=0",
                    "--group=0",
                    "--numeric-owner",
                    "-czf",
                    "-",
                    "doctor.json",
                    "events.jsonl",
                    "BUG.md",
                ])
                .stdout(file)
                .status()?;
            if !status.success() {
                return Err(io::Error::other("tar failed"));
            }
            Ok(())
        })();
        fs::remove_dir_all(&dir)?;
        packed
    })();
    if let Err(e) = result {
        let _ = fs::remove_file(archive);
        return Err(e);
    }
    Ok(archive)
}
pub fn run(cmd: &str) -> R<()> {
    if cmd == "logs" {
        let bytes = collect(&log_dir()).map_err(|e| e.to_string())?;
        return io::stdout().write_all(&bytes).map_err(|e| e.to_string());
    }
    let data = doctor();
    if cmd == "doctor" {
        println!("{}", serde_json::to_string_pretty(&data).unwrap())
    } else {
        println!(
            "{}",
            report(&data)
                .map_err(|e| format!("cannot create report: {e}"))?
                .display()
        )
    }
    Ok(())
}
