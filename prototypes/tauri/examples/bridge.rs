//! Serves the commands over stdin and stdout, so the page can be tried in a browser.
//! A request is a line `{"id": 1, "cmd": "pick", "args": {...}}`. A reply is a line with the
//! id and either `ok`, `err` or `bytes`, the number of raw bytes that follow the line.
//! Usage: bridge [mesh.obj | Modan2.db]; with MODAN3_SELF_TEST=DIR the page runs its
//! self-test. MODAN3_PROTOTYPE_DATA is the folder for the copy of a library, and must be set
//! to have one. Only here a request can name a library: `import` with a `path`.

use std::io::Write as _;
use std::path::{Path, PathBuf};

use modan3_proto_tauri::Api;
use modan3_study::Shelf;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

enum Reply {
    Json(Value),
    Bytes(Vec<u8>),
}

fn is_library(path: &Path) -> bool {
    path.extension().is_some_and(|e| e == "db")
}

fn call(api: &Api, request: &Value) -> Result<Reply, String> {
    let args = &request["args"];
    let text = |name: &str| args[name].as_str().unwrap_or("").to_owned();
    fn get<T: DeserializeOwned>(args: &Value, name: &str) -> Result<T, String> {
        serde_json::from_value(args[name].clone()).map_err(|e| format!("{name}: {e}"))
    }
    fn json<T: Serialize>(value: T) -> Result<Reply, String> {
        let value = serde_json::to_value(value).map_err(|e| e.to_string())?;
        Ok(Reply::Json(value))
    }
    let set = || get(args, "set");
    let specimen = || get(args, "specimen");
    let test = std::env::var_os("MODAN3_SELF_TEST");
    match request["cmd"].as_str() {
        Some("overview") => json(api.overview()),
        Some("import") => {
            api.import(text("path").into());
            json(())
        }
        Some("stop_import") => {
            api.stop();
            json(())
        }
        Some("details") => json(api.details(set()?)?),
        Some("coordinates") => api.coordinates(set()?).map(Reply::Bytes),
        Some("derive") => json(api.derive(set()?, specimen()?, get(args, "draft")?)?),
        Some("plot") => json(api.plot(set()?, get(args, "request")?)?),
        Some("shape") => json(api.shape(set()?, get(args, "request")?)?),
        Some("change") => {
            let (edit, kept): (_, Vec<_>) = (get(args, "edit")?, get(args, "kept")?);
            json(api.change(set()?, edit, &kept)?)
        }
        Some("back") => {
            let kept: Vec<_> = get(args, "kept")?;
            json(api.back(get(args, "again")?, &kept)?)
        }
        Some("copied") => {
            let entries: Vec<_> = get(args, "entries")?;
            json(api.copied(set()?, &entries, get(args, "fields")?)?)
        }
        Some("pick") => {
            let (origin, direction) = (get(args, "origin")?, get(args, "direction")?);
            json(api.pick(set()?, specimen()?, origin, direction)?)
        }
        Some("mesh") => api.mesh(set()?, specimen()?).map(Reply::Bytes),
        Some("picture") => {
            let (part, size, cut) = (get(args, "part")?, get(args, "size")?, get(args, "cut")?);
            let picture = api.picture(set()?, specimen()?, part, size, cut);
            picture.map(Reply::Bytes)
        }
        Some("self_test") => {
            let library = std::env::args_os()
                .skip(1)
                .any(|a| is_library(Path::new(&a)));
            json(test.map(|_| library))
        }
        Some("self_test_save") => {
            let dir = PathBuf::from(test.ok_or("not a self-test")?);
            let bytes: Vec<u8> = get(args, "bytes")?;
            let file = dir.join(format!("tauri-{}.png", text("name")));
            json(std::fs::write(file, bytes).map_err(|e| e.to_string())?)
        }
        Some("self_test_done") => {
            eprintln!("{}\npassed: {}", text("report"), args["passed"]);
            json(())
        }
        _ => Err("unknown command".to_owned()),
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let shelf = std::env::var_os("MODAN3_PROTOTYPE_DATA").map(|f| Shelf::at(f.into()));
    let file = std::env::args_os().nth(1).map(PathBuf::from);
    let (library, model) = file.into_iter().partition::<Vec<_>, _>(|f| is_library(f));
    let api = Api::open(shelf, model.first().map(PathBuf::as_path));
    for library in library {
        api.import(library);
    }
    std::thread::scope(|scope| {
        for line in std::io::stdin().lines() {
            let request: Value = serde_json::from_str(&line?)?;
            let api = &api;
            // A thread each: a picture must not hold up the rest. In the window only pictures
            // and models have their own, and the rest share one for each processor.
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
