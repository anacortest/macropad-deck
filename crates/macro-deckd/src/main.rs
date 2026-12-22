mod actions;
mod gnome;
mod hyprland;
use macro_deck_core::diagnostics::{Event, Failure, Health, Level, Logger, UiEvent};
use macro_deck_core::environment;
use macro_deck_core::{Deck, R, default_path, expand, field, read};
use macro_deck_protocol::{LIMIT, reply, socket};
use serde_json::{Value as V, json};
use std::{
    collections::{HashSet, VecDeque},
    fs,
    os::unix::fs::{FileTypeExt, PermissionsExt},
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::{UnixListener, UnixStream, unix::OwnedWriteHalf},
    sync::watch,
};
fn prepare(cfg: V, desktop: &str) -> V {
    if desktop == "hyprland" {
        hyprland::prepare(cfg)
    } else {
        cfg
    }
}
struct State {
    desktop: &'static str,
    deck: Deck,
    logger: Logger,
    config_valid: bool,
    path: PathBuf,
    events: VecDeque<V>,
    updates: watch::Sender<u64>,
    bridge: Option<gnome::Bridge>,
    mock: bool,
    busy: HashSet<String>,
}
type Shared = Arc<Mutex<State>>;
impl State {
    fn changed(&self) {
        self.updates.send_modify(|x| *x = x.wrapping_add(1))
    }
    fn reload(&mut self) -> R<V> {
        let next = read(&self.path)
            .and_then(|cfg| Deck::load(prepare(cfg, self.desktop), Some(&self.deck)));
        self.config_valid = next.is_ok();
        if next.is_err() {
            self.logger
                .event(Level::Error, Event::Reload, Some(Failure::Config));
        }
        self.deck = next?;
        self.logger.level = self.deck.log_level();
        self.logger.event(Level::Info, Event::Reload, None);
        self.changed();
        Ok(json!("reloaded"))
    }
    fn save(&mut self, cfg: V) -> R<V> {
        use std::{io::Write, os::unix::fs::OpenOptionsExt};
        let next = Deck::load(prepare(cfg, self.desktop), Some(&self.deck))?;
        let path = fs::canonicalize(&self.path).map_err(|e| e.to_string())?;
        let tmp = path.with_extension(format!("new-{}", std::process::id()));
        let file = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .open(&tmp)
            .map_err(|e| e.to_string())?;
        let write = || -> R<()> {
            writeln!(&file, "{:#}", next.config()).map_err(|e| e.to_string())?;
            file.sync_all().map_err(|e| e.to_string())?;
            if prepare(read(&path)?, self.desktop) != *self.deck.config() {
                return Err("Configuration changed on disk. Reload before saving.".into());
            }
            fs::rename(&tmp, path).map_err(|e| e.to_string())
        };
        if let Err(e) = write() {
            let _ = fs::remove_file(tmp);
            return Err(e);
        }
        self.deck = next;
        self.config_valid = true;
        self.logger.level = self.deck.log_level();
        self.changed();
        Ok(json!("saved"))
    }
    fn handle(&mut self, q: &V) -> R<V> {
        let id = || field(q, "instance_id");
        match field(q, "cmd")? {
            "control_path" => {
                return Ok(json!(
                    std::env::current_exe()
                        .map_err(|e| e.to_string())?
                        .with_file_name("macro-deckctl")
                ));
            }
            "inspect_window" => return Ok(self.deck.inspect()),
            "defaults" => {
                return Ok(prepare(
                    serde_json::from_str(include_str!("../../../config/example.json")).unwrap(),
                    self.desktop,
                ));
            }
            "get_config" => return Ok(self.deck.config().clone()),
            "save_config" => {
                if q["base"] != *self.deck.config() {
                    return Err("Stale settings. Reload before saving.".into());
                }
                return self.save(q["config"].clone());
            }
            "appearance" => {
                let mut cfg = self.deck.config().clone();
                for k in ["view_mode", "show_icons"] {
                    if let Some(v) = q.get(k) {
                        cfg["globals"][k] = v.clone()
                    }
                }
                if q.get("output_policy").is_some() || q.get("fullscreen").is_some() {
                    let instance = id()?;
                    let target = cfg["instances"]
                        .as_array_mut()
                        .unwrap()
                        .iter_mut()
                        .find(|i| i["id"] == instance)
                        .ok_or("unknown instance")?;
                    if let Some(policy) = q.get("output_policy") {
                        target["output_policy"] = policy.clone();
                    }
                    if let Some(full) = q.get("fullscreen") {
                        target["placement"]["fullscreen"] = full.clone();
                    }
                }
                return self.save(cfg);
            }
            "select_profile" => self.deck.select(id()?, field(q, "profile")?)?,
            "diagnostics" => {
                return Ok(json!(Health {
                    mock: self.mock,
                    instances: self.deck.ids().len(),
                    config_valid: self.config_valid,
                    bridge_connected: self.bridge.as_ref().is_some_and(|b| !b.is_closed()),
                    log_level: self.logger.level,
                    log_write_failed: self.logger.failed,
                }));
            }
            "ui_event" => {
                let event: UiEvent =
                    serde_json::from_value(q["event"].clone()).map_err(|_| "invalid UI event")?;
                let level = match event {
                    UiEvent::RenderFailed | UiEvent::WindowCommandFailed => Level::Error,
                    UiEvent::BindingConflict => Level::Warn,
                    UiEvent::Connected => Level::Info,
                    _ => Level::Debug,
                };
                self.logger.event(level, Event::Ui(event), None);
                return Ok(json!("ok"));
            }
            "status" => {
                return Ok(
                    json!({"desktop":self.desktop,"instances":self.deck.ids(),"primary":self.deck.primary_id(),"mock":self.mock}),
                );
            }
            "subscribe" | "state" => return self.deck.snapshot(id()?),
            "audit" => return Ok(json!(self.events)),
            "reload_config" => return self.reload(),
            "mock_focus" | "focus_window" => self.deck.focus(q)?,
            "stack_op" => self.deck.navigate(id()?, q)?,
            "set_pin" => self.deck.lock(id()?, q)?,
            "pin_item" | "unpin_item" | "reorder_pinned" => self.deck.edit(q)?,
            _ => return Err("unknown command".into()),
        }
        let event = match q["cmd"].as_str() {
            Some("mock_focus" | "focus_window") => Event::Focus,
            Some("stack_op" | "set_pin") => Event::Navigation,
            _ => Event::PinEdit,
        };
        self.logger.event(Level::Debug, event, None);
        self.changed();
        Ok(json!("ok"))
    }
}
async fn run_action(shared: &Shared, id: &str, a: &V) -> R<V> {
    let kind = field(a, "type")?;
    if kind == "sequence" {
        let delay = Duration::from_millis(a["delay_ms"].as_u64().unwrap_or(0));
        let mut results = Vec::new();
        for (i, step) in macro_deck_core::list(&a["actions"]).iter().enumerate() {
            if i > 0 && !delay.is_zero() {
                tokio::time::sleep(delay).await;
            }
            let result = Box::pin(run_action(shared, id, step))
                .await
                .map_err(|e| format!("sequence step {}: {e}", i + 1))?;
            results.push(result);
        }
        return Ok(json!({"steps":results}));
    }
    let (mock, modifiers) = {
        let mut s = shared.lock().unwrap();
        if kind == "select_profile" {
            s.deck.select(id, field(a, "profile")?)?;
            s.changed();
            return Ok(json!("ok"));
        }
        if kind == "modifier_toggle" {
            s.deck.toggle_modifier(id, a)?;
            s.changed();
            return Ok(json!("ok"));
        }
        let modifiers = s.deck.take_modifiers(id)?;
        if !modifiers.is_empty() {
            s.changed()
        }
        if kind == "stack_op" {
            s.deck.navigate(id, a)?;
            s.changed();
            return Ok(json!("ok"));
        }
        (s.mock, modifiers)
    };
    if kind == "wm_command" {
        if mock {
            return Ok(json!({"simulated":true,"action":a}));
        }
        if shared.lock().unwrap().desktop == "hyprland" {
            return hyprland::dispatch(a).await;
        }
        let bridge = shared
            .lock()
            .unwrap()
            .bridge
            .clone()
            .ok_or("GNOME bridge unavailable")?;
        return gnome::dispatch(&bridge, a).await;
    }
    actions::dispatch(a, mock, &modifiers).await
}
async fn request(shared: &Shared, q: &V) -> R<V> {
    if !matches!(q["cmd"].as_str(), Some("trigger_button" | "trigger_slot")) {
        return shared.lock().unwrap().handle(q);
    }
    let id = field(q, "instance_id")?;
    let (a, target, token) = {
        let mut s = shared.lock().unwrap();
        if s.busy.contains(id) {
            return Err("instance already executing an action".into());
        }
        let (a, token, collapsed) = s.deck.trigger(id, q)?;
        if collapsed {
            s.changed();
        }
        let target = s.deck.snapshot(id)?["active_window"]["app_id"].clone();
        s.busy.insert(id.to_owned());
        (a, target, token)
    };
    let started = std::time::Instant::now();
    let result = run_action(shared, id, &a).await;
    let mut s = shared.lock().unwrap();
    s.busy.remove(id);
    if result.is_ok() && s.deck.finish_trigger(id, token) {
        s.changed()
    }
    let failure = result.as_ref().err().map(|message| {
        if message.contains("ydotool")
            || message.contains("GNOME bridge")
            || message.contains("gtk-launch")
        {
            Failure::Backend
        } else {
            Failure::Dispatch
        }
    });
    s.logger.record(
        if failure.is_some() {
            Level::Error
        } else {
            Level::Info
        },
        Event::Action,
        serde_json::from_value(a["type"].clone()).ok(),
        failure,
        Some(started.elapsed().as_millis() as u64),
    );
    s.events.push_front(json!({"timestamp":SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis(),"instance_id":id,"action":a["type"],"target_app":target,"result":result}));
    let limit = s.deck.audit_limit();
    s.events.truncate(limit);
    result
}
async fn send(w: &mut OwnedWriteHalf, msg: V) -> std::io::Result<()> {
    w.write_all(format!("{msg}\n").as_bytes()).await
}
async fn client(stream: UnixStream, s: Shared) -> std::io::Result<()> {
    let (r, mut w) = stream.into_split();
    let mut reader = BufReader::new(r);
    let mut updates = s.lock().unwrap().updates.subscribe();
    let mut subscribed = None::<String>;
    let mut buf = vec![];
    loop {
        let mut limited = (&mut reader).take((LIMIT + 1 - buf.len()) as u64);
        tokio::select! {
            n = limited.read_until(b'\n', &mut buf) => {
                if n? == 0 || buf.len() > LIMIT { return Ok(()) }
                let parsed = serde_json::from_slice::<V>(&buf);
                buf.clear();
                let q = match parsed {
                    Ok(v) => v,
                    Err(e) => {
                        send(&mut w, reply(&V::Null, Err(e.to_string()))).await?;
                        continue;
                    }
                };
                if q["cmd"]=="gnome_bridge" {
                    s.lock().unwrap().logger.event(Level::Info,Event::BridgeConnected,None);
                    let result=gnome::serve(&s,reader,w,&q["id"]).await;
                    s.lock().unwrap().logger.event(Level::Info,Event::BridgeDisconnected,None);
                    return result;
                }
                let result=request(&s,&q).await;
                if let Err(error)=&result {
                    let failure=match error.as_str(){
                        "confirmation required"=>Some(Failure::ConfirmationRequired),
                        "instance already executing an action"=>Some(Failure::Busy),
                        "button not visible"=>Some(Failure::NotVisible),
                        _ if matches!(q["cmd"].as_str(),Some("reload_config"|"trigger_slot"|"trigger_button"))=>None,
                        _=>Some(Failure::InvalidRequest)
                    };
                    if failure.is_some(){s.lock().unwrap().logger.event(Level::Warn,Event::ClientRequest,failure)}
                }
                match result {
                    Ok(snapshot) if q["cmd"] == "subscribe" => {
                        s.lock().unwrap().logger.event(Level::Debug,Event::Subscribe,None);
                        subscribed = q["instance_id"].as_str().map(String::from);
                        send(&mut w, reply(&q["id"], Ok(json!("subscribed")))).await?;
                        send(&mut w, snapshot).await?;
                    }
                    result => send(&mut w, reply(&q["id"], result)).await?,
                }
            },
            _ = updates.changed(), if subscribed.is_some() => {
                let snapshot = s.lock().unwrap().deck.snapshot(subscribed.as_ref().unwrap());
                match snapshot {
                    Ok(v) => send(&mut w, v).await?,
                    Err(e) => {
                        send(&mut w, reply(&V::Null, Err(e))).await?;
                        return Ok(());
                    }
                }
            }
        }
    }
}
fn bind(path: &PathBuf) -> R<UnixListener> {
    if let Ok(meta) = fs::symlink_metadata(path) {
        if !meta.file_type().is_socket() {
            return Err("socket path already occupied".into());
        }
        match std::os::unix::net::UnixStream::connect(path) {
            Err(e) if e.kind() == std::io::ErrorKind::ConnectionRefused => {
                fs::remove_file(path).map_err(|e| e.to_string())?
            }
            _ => return Err("daemon already running or socket unavailable".into()),
        }
    }
    // Single-thread runtime, before accepting connections or spawning processes.
    let old = unsafe { libc::umask(0o177) };
    let listener = UnixListener::bind(path);
    unsafe { libc::umask(old) };
    let listener = listener.map_err(|e| e.to_string())?;
    fs::set_permissions(path, fs::Permissions::from_mode(0o600)).map_err(|e| e.to_string())?;
    Ok(listener)
}
#[tokio::main(flavor = "current_thread")]
async fn main() -> R<()> {
    let mut args = std::env::args().skip(1);
    let mut mock = false;
    let mut headless = false;
    let mut check = false;
    let mut install = false;
    let mut path = default_path("XDG_CONFIG_HOME", "~/.config", "config.json");
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--mock" => mock = true,
            "--headless" => headless = true,
            "--check" => check = true,
            "--check-install" => {
                check = true;
                install = true;
            }
            "--config" => path = expand(&args.next().ok_or("missing config path")?),
            _ => return Err("usage: macro-deckd [--mock] [--headless] [--check | --check-install] [--config FILE]".into()),
        }
    }
    let desktop = if headless {
        "headless"
    } else {
        environment::desktop()
    };
    if check || (!mock && !headless) {
        let errors = environment::check(install);
        if !errors.is_empty() {
            eprintln!("Macro Deck startup checks failed ({desktop}):");
            for error in errors {
                eprintln!(" - {error}");
            }
            std::process::exit(2);
        }
        if check {
            println!("{desktop}");
            return Ok(());
        }
    }
    let mut logger = Logger::new(Level::Info, mock);
    let load = || -> R<(Vec<u8>, Deck)> {
        let raw = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let cfg: V = serde_json::from_slice(&raw).map_err(|e| e.to_string())?;
        let deck = Deck::load_for(
            prepare(cfg, desktop),
            None,
            if desktop == "hyprland" {
                "hyprland_root"
            } else {
                "default_root"
            },
        )?;
        Ok((raw, deck))
    };
    let (bytes, deck) = load()
        .inspect_err(|_| logger.event(Level::Error, Event::ConfigLoad, Some(Failure::Config)))?;
    let mut last = Some(bytes);
    let sock = socket()?;
    let listener = bind(&sock)?;
    logger.level = deck.log_level();
    logger.event(Level::Info, Event::Started, None);
    let state = Arc::new(Mutex::new(State {
        desktop,
        deck,
        logger,
        config_valid: true,
        path: path.clone(),
        events: VecDeque::new(),
        mock,
        busy: HashSet::new(),
        updates: watch::channel(0).0,
        bridge: None,
    }));
    if desktop == "hyprland" && !mock {
        tokio::spawn(hyprland::track(state.clone()));
    }
    let mut tick = tokio::time::interval(Duration::from_millis(100));
    let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        .map_err(|e| e.to_string())?;
    loop {
        tokio::select! {
            conn = listener.accept() => {
                let (stream, _) = conn.map_err(|e| e.to_string())?;
                tokio::spawn(client(stream, state.clone()));
            },
            _ = tick.tick() => {
                let bytes=fs::read(&path).ok();
                if bytes != last {
                    last = bytes;
                    if state.lock().unwrap().reload().is_err() {
                        eprintln!("reload rejected; use macro-deckctl validate for details");
                    }
                }
            },
            _ = term.recv() => break,
            _ = tokio::signal::ctrl_c() => break,
        }
    }
    actions::drain_input().await;
    state
        .lock()
        .unwrap()
        .logger
        .event(Level::Info, Event::Stopped, None);
    let _ = fs::remove_file(sock);
    Ok(())
}
