//! Modan3 desktop application entry point.
//!
//! The GUI toolkit is not chosen yet (see TODOs.md). Until then this binary only
//! answers `--version`, which CI runs on every platform as the headless smoke test.

use std::process::ExitCode;

use modan3_core::identity::APP_NAME;

fn main() -> ExitCode {
    install_panic_hook();
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("--version" | "-V") => {
            println!("{APP_NAME} {}", modan3_core::VERSION);
            ExitCode::SUCCESS
        }
        _ => {
            eprintln!(
                "{APP_NAME} {}: no GUI yet. Try --version.",
                modan3_core::VERSION
            );
            ExitCode::from(2)
        }
    }
}

/// The global error hook (desktop/code-quality.md §3): a panic anywhere must leave a
/// message, never a window that silently disappears. Logging to the data directory and
/// a user-facing dialog come with the GUI.
fn install_panic_hook() {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        eprintln!("{APP_NAME} {} crashed: {info}", modan3_core::VERSION);
        default(info);
    }));
}
