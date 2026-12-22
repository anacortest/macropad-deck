// The same closed schema is used when recording events and importing logs
// into an archive. Never serialize free-form IPC or process output here.
use crate::default_path;
use serde::{Deserialize, Serialize};
#[cfg(unix)]
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::{
    fs::{self, DirBuilder, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    Off,
    Error,
    Warn,
    #[default]
    Info,
    Debug,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Event {
    Started,
    Stopped,
    ConfigLoad,
    Reload,
    ClientRequest,
    BridgeConnected,
    BridgeDisconnected,
    Focus,
    Navigation,
    PinEdit,
    Subscribe,
    Action,
    Ui(UiEvent),
}
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiEvent {
    Connected,
    GridEnter,
    GridExit,
    Button,
    Confirmation,
    BindingConflict,
    RenderFailed,
    WindowCommandFailed,
}
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    SelectProfile,
    Exec,
    Shortcut,
    LaunchApp,
    StackOp,
    ModifierToggle,
    Sequence,
    Gesture,
    WmCommand,
}
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Failure {
    ConfirmationRequired,
    Busy,
    NotVisible,
    Backend,
    Config,
    InvalidRequest,
    Dispatch,
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Record {
    pub timestamp_ms: u64,
    pub level: Level,
    pub event: Event,
    pub mock: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action: Option<Action>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failure: Option<Failure>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Health {
    pub mock: bool,
    pub instances: usize,
    pub bridge_connected: bool,
    pub config_valid: bool,
    pub log_level: Level,
    pub log_write_failed: bool,
}
pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}
pub fn log_dir() -> PathBuf {
    default_path("XDG_STATE_HOME", "~/.local/state", "logs")
}
pub fn private_dir(path: &Path) -> io::Result<()> {
    let mut builder = DirBuilder::new();
    #[cfg(unix)]
    builder.mode(0o700);
    builder.recursive(true).create(path)
}
pub const GENERATIONS: usize = 4;
pub const LIMIT: u64 = 1024 * 1024;
pub fn log_file(dir: &Path, n: usize) -> PathBuf {
    if n == 0 {
        dir.join("events.jsonl")
    } else {
        dir.join(format!("events.jsonl.{n}"))
    }
}
pub struct Logger {
    pub level: Level,
    pub failed: bool,
    mock: bool,
    dir: PathBuf,
}
impl Logger {
    pub fn new(level: Level, mock: bool) -> Self {
        Self {
            level,
            failed: false,
            mock,
            dir: log_dir(),
        }
    }
    pub fn event(&mut self, level: Level, event: Event, failure: Option<Failure>) {
        self.record(level, event, None, failure, None)
    }
    pub fn record(
        &mut self,
        level: Level,
        event: Event,
        action: Option<Action>,
        failure: Option<Failure>,
        duration_ms: Option<u64>,
    ) {
        if level > self.level {
            return;
        }
        let entry = Record {
            timestamp_ms: now_ms(),
            level,
            event,
            mock: self.mock,
            action,
            failure,
            duration_ms,
        };
        let failed = self.append(&entry).is_err();
        if failed && !self.failed {
            eprintln!("Macro Deck: cannot write diagnostic log")
        }
        self.failed = failed;
    }
    fn append(&self, record: &Record) -> io::Result<()> {
        private_dir(&self.dir)?;
        let path = log_file(&self.dir, 0);
        let mut bytes = serde_json::to_vec(record)?;
        bytes.push(b'\n');
        if let Ok(meta) = fs::symlink_metadata(&path) {
            if !meta.is_file() {
                return Err(io::Error::other("invalid log file"));
            }
            if meta.len() + bytes.len() as u64 > LIMIT {
                for i in (1..GENERATIONS).rev() {
                    match fs::rename(log_file(&self.dir, i - 1), log_file(&self.dir, i)) {
                        Err(e) if e.kind() == io::ErrorKind::NotFound => (),
                        r => r?,
                    }
                }
            }
        }
        let mut options = OpenOptions::new();
        #[cfg(unix)]
        options.mode(0o600);
        options
            .append(true)
            .create(true)
            .open(path)?
            .write_all(&bytes)
    }
}
