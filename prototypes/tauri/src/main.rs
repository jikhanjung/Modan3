//! GUI prototype with Tauri (devlog P01, M0).
//! Usage: modan3-proto-tauri [mesh.obj | Modan2.db] [--self-test DIR]
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;
use std::time::Duration;

use modan3_proto_tauri::{
    Api, Changed, Closing, Column, Derived, Details, Draft, Edit, Overview, Plot, PlotRequest,
    Question, Shape, ShapeRequest, Status, Turn,
};
use modan3_study::{Region, Shelf};
use tauri::ipc::{InvokeBody, Request, Response};
use tauri::{AppHandle, Manager as _, RunEvent, State, WebviewWindow, WindowEvent};
use tauri_plugin_dialog::DialogExt as _;

#[tauri::command]
fn overview(api: State<'_, Api>) -> Overview {
    api.overview()
}

#[tauri::command]
fn stop_import(api: State<'_, Api>) {
    api.stop();
}

#[tauri::command]
fn status(api: State<'_, Api>, set: u64) -> Status {
    api.status(set)
}

#[tauri::command]
fn retry(api: State<'_, Api>) {
    api.retry();
}

#[tauri::command]
fn forget_left_out(api: State<'_, Api>) {
    api.forget_left_out();
}

/// Opens a copy that was put aside.
#[tauri::command]
fn open_again(api: State<'_, Api>, number: u32) {
    api.again(number);
}

#[tauri::command(async)]
fn take_over(api: State<'_, Api>) {
    api.take_over();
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
    turn: Turn,
) -> Result<Changed, String> {
    api.once(turn, || api.change(set, edit, &kept))
}

#[tauri::command(async)]
fn back(
    api: State<'_, Api>,
    again: bool,
    kept: Vec<(u64, usize)>,
    turn: Turn,
) -> Result<Changed, String> {
    api.once(turn, || api.back(again, &kept))
}

/// The body is raw, see `Drawn::read` in src/drawn.rs.
#[tauri::command(async)]
fn keep_marks(api: State<'_, Api>, request: Request<'_>) -> Result<(), String> {
    match request.body() {
        InvokeBody::Raw(bytes) => api.keep_marks(bytes),
        // Where the web view lets nothing but text through, Tauri sends each byte as a number.
        InvokeBody::Json(all) => {
            let byte = |v: u64| u8::try_from(v).unwrap_or_default();
            let bytes = all.as_array().into_iter().flatten();
            let bytes: Vec<u8> = bytes.filter_map(|v| v.as_u64().map(byte)).collect();
            api.keep_marks(&bytes)
        }
    }
}

#[tauri::command(async)]
fn keep_counts(api: State<'_, Api>, set: u64, counts: Vec<usize>) -> Result<(), String> {
    api.keep_counts(set, counts)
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

// Closing: the page is told, puts in what is being written and calls `leave`.

/// Asks the page whether the window can close, and closes it if the page does not answer.
fn ask_page(window: &WebviewWindow) {
    let times = window.state::<Closing>().begin();
    // Plugin commands and events would need permissions, which the page does not have.
    let _ = window.eval("window.modan3?.close()");
    let window = window.clone();
    std::thread::spawn(move || {
        if window.state::<Closing>().silent(times, Closing::PATIENCE) {
            window.state::<Api>().end();
            // There is no window any more if this fails.
            let _ = window.destroy();
        }
    });
}

#[tauri::command]
fn heard(closing: State<'_, Closing>, asking: bool) {
    closing.heard(asking);
}

/// Closes the window if everything is saved, and otherwise returns what to ask the user. With
/// `anyway` he has been asked and does without the rest.
#[tauri::command]
async fn leave(window: WebviewWindow, anyway: bool) -> Result<Option<Question>, String> {
    window.state::<Closing>().answered();
    let app = window.app_handle().clone();
    let waited = tauri::async_runtime::spawn_blocking(move || {
        let api = app.state::<Api>();
        if anyway {
            api.give_up();
        }
        api.leave()
    });
    let question = waited.await.map_err(|e| e.to_string())?;
    if question.is_none() {
        window.destroy().map_err(|e| e.to_string())?;
    } else if window.is_minimized().unwrap_or_default() {
        // It can be closed from the bar of the system. Then nobody would see the question.
        let shown = window.unminimize().and_then(|()| window.set_focus());
        shown.map_err(|e| e.to_string())?;
    }
    Ok(question)
}

/// That of Tauri, but the item that ends the program closes the window, so that the user is asked
/// if something is not saved.
#[cfg(target_os = "macos")]
fn menu(app: &AppHandle) -> tauri::Result<tauri::menu::Menu<tauri::Wry>> {
    use tauri::menu::{Menu, MenuItem};
    let menu = Menu::default(app)?;
    let first = menu.items()?.into_iter().next();
    if let Some(program) = first.as_ref().and_then(|item| item.as_submenu()) {
        // The last one is that of the system, which would end it at once.
        if let Some(last) = program.items()?.len().checked_sub(1) {
            program.remove_at(last)?;
        }
        let text = format!("Quit {}", app.package_info().name);
        program.append(&MenuItem::with_id(app, QUIT, text, true, Some("Cmd+Q"))?)?;
    }
    Ok(menu)
}
#[cfg(target_os = "macos")]
const QUIT: &str = "quit";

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
        // Windows removes no file that is still open.
        for _ in 0..20 {
            let gone = |copy: &PathBuf| std::fs::remove_dir_all(copy).is_ok() || !copy.exists();
            if self.copy.as_ref().is_none_or(gone) {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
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

/// Reads the copy of the library again.
#[tauri::command(async)]
fn self_test_reopen(test: State<'_, Option<SelfTest>>, api: State<'_, Api>) -> Result<(), String> {
    test.as_ref().ok_or("not a self-test")?;
    api.reopen()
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
    api: State<'_, Api>,
    passed: bool,
    report: &str,
) -> Result<(), String> {
    let test = test.as_ref().ok_or("not a self-test")?;
    // What could not be saved is in the report.
    let _ = api.let_go();
    test.finish(passed, report)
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
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(api)
        .manage(Closing::default())
        .manage(test)
        .invoke_handler(tauri::generate_handler![
            overview,
            status,
            stop_import,
            open_library,
            open_again,
            take_over,
            retry,
            forget_left_out,
            details,
            coordinates,
            derive,
            plot,
            shape,
            change,
            back,
            keep_marks,
            keep_counts,
            copied,
            picture,
            mesh,
            pick,
            heard,
            leave,
            self_test,
            self_test_reopen,
            self_test_save,
            self_test_done
        ]);
    #[cfg(target_os = "macos")]
    let builder = builder.menu(menu).on_menu_event(|app, event| {
        if event.id() == QUIT {
            // As with the button of the window. Without one there is nothing to end.
            for window in app.webview_windows().values() {
                let _ = window.close();
            }
        }
    });
    match builder.build(tauri::generate_context!()) {
        Ok(app) => app.run(|app, event| match event {
            RunEvent::WindowEvent {
                label,
                event: WindowEvent::CloseRequested { api, .. },
                ..
            } => {
                if let Some(window) = app.get_webview_window(&label) {
                    api.prevent_close();
                    ask_page(&window);
                }
            }
            // Also where the system does not let anybody ask: the Dock of macOS, and logging out.
            RunEvent::Exit => app.state::<Api>().end(),
            _ => {}
        }),
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    }
}
