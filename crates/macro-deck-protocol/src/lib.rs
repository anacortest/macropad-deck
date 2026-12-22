use serde_json::{Value, json};
use std::{env, path::PathBuf};
pub fn socket() -> Result<PathBuf, String> {
    let dir = env::var_os("XDG_RUNTIME_DIR").ok_or("XDG_RUNTIME_DIR is unset")?;
    Ok(PathBuf::from(dir).join("macro-deck.sock"))
}
pub fn reply(id: &Value, r: Result<Value, String>) -> Value {
    match r {
        Ok(v) => json!({"id":id,"result":v}),
        Err(e) => json!({"id":id,"error":{"message":e}}),
    }
}
pub const LIMIT: usize = 1024 * 1024;
