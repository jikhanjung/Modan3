//! GUI prototype with Tauri (devlog P01, M0).
//! Usage: modan3-proto-tauri [mesh.obj] [--self-test DIR]
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;
use std::time::Duration;

use modan3_proto_tauri::{Api, Outline, Scores};
use tauri::State;

#[tauri::command]
fn mesh(api: State<'_, Api>) -> tauri::ipc::Response {
    tauri::ipc::Response::new(api.mesh())
}

#[tauri::command]
fn notice(api: State<'_, Api>) -> Option<&str> {
    api.inner().notice()
}

#[tauri::command]
fn pick(api: State<'_, Api>, origin: [f64; 3], direction: [f64; 3]) -> Option<[f64; 3]> {
    api.pick(origin, direction)
}

#[tauri::command]
fn outline(
    api: State<'_, Api>,
    points: Vec<f64>,
    semi: usize,
    harmonics: usize,
) -> Result<Outline, String> {
    api.outline(points, semi, harmonics)
}

#[tauri::command]
fn scores(api: State<'_, Api>) -> Result<Scores, String> {
    api.scores()
}

/// `--self-test DIR`: ui/main.js goes through the tabs, saves the canvases to DIR and
/// reports. The release workflow runs it on the packaged programs.
struct SelfTest(Option<PathBuf>);

#[tauri::command]
fn self_test(test: State<'_, SelfTest>) -> bool {
    test.0.is_some()
}

#[tauri::command]
fn self_test_save(test: State<'_, SelfTest>, name: &str, bytes: Vec<u8>) -> Result<(), String> {
    let dir = test.0.as_ref().ok_or("not a self-test")?;
    std::fs::write(dir.join(format!("tauri-{name}.png")), bytes).map_err(|e| e.to_string())
}

#[tauri::command]
fn self_test_done(test: State<'_, SelfTest>, passed: bool, report: &str) -> Result<(), String> {
    test.0.as_ref().ok_or("not a self-test")?;
    finish(passed, report)
}

fn finish(passed: bool, report: &str) -> ! {
    let verdict = if passed { "passed" } else { "FAILED" };
    println!("{report}\nself-test {verdict}");
    std::process::exit(i32::from(!passed))
}

fn main() {
    let mut path = None;
    let mut test = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--self-test" {
            test = Some(PathBuf::from(args.next().unwrap_or_else(|| ".".to_owned())));
            // A page that never loads would otherwise wait for ever.
            std::thread::spawn(|| {
                std::thread::sleep(Duration::from_secs(90));
                finish(false, "no result after 90 s");
            });
        } else {
            path = Some(arg);
        }
    }
    let api = match Api::open(path.as_deref()) {
        Ok(api) => api,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(2);
        }
    };
    let run = tauri::Builder::default()
        .manage(api)
        .manage(SelfTest(test))
        .invoke_handler(tauri::generate_handler![
            mesh,
            notice,
            pick,
            outline,
            scores,
            self_test,
            self_test_save,
            self_test_done
        ])
        .run(tauri::generate_context!());
    if let Err(e) = run {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
