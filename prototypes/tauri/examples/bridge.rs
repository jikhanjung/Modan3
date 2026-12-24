//! Serves the commands over stdin and stdout, so the page can be tried in a browser.
//! A request is a line `{"id": 1, "cmd": "pick", "args": {...}}`. A reply is a line with the
//! id and either `ok`, `err` or `bytes`, the number of raw bytes that follow the line.
//! Usage: bridge [mesh.obj]; with MODAN3_SELF_TEST=DIR the page runs its self-test.

use std::io::Write as _;

use modan3_proto_tauri::Api;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

enum Reply {
    Json(Value),
    Bytes(Vec<u8>),
}

fn call(api: &Api, request: &Value) -> Result<Reply, String> {
    let args = &request["args"];
    let text = |name: &str| args[name].as_str().unwrap_or("").to_owned();
    let bad = |e: serde_json::Error| e.to_string();
    fn get<T: DeserializeOwned>(args: &Value, name: &str) -> Result<T, String> {
        serde_json::from_value(args[name].clone()).map_err(|e| format!("{name}: {e}"))
    }
    let test = std::env::var_os("MODAN3_SELF_TEST");
    let value = match request["cmd"].as_str() {
        Some("overview") => serde_json::to_value(api.overview()).map_err(bad)?,
        Some("derive") => serde_json::to_value(api.derive(get(args, "draft")?)?).map_err(bad)?,
        Some("plot") => serde_json::to_value(api.plot(get(args, "request")?)?).map_err(bad)?,
        Some("shape") => serde_json::to_value(api.shape(get(args, "request")?)?).map_err(bad)?,
        Some("pick") => json!(api.pick(
            get(args, "scan")?,
            get(args, "origin")?,
            get(args, "direction")?
        )),
        Some("mesh") => return api.mesh(get(args, "scan")?).map(Reply::Bytes),
        Some("picture") => {
            let size = get(args, "size")?;
            let picture = api.picture(
                get(args, "photo")?,
                get(args, "factor")?,
                size,
                get(args, "cut")?,
            );
            return picture.map(Reply::Bytes);
        }
        Some("self_test") => json!(test.is_some()),
        Some("self_test_save") => {
            let dir = std::path::PathBuf::from(test.ok_or("not a self-test")?);
            let bytes: Vec<u8> = get(args, "bytes")?;
            let file = dir.join(format!("tauri-{}.png", text("name")));
            std::fs::write(file, bytes).map_err(|e| e.to_string())?;
            Value::Null
        }
        Some("self_test_done") => {
            eprintln!("{}\npassed: {}", text("report"), args["passed"]);
            Value::Null
        }
        _ => return Err("unknown command".to_owned()),
    };
    Ok(Reply::Json(value))
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let api = Api::open(std::env::args().nth(1).as_deref())?;
    std::thread::scope(|scope| {
        for line in std::io::stdin().lines() {
            let request: Value = serde_json::from_str(&line?)?;
            let api = &api;
            // A thread each, as in the window: a picture must not hold up the rest.
            scope.spawn(move || {
                let id = &request["id"];
                let (head, bytes) = match call(api, &request) {
                    Ok(Reply::Json(v)) => (json!({ "id": id, "ok": v }), Vec::new()),
                    Ok(Reply::Bytes(b)) => (json!({ "id": id, "bytes": b.len() }), b),
                    Err(e) => (json!({ "id": id, "err": e }), Vec::new()),
                };
                let mut out = std::io::stdout().lock();
                // Nobody listens any more if this fails.
                let _ = writeln!(out, "{head}")
                    .and_then(|()| out.write_all(&bytes))
                    .and_then(|()| out.flush());
            });
        }
        Ok(())
    })
}
