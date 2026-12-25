//! GUI prototype with Tauri (devlog P01, M0).
//! Usage: modan3-proto-tauri [mesh.obj | Modan2.db] [--self-test DIR]
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;
use std::time::Duration;

use modan3_proto_tauri::{
    Api, Changed, Column, Derived, Details, Draft, Edit, Overview, Plot, PlotRequest, Shape,
    ShapeRequest,
};
use modan3_study::{Region, Shelf};
use tauri::ipc::Response;
use tauri::{AppHandle, Manager as _, RunEvent, State, WebviewWindow};
use tauri_plugin_dialog::DialogExt as _;

#[tauri::command]
fn overview(api: State<'_, Api>) -> Overview {
    api.overview()
}

#[tauri::command]
fn stop_import(api: State<'_, Api>) {
    api.stop();
}

/// Lets the user choose a Modan2 library and begins to import it. The page cannot name one.
#[tauri::command]
async fn open_library(window: WebviewWindow, api: State<'_, Api>) -> Result<(), String> {
    let (sender, mut chosen) = tauri::async_runtime::channel(1);
    let mut dialog = window.dialog().file().set_parent(&window);
    // The panel of macOS has no list of filters: it would only refuse other names.
    if !cfg!(target_os = "macos") {
        dialog = dialog
            .add_filter("Modan2 자료", &["db"])
            .add_filter("모든 파일", &["*"]);
    }
    let usual = std::env::home_dir().map(|home| home.join("PaleoBytes").join("Modan2"));
    if let Some(folder) = usual.filter(|folder| folder.is_dir()) {
        dialog = dialog.set_directory(folder);
    }
    dialog.pick_file(move |file| {
        // Nobody listens any more if this fails.
        let _ = sender.try_send(file);
    });
    if let Some(file) = chosen.recv().await.flatten() {
        api.import(file.into_path().map_err(|e| e.to_string())?);
    }
    Ok(())
}

// These run beside the window's own thread.

#[tauri::command(async)]
fn details(api: State<'_, Api>, set: u64) -> Result<Details, String> {
    api.details(set)
}

#[tauri::command(async)]
fn coordinates(api: State<'_, Api>, set: u64) -> Result<Response, String> {
    api.coordinates(set).map(Response::new)
}

#[tauri::command(async)]
fn derive(api: State<'_, Api>, set: u64, specimen: usize, draft: Draft) -> Result<Derived, String> {
    api.derive(set, specimen, draft)
}

#[tauri::command(async)]
fn plot(api: State<'_, Api>, set: u64, request: PlotRequest) -> Result<Plot, String> {
    api.plot(set, request)
}

#[tauri::command(async)]
fn shape(api: State<'_, Api>, set: u64, request: ShapeRequest) -> Result<Shape, String> {
    api.shape(set, request)
}

#[tauri::command(async)]
fn pick(
    api: State<'_, Api>,
    set: u64,
    specimen: usize,
    origin: [f64; 3],
    direction: [f64; 3],
) -> Result<Option<[f64; 3]>, String> {
    api.pick(set, specimen, origin, direction)
}

#[tauri::command(async)]
fn change(
    api: State<'_, Api>,
    set: u64,
    edit: Edit,
    kept: Vec<(u64, usize)>,
) -> Result<Changed, String> {
    api.change(set, edit, &kept)
}

#[tauri::command(async)]
fn back(api: State<'_, Api>, again: bool, kept: Vec<(u64, usize)>) -> Result<Changed, String> {
    api.back(again, &kept)
}

#[tauri::command(async)]
fn copied(
    api: State<'_, Api>,
    set: u64,
    entries: Vec<usize>,
    fields: Vec<Column>,
) -> Result<String, String> {
    api.copied(set, &entries, fields)
}

/// Pictures and models get a thread each. The commands above share as many as there are
/// processors, and would all have to wait for them.
async fn beside(
    app: AppHandle,
    run: impl FnOnce(&Api) -> Result<Vec<u8>, String> + Send + 'static,
) -> Result<Response, String> {
    let bytes = tauri::async_runtime::spawn_blocking(move || run(&app.state::<Api>())).await;
    bytes.map_err(|e| e.to_string())?.map(Response::new)
}

#[tauri::command]
async fn picture(
    app: AppHandle,
    set: u64,
    specimen: usize,
    part: Region,
    size: [usize; 2],
    cut: bool,
) -> Result<Response, String> {
    beside(app, move |api| api.picture(set, specimen, part, size, cut)).await
}

#[tauri::command]
async fn mesh(app: AppHandle, set: u64, specimen: usize) -> Result<Response, String> {
    beside(app, move |api| api.mesh(set, specimen)).await
}

/// `--self-test DIR`: ui/self_test.js goes through the screens, saves what was drawn to DIR
/// and reports. The release workflow runs it on the packaged programs.
#[derive(Clone)]
struct SelfTest {
    screens: PathBuf,
    /// Where a library is copied to that is given with the option.
    copy: Option<PathBuf>,
}

impl SelfTest {
    fn finish(&self, passed: bool, report: &str) -> ! {
        if let Some(copy) = &self.copy {
            let _ = std::fs::remove_dir_all(copy);
        }
        let verdict = if passed { "passed" } else { "FAILED" };
        println!("{report}\nself-test {verdict}");
        std::process::exit(i32::from(!passed))
    }
}

/// Whether the page is to test itself, and then whether with a library.
#[tauri::command]
fn self_test(test: State<'_, Option<SelfTest>>) -> Option<bool> {
    test.as_ref().map(|t| t.copy.is_some())
}

#[tauri::command]
fn self_test_save(
    test: State<'_, Option<SelfTest>>,
    name: &str,
    bytes: Vec<u8>,
) -> Result<(), String> {
    let test = test.as_ref().ok_or("not a self-test")?;
    let file = test.screens.join(format!("tauri-{name}.png"));
    std::fs::write(file, bytes).map_err(|e| e.to_string())
}

#[tauri::command]
fn self_test_done(
    test: State<'_, Option<SelfTest>>,
    passed: bool,
    report: &str,
) -> Result<(), String> {
    test.as_ref()
        .ok_or("not a self-test")?
        .finish(passed, report)
}

fn main() {
    let mut model = None;
    let mut library = None;
    let mut screens = None;
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--self-test" {
            screens = Some(args.next().map_or_else(|| ".".into(), PathBuf::from));
            continue;
        }
        let path = PathBuf::from(arg);
        let database = path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("db"));
        *(if database { &mut library } else { &mut model }) = Some(path);
    }
    let test = screens.map(|screens| {
        let copy = std::env::temp_dir().join(format!("modan3-self-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&copy);
        SelfTest {
            screens,
            copy: library.as_ref().map(|_| copy),
        }
    });
    let shelf = match &test {
        // Never that of the user.
        Some(test) => test.copy.clone().map(Shelf::at),
        None => Shelf::usual(),
    };
    if let Some(test) = test.clone() {
        // A page that never loads would otherwise wait for ever.
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(180));
            test.finish(false, "no result after 180 s");
        });
    }
    let api = Api::open(shelf, model.as_deref());
    if let Some(library) = library {
        api.import(library);
    }
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(api)
        .manage(test)
        .invoke_handler(tauri::generate_handler![
            overview,
            stop_import,
            open_library,
            details,
            coordinates,
            derive,
            plot,
            shape,
            change,
            back,
            copied,
            picture,
            mesh,
            pick,
            self_test,
            self_test_save,
            self_test_done
        ])
        .build(tauri::generate_context!());
    match app {
        Ok(app) => app.run(|app, event| {
            if let RunEvent::Exit = event {
                app.state::<Api>().leave();
            }
        }),
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    }
}
