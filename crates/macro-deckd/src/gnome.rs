// The bridge has its own connection so a triggering client can wait for
// completion without blocking Shell's responses or focus reports.
use super::{Shared, send};
use macro_deck_core::R;
use macro_deck_protocol::{LIMIT, reply};
use serde_json::{Value as V, json};
use std::time::Duration;
use tokio::{
    io::{self, AsyncBufReadExt, AsyncReadExt, BufReader},
    net::unix::{OwnedReadHalf, OwnedWriteHalf},
    sync::{mpsc, oneshot},
    time::timeout,
};

pub type Bridge = mpsc::Sender<(V, oneshot::Sender<R<V>>)>;
pub async fn dispatch(bridge: &Bridge, action: &V) -> R<V> {
    let (tx, rx) = oneshot::channel();
    bridge
        .try_send((action.clone(), tx))
        .map_err(|_| "GNOME bridge unavailable or busy")?;
    timeout(Duration::from_secs(3), rx)
        .await
        .map_err(|_| "GNOME command timed out")?
        .map_err(|_| "GNOME bridge disconnected")?
}
pub async fn serve(
    s: &Shared,
    mut reader: BufReader<OwnedReadHalf>,
    mut w: OwnedWriteHalf,
    id: &V,
) -> io::Result<()> {
    let (tx, mut requests) = mpsc::channel(8);
    s.lock().unwrap().bridge = Some(tx);
    send(&mut w, reply(id, Ok(json!("connected")))).await?;
    let mut serial = 0u64;
    let mut buf = Vec::new();
    loop {
        let next = tokio::select! {
            next=requests.recv()=>next,
            _=reader.fill_buf()=>return Ok(()),
        };
        let Some((action, response)) = next else {
            return Ok(());
        };
        if response.is_closed() {
            continue;
        }
        serial += 1;
        send(
            &mut w,
            json!({"event":"wm_command","id":serial,"action":action}),
        )
        .await?;
        buf.clear();
        let mut limited = (&mut reader).take(LIMIT as u64);
        let Ok(Ok(n)) = timeout(Duration::from_secs(3), limited.read_until(b'\n', &mut buf)).await
        else {
            return Ok(());
        };
        if n == 0 || buf.last() != Some(&b'\n') {
            return Ok(());
        }
        let msg: V = serde_json::from_slice(&buf)?;
        if msg["id"] != serial {
            return Ok(());
        }
        let result = if let Some(error) = msg["error"].as_str() {
            Err(error.to_owned())
        } else {
            Ok(msg["result"].clone())
        };
        let _ = response.send(result);
    }
}
