//! Serves the commands over stdin and stdout, so the page can be tried in a browser.
//! A request is a line `{"id": 1, "cmd": "pick", "args": {...}}`, or with `bytes` instead of
//! `args` if so many raw bytes follow the line. A reply is a line with the id and either `ok`,
//! `err` or again `bytes`. When the window would close the program ends.
//! Usage: bridge [mesh.obj | Modan2.db]; with MODAN3_SELF_TEST=DIR the page runs its
//! self-test. MODAN3_PROTOTYPE_DATA is the folder for the copy of a library, and must be set
//! to have one. Only here a request can name a library: `import` with a `path`.

use std::io::{BufRead as _, Read as _, Write as _};
use std::path::{Path, PathBuf};

use modan3_proto_tauri::{Api, Closing};
use modan3_study::Shelf;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

enum Reply {
    Json(Value),
    Bytes(Vec<u8>),
    /// After it the program ends.
    Closed,
}

fn is_library(path: &Path) -> bool {
    path.extension().is_some_and(|e| e == "db")
}

fn call(api: &Api, closing: &Closing, request: &Value, body: &[u8]) -> Result<Reply, String> {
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
        Some("status") => json(api.status(set()?)),
        Some("retry") => {
            api.retry();
            json(())
        }
        Some("forget_left_out") => {
            api.forget_left_out();
            json(())
        }
        Some("open_again") => {
            api.again(get(args, "number")?);
            json(())
        }
        Some("take_over") => {
            api.take_over();
            json(())
        }
        Some("heard") => {
            closing.heard(get(args, "asking")?);
            json(())
        }
        Some("leave") => {
            closing.answered();
            if get(args, "anyway")? {
                api.give_up();
            }
            api.leave().map_or(Ok(Reply::Closed), json)
        }
        Some("keep_marks") => {
            api.keep_marks(body)?;
            json(())
        }
        Some("keep_counts") => {
            api.keep_counts(set()?, get(args, "counts")?)?;
            json(())
        }
        Some("details") => json(api.details(set()?)?),
        Some("coordinates") => api.coordinates(set()?).map(Reply::Bytes),
        Some("derive") => json(api.derive(set()?, specimen()?, get(args, "draft")?)?),
        Some("plot") => json(api.plot(set()?, get(args, "request")?)?),
        Some("shape") => json(api.shape(set()?, get(args, "request")?)?),
        Some("change") => {
            let (edit, kept): (_, Vec<_>) = (get(args, "edit")?, get(args, "kept")?);
            let set = set()?;
            json(api.once(get(args, "turn")?, || api.change(set, edit, &kept))?)
        }
        Some("back") => {
            let kept: Vec<_> = get(args, "kept")?;
            let again = get(args, "again")?;
            json(api.once(get(args, "turn")?, || api.back(again, &kept))?)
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
        Some("self_test_reopen") => {
            test.ok_or("not a self-test")?;
            api.reopen()?;
            json(())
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
    let closing = Closing::default();
    std::thread::scope(|scope| {
        let mut input = std::io::stdin().lock();
        let mut line = String::new();
        while input.read_line(&mut line)? > 0 {
            let request: Value = serde_json::from_str(&line)?;
            line.clear();
            let mut body = vec![0; request["bytes"].as_u64().unwrap_or(0) as usize];
            input.read_exact(&mut body)?;
            let (api, closing) = (&api, &closing);
            // A thread each: a picture must not hold up the rest. In the window only pictures
            // and models have their own, and the rest share one for each processor.
            scope.spawn(move || {
                let id = &request["id"];
                let reply = call(api, closing, &request, &body);
                let closed = matches!(reply, Ok(Reply::Closed));
                let (head, bytes) = match reply {
                    Ok(Reply::Json(v)) => (json!({ "id": id, "ok": v }), Vec::new()),
                    Ok(Reply::Closed) => (json!({ "id": id, "ok": null }), Vec::new()),
                    Ok(Reply::Bytes(b)) => (json!({ "id": id, "bytes": b.len() }), b),
                    Err(e) => (json!({ "id": id, "err": e }), Vec::new()),
                };
                let mut out = std::io::stdout().lock();
                // Nobody listens any more if this fails.
                let _ = writeln!(out, "{head}")
                    .and_then(|()| out.write_all(&bytes))
                    .and_then(|()| out.flush());
                if closed {
                    std::process::exit(0);
                }
            });
        }
        Ok(())
    })
}
