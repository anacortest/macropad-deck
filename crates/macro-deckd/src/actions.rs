use macro_deck_core::{R, combo, expand, field, list};
use serde_json::{Value as V, json};
use std::{process::Stdio, time::Duration};
use tokio::{process::Command, sync::Mutex, time::timeout};
static KEYBOARD: Mutex<()> = Mutex::const_new(());
fn command(name: &str) -> Command {
    let mut c = Command::new(name);
    c.stdin(Stdio::null()).stdout(Stdio::null());
    c
}
async fn wait(c: &mut Command, name: &str) -> R<()> {
    let status = c.status().await.map_err(|e| format!("{name}: {e}"))?;
    if !status.success() {
        return Err(format!("{name}: {status}"));
    }
    Ok(())
}
async fn inject(mode: &str, events: Vec<String>) -> R<()> {
    let mut c = command("ydotool");
    c.arg(mode).args(events).kill_on_drop(true);
    timeout(
        Duration::from_secs(3),
        wait(&mut c, "ydotool (check ydotoold and YDOTOOL_SOCKET)"),
    )
    .await
    .map_err(|_| "ydotool timeout")?
}
// Query current key state only. No event stream is read or retained.
fn modifiers_down() -> bool {
    use std::{fs, os::fd::AsRawFd};
    let Ok(entries) = fs::read_dir("/dev/input") else {
        return false;
    };
    entries.flatten().any(|entry| {
        if !entry.file_name().as_encoded_bytes().starts_with(b"event") {
            return false;
        }
        let Ok(device) = fs::File::open(entry.path()) else {
            return false;
        };
        let mut bits = [0u8; 16];
        // Linux EVIOCGKEY(16), covering key codes 0..127.
        let rc = unsafe { libc::ioctl(device.as_raw_fd(), 0x80104518, bits.as_mut_ptr()) };
        rc >= 0
            && [29usize, 42, 54, 56, 97, 100, 125, 126]
                .iter()
                .any(|key| bits[key / 8] & (1 << (key % 8)) != 0)
    })
}
async fn wait_for_release() -> R<()> {
    timeout(Duration::from_secs(2), async {
        while modifiers_down() {
            tokio::time::sleep(Duration::from_millis(15)).await;
        }
    })
    .await
    .map_err(|_| "trigger modifiers still held".to_owned())
}
// Keep each physical press/release pair inside one critical section, even
// when a gesture fails. Logical sticky modifiers never stay physically down.
pub async fn drain_input() {
    drop(KEYBOARD.lock().await);
}
#[derive(Debug, PartialEq)]
struct Stroke {
    codes: Vec<u16>,
    wheel: Option<(i64, i64)>,
}
impl Stroke {
    fn plan(a: &V, modifiers: &[String]) -> R<Self> {
        let mut codes = Vec::new();
        for name in modifiers {
            codes.extend(combo(name)?);
        }
        let wheel = if a["type"] == "gesture" {
            let d = a["delta"].as_i64().unwrap_or(1);
            Some(match field(a, "kind")? {
                "scroll" => (0, d),
                "hscroll" => (d, 0),
                "zoom" => {
                    if !codes.contains(&29) {
                        codes.push(29)
                    }
                    (0, d)
                }
                "swipe_left" => (-d.abs(), 0),
                "swipe_right" => (d.abs(), 0),
                _ => return Err("unsupported gesture".into()),
            })
        } else {
            for code in combo(field(a, "combo")?)? {
                if !codes.contains(&code) {
                    codes.push(code)
                }
            }
            None
        };
        Ok(Self { codes, wheel })
    }
    async fn send(&self) -> R<()> {
        let _guard = KEYBOARD.lock().await;
        wait_for_release().await?;
        let release: Vec<_> = self.codes.iter().rev().map(|n| format!("{n}:0")).collect();
        let mut press: Vec<_> = self.codes.iter().map(|n| format!("{n}:1")).collect();
        let result = if let Some((x, y)) = self.wheel {
            async {
                if !press.is_empty() {
                    inject("key", press).await?;
                }
                inject(
                    "mousemove",
                    vec!["--wheel".into(), "--".into(), x.to_string(), y.to_string()],
                )
                .await
            }
            .await
        } else {
            press.extend(release.clone());
            inject("key", press).await
        };
        if !release.is_empty()
            && (self.wheel.is_some() || result.is_err())
            && let Err(e) = inject("key", release.clone()).await
        {
            let _ = inject("key", release).await;
            return Err(format!("key release failed: {e}"));
        }
        result
    }
}
pub async fn dispatch(a: &V, mock: bool, modifiers: &[String]) -> R<V> {
    let kind = field(a, "type")?;
    if matches!(kind, "shortcut" | "gesture") {
        let stroke = Stroke::plan(a, modifiers)?;
        let steps = if stroke.wheel.is_some() {
            a["steps"].as_u64().unwrap_or(1)
        } else {
            1
        };
        if mock {
            return Ok(
                json!({"simulated":true,"action":a,"codes":stroke.codes,"wheel":stroke.wheel,"steps":steps}),
            );
        }
        for i in 0..steps {
            if i > 0 {
                tokio::time::sleep(Duration::from_millis(
                    a["interval_ms"].as_u64().unwrap_or(15),
                ))
                .await;
            }
            stroke.send().await?;
        }
        return Ok(json!("sent"));
    }
    if !matches!(kind, "launch_app" | "exec") {
        return Err(format!("unsupported action: {kind}"));
    }
    if mock {
        return Ok(json!({"simulated":true,"action":a}));
    }
    let (name, args, detach) = match kind {
        "launch_app" if a["desktop_id"].is_string() => {
            let mut c = command("gtk-launch");
            c.arg(field(a, "desktop_id")?);
            wait(&mut c, "gtk-launch").await?;
            return Ok(json!("launched"));
        }
        "launch_app" => (field(a, "path")?, list(&a["args"]), true),
        _ => (
            a["argv"][0].as_str().unwrap(),
            &list(&a["argv"])[1..],
            a["detach"] == true,
        ),
    };
    let mut c = Command::new(expand(name));
    c.args(args.iter().map(|x| x.as_str().unwrap()))
        .stdin(Stdio::null())
        .stdout(Stdio::null());
    if let Some(dir) = a["cwd"].as_str() {
        c.current_dir(expand(dir));
    }
    if let Some(env) = a["env"].as_object() {
        for (k, v) in env {
            c.env(k, v.as_str().unwrap());
        }
    }
    if detach {
        c.process_group(0);
        let mut child = c
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("{name}: {e}"))?;
        let pid = child.id();
        tokio::spawn(async move {
            let _ = child.wait().await;
        });
        Ok(json!({"pid":pid}))
    } else {
        wait(&mut c, name).await?;
        Ok(json!("completed"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn gesture_axes_and_modifiers() {
        for (kind, wheel) in [
            ("scroll", (0, -2)),
            ("hscroll", (-2, 0)),
            ("swipe_left", (-2, 0)),
            ("swipe_right", (2, 0)),
            ("zoom", (0, -2)),
        ] {
            let a = json!({"type":"gesture","kind":kind,"delta":-2});
            let plan = Stroke::plan(&a, &[]).unwrap();
            assert_eq!(plan.wheel, Some(wheel));
            assert_eq!(plan.codes, if kind == "zoom" { vec![29] } else { vec![] });
            assert_eq!(Stroke::plan(&a, &["Ctrl".into()]).unwrap().codes, vec![29]);
        }
    }
}
