//! Serves the commands over stdin/stdout, one JSON value per line, so the UI can be
//! tried in a browser: `{"cmd": "pick", "args": {...}}`.

use std::io::{BufRead as _, Write as _};

use modan3_proto_tauri::Api;
use serde_json::{Value, json};

fn call(api: &Api, request: &Value) -> Result<Value, String> {
    let args = &request["args"];
    let get = |name: &str| args[name].clone();
    let bad = |e: serde_json::Error| e.to_string();
    match request["cmd"].as_str() {
        Some("mesh") => Ok(json!(api.mesh())),
        // MODAN3_SELF_TEST=1 runs the page's self-test, which reports to stderr.
        Some("self_test") => Ok(json!(std::env::var_os("MODAN3_SELF_TEST").is_some())),
        Some("self_test_save") => Ok(Value::Null),
        Some("self_test_done") => {
            eprintln!(
                "{}\npassed: {}",
                args["report"].as_str().unwrap_or(""),
                args["passed"]
            );
            Ok(Value::Null)
        }
        Some("notice") => Ok(json!(api.notice())),
        Some("scores") => serde_json::to_value(api.scores()?).map_err(bad),
        Some("pick") => Ok(json!(api.pick(
            serde_json::from_value(get("origin")).map_err(bad)?,
            serde_json::from_value(get("direction")).map_err(bad)?,
        ))),
        Some("outline") => serde_json::to_value(api.outline(
            serde_json::from_value(get("points")).map_err(bad)?,
            serde_json::from_value(get("semi")).map_err(bad)?,
            serde_json::from_value(get("harmonics")).map_err(bad)?,
        )?)
        .map_err(bad),
        _ => Err("unknown command".to_owned()),
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let api = Api::open(std::env::args().nth(1).as_deref())?;
    let mut out = std::io::stdout().lock();
    for line in std::io::stdin().lock().lines() {
        let reply = match call(&api, &serde_json::from_str(&line?)?) {
            Ok(v) => json!({ "ok": v }),
            Err(e) => json!({ "err": e }),
        };
        writeln!(out, "{reply}")?;
        out.flush()?;
    }
    Ok(())
}
