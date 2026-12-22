use super::Shared;
use macro_deck_core::{R, environment};
use serde_json::{Value as V, json};
use std::time::Duration;
use tokio::{
    io::{AsyncBufReadExt, BufReader},
    net::UnixStream,
    process::Command,
    time::{sleep, timeout},
};

pub fn prepare(mut cfg: V) -> V {
    if cfg["panels"]["hyprland_root"].is_null()
        && cfg["panels"].is_object()
        && (cfg.get("profiles").is_none() || cfg["profiles"].is_object())
    {
        cfg["panels"]["hyprland_root"] =
            serde_json::from_str(include_str!("../../../config/hyprland.json")).unwrap();
        cfg["profiles"]["hyprland_root"] = json!({"icon":"view-grid-symbolic"});
    }
    cfg
}
async fn ctl(args: &[&str]) -> R<Vec<u8>> {
    let output = timeout(
        Duration::from_secs(2),
        Command::new("hyprctl")
            .args(args)
            .kill_on_drop(true)
            .output(),
    )
    .await
    .map_err(|_| "hyprctl timeout")?
    .map_err(|e| format!("hyprctl: {e}"))?;
    if !output.status.success() {
        return Err("hyprctl failed".into());
    }
    Ok(output.stdout)
}
pub async fn dispatch(a: &V) -> R<V> {
    // Only fixed dispatcher expressions and bounded integers cross the IPC boundary.
    let command = match a["cmd"].as_str() {
        Some("switch_apps") => "hl.dsp.window.cycle_next()".into(),
        Some("toggle_floating") => r#"hl.dsp.window.float({ action = "toggle" })"#.into(),
        Some("fullscreen") => "hl.dsp.window.fullscreen({})".into(),
        Some("focus_workspace") => {
            let n = a["value"]
                .as_u64()
                .filter(|n| (1..=999).contains(n))
                .ok_or("invalid workspace")?;
            format!(r#"hl.dsp.focus({{ workspace = "{n}" }})"#)
        }
        _ => return Err("Unsupported Hyprland command".into()),
    };
    let reply = ctl(&["dispatch", &command]).await?;
    if reply.trim_ascii() != b"ok" {
        return Err("Hyprland rejected dispatcher (requires 0.57+ Lua)".into());
    }
    Ok(json!("ok"))
}
async fn monitors() -> R<Vec<V>> {
    serde_json::from_slice(&ctl(&["-j", "monitors"]).await?)
        .map_err(|_| "invalid Hyprland monitors".to_string())
}
async fn refresh(shared: &Shared, outputs: &[V]) -> R<()> {
    let win: V = serde_json::from_slice(&ctl(&["-j", "activewindow"]).await?)
        .map_err(|_| "invalid hyprctl response")?;
    if !win.is_object() {
        return Err("invalid active window".into());
    }
    let output = outputs
        .iter()
        .find(|m| m["id"] == win["monitor"])
        .or_else(|| outputs.iter().find(|m| m["focused"] == true))
        .and_then(|m| m["name"].as_str());
    let mut state = shared.lock().unwrap();
    state.deck.focus(&json!({"app_id":win["class"].as_str().filter(|s|!s.is_empty()).or(win["initialClass"].as_str()),
        "title":win["title"],"output":output}))?;
    state.changed();
    Ok(())
}
async fn listen(shared: &Shared) -> R<()> {
    let stream = UnixStream::connect(environment::events()?)
        .await
        .map_err(|_| "socket2 unavailable")?;
    let mut lines = BufReader::new(stream).lines();
    let mut outputs = monitors().await?;
    refresh(shared, &outputs).await?;
    while let Some(line) = lines.next_line().await.map_err(|_| "socket2 read failed")? {
        match line.split_once(">>").map(|pair| pair.0) {
            Some("focusedmon" | "monitoradded" | "monitorremoved") => outputs = monitors().await?,
            Some("activewindow" | "windowtitle" | "workspace") => {}
            _ => continue,
        }
        refresh(shared, &outputs).await?;
    }
    Err("socket2 disconnected".into())
}
pub async fn track(shared: Shared) {
    loop {
        if let Err(message) = listen(&shared).await {
            eprintln!("Hyprland: {message}. Retrying in two seconds.");
        }
        sleep(Duration::from_secs(2)).await;
    }
}
