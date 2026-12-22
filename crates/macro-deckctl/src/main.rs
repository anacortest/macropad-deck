mod diagnostics;
use macro_deck_core::{Deck, R, expand, read};
use macro_deck_protocol::socket;
use serde_json::{Value as V, json};
use std::{
    io::{BufRead, BufReader, Write},
    os::unix::net::UnixStream,
};
const HELP: &str =
    "macro-deckctl inspect-window | select-profile INSTANCE PROFILE|@auto | import-profile FILE [--approve] | export-profile ROOT FILE
restore-profile ROOT|@all [--approve] | doctor | logs | report-bug | validate FILE | status | audit | reload-config | mock-focus APP [TITLE]
state INSTANCE | watch INSTANCE | trigger-slot INSTANCE NUMBER [--confirmed]
trigger-button INSTANCE ID [--confirmed] | stack-op INSTANCE OP [PANEL]
set-pin INSTANCE true|false | pin-item JSON | unpin-item ID | reorder-pinned SCOPE ID...";
fn main() -> R<()> {
    let a: Vec<_> = std::env::args().skip(1).collect();
    let get = |i: usize| a.get(i).ok_or_else(|| HELP.to_string());
    let mut cmd = get(0)?.replace('-', "_");
    if cmd == "__help" {
        println!("{HELP}");
        return Ok(());
    }
    if matches!(cmd.as_str(), "doctor" | "logs" | "report_bug") {
        return diagnostics::run(&cmd);
    }
    if matches!(
        cmd.as_str(),
        "import_profile" | "export_profile" | "restore_profile"
    ) {
        let status = std::process::Command::new("/usr/bin/python3")
            .args([
                "-I",
                "-c",
                include_str!("../../../frontends/gnome/profiles.py"),
                &cmd,
            ])
            .args(&a[1..])
            .status()
            .map_err(|e| e.to_string())?;
        std::process::exit(status.code().unwrap_or(1))
    }
    if cmd == "validate" {
        Deck::load(read(&expand(get(1)?))?, None)?;
        println!("valid");
        return Ok(());
    }
    if cmd == "watch" {
        cmd = "subscribe".into()
    }
    let mut q = json!({"id":1,"cmd":cmd});
    match cmd.as_str() {
        "inspect_window" | "status" | "audit" | "reload_config" => {}
        "mock_focus" => {
            q["app_id"] = json!(get(1)?);
            q["title"] = json!(a.get(2))
        }
        "pin_item" => q["item"] = serde_json::from_str(get(1)?).map_err(|e| e.to_string())?,
        "unpin_item" => q["item_id"] = json!(get(1)?),
        "reorder_pinned" => {
            q["scope"] = json!(get(1)?);
            q["ordered_ids"] = json!(a[2..])
        }
        _ => {
            q["instance_id"] = json!(get(1)?);
            match cmd.as_str() {
                "select_profile" => q["profile"] = json!(get(2)?),
                "state" | "subscribe" => {}
                "set_pin" => {
                    q["pinned"] = json!(
                        get(2)?
                            .parse::<bool>()
                            .map_err(|_| "expected true or false")?
                    )
                }
                "stack_op" => {
                    q["op"] = json!(get(2)?);
                    q["panel"] = json!(a.get(3))
                }
                "trigger_slot" | "trigger_button" => {
                    if cmd == "trigger_slot" {
                        q["slot"] = json!(
                            get(2)?
                                .parse::<usize>()
                                .map_err(|_| "expected slot number")?
                        )
                    } else {
                        q["button_id"] = json!(get(2)?)
                    }
                    q["confirmed"] = json!(a.get(3).is_some_and(|s| s == "--confirmed"));
                }
                _ => return Err(HELP.into()),
            }
        }
    }
    let mut stream = UnixStream::connect(socket()?).map_err(|e| format!("macro-deckd: {e}"))?;
    writeln!(stream, "{q}").map_err(|e| e.to_string())?;
    for line in BufReader::new(stream).lines() {
        let msg: V =
            serde_json::from_str(&line.map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        if let Some(e) = msg["error"]["message"].as_str() {
            return Err(e.into());
        }
        if cmd != "subscribe" {
            println!("{}", msg["result"]);
            return Ok(());
        }
        if msg["event"] == "state_update" {
            println!("{msg}")
        }
    }
    Err("daemon disconnected".into())
}
