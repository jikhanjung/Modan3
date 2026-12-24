//! Opening the window with whatever graphics the computer has, and saying why when that fails:
//! on Windows nobody sees what a program prints.

use std::fmt::Write as _;
use std::fs::File;
use std::io::Write as _;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use eframe::egui_wgpu::{WgpuConfiguration, WgpuSetup, WgpuSetupCreateNew};
use eframe::wgpu::{Adapter, Backends, DeviceDescriptor, DeviceType, MemoryHints, Surface};

/// One way to draw.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Graphics {
    backends: Backends,
    /// Whether drawing without a graphics card will do.
    software: bool,
}

/// What to try, one after the other. `asked` is what the variable `WGPU_BACKEND` says.
///
/// wgpu would load everything there is and prefer Vulkan. On Windows that ends some programs
/// without an error: wgpu 30.0.2 crashes in the Vulkan drivers of older Intel graphics
/// (gfx-rs/wgpu#9845, fixed in 31), and OpenGL beside Vulkan in some of AMD (#9760). So Vulkan is
/// not tried there. wgpu refuses some old cards for Direct3D 12 and would draw in software; most
/// of these cards can do OpenGL.
fn attempts(asked: Option<Backends>, windows: bool) -> Vec<Graphics> {
    let any = |backends| Graphics {
        backends,
        software: true,
    };
    let card = |backends| Graphics {
        backends,
        software: false,
    };
    match asked {
        Some(backends) => vec![any(backends)],
        None if windows => vec![
            card(Backends::DX12),
            card(Backends::GL),
            any(Backends::DX12),
        ],
        None => vec![any(Backends::PRIMARY | Backends::GL)],
    }
}

fn setup(graphics: Graphics) -> WgpuConfiguration {
    let mut new = WgpuSetupCreateNew::without_display_handle();
    new.instance_descriptor.backends = graphics.backends;
    if !graphics.software {
        new.native_adapter_selector = Some(Arc::new(best_card));
    }
    // Large photographs come and go, and the large blocks wgpu prefers would be kept for them.
    let usual = new.device_descriptor.clone();
    new.device_descriptor = Arc::new(move |adapter| DeviceDescriptor {
        memory_hints: MemoryHints::MemoryUsage,
        ..usual(adapter)
    });
    WgpuConfiguration {
        wgpu_setup: WgpuSetup::CreateNew(new),
        ..Default::default()
    }
}

fn best_card(all: &[Adapter], surface: Option<&Surface<'_>>) -> Result<Adapter, String> {
    let shows = |a: &&Adapter| surface.is_none_or(|s| a.is_surface_supported(s));
    let ranked = all.iter().filter(shows).filter_map(|a| {
        let rank = match a.get_info().device_type {
            DeviceType::DiscreteGpu => 0,
            DeviceType::IntegratedGpu => 1,
            DeviceType::VirtualGpu => 2,
            DeviceType::Other => 3,
            DeviceType::Cpu => return None,
        };
        Some((rank, a))
    });
    let best = ranked.min_by_key(|(rank, _)| *rank);
    best.map(|(_, a)| a.clone())
        .ok_or_else(|| "no graphics card can be used".to_owned())
}

/// Calls `open` until a window has opened, which `opened` tells, and returns when it has been
/// closed. With `ask` a failure is shown in a dialog, otherwise only printed.
pub fn run(
    ask: bool,
    opened: impl Fn() -> bool,
    mut open: impl FnMut(WgpuConfiguration) -> eframe::Result,
) -> ExitCode {
    start_log();
    let mut problems = String::new();
    for graphics in attempts(Backends::from_env(), cfg!(windows)) {
        log::info!("trying {graphics:?}");
        match catch_unwind(AssertUnwindSafe(|| open(setup(graphics)))) {
            Ok(Ok(())) => return ExitCode::SUCCESS,
            Ok(Err(e)) => {
                log::error!("{e}");
                let _ = writeln!(problems, "{:?}: {e}", graphics.backends);
            }
            // winit cannot open a second window after a panic.
            Err(_) => {
                problems += &PANIC.lock().unwrap_or_else(PoisonError::into_inner);
                break;
            }
        }
        if opened() {
            break;
        }
    }
    let words = explain(&problems, opened());
    eprintln!("{words}");
    if ask {
        rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title("Modan3 egui 시제품")
            .set_description(words)
            .show();
    }
    ExitCode::FAILURE
}

fn explain(problems: &str, opened: bool) -> String {
    let what = if opened {
        "오류가 나서 멈췄습니다."
    } else {
        "창을 열지 못했습니다."
    };
    let advice = if problems.contains("libxkbcommon-x11") {
        "터미널에서 sudo apt install libxkbcommon-x11-0 을 실행한 뒤 다시 열어 주세요."
    } else if opened {
        ""
    } else {
        "그래픽 드라이버를 최신으로 올린 뒤 다시 열어 주세요."
    };
    let log = format!("자세한 기록: {}", log_file().display());
    let parts = [what, problems.trim(), advice, &log];
    let parts: Vec<&str> = parts.into_iter().filter(|p| !p.is_empty()).collect();
    parts.join("\n\n")
}

/// What the last panic said.
static PANIC: Mutex<String> = Mutex::new(String::new());

/// Whether a file dialog could not be shown. It looks like one that was closed: on Linux, where a
/// dialog needs a desktop portal or zenity, rfd says why only in the log.
static DIALOG_FAILED: AtomicBool = AtomicBool::new(false);

pub fn forget_dialog_error() {
    DIALOG_FAILED.store(false, Ordering::Relaxed);
}

pub fn dialog_failed() -> bool {
    DIALOG_FAILED.load(Ordering::Relaxed)
}

fn log_file() -> PathBuf {
    std::env::temp_dir().join("modan3-egui.log")
}

/// A driver that crashes ends the program at once. What has been written until then stays.
struct Log(Option<File>);

impl log::Log for Log {
    fn enabled(&self, about: &log::Metadata) -> bool {
        let ours = ["modan3", "eframe", "egui", "wgpu", "winit"];
        let ours = ours.iter().any(|name| about.target().starts_with(name));
        about.level()
            <= if ours {
                log::Level::Info
            } else {
                log::Level::Warn
            }
    }

    fn log(&self, record: &log::Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        if record.target().starts_with("rfd") {
            // Its warning says that it tries zenity instead of the portal: then that counts.
            DIALOG_FAILED.store(record.level() == log::Level::Error, Ordering::Relaxed);
        }
        let Some(mut file) = self.0.as_ref() else {
            return;
        };
        let line = format!(
            "{} {}: {}\n",
            record.level(),
            record.target(),
            record.args()
        );
        let _ = file.write_all(line.as_bytes());
    }

    fn flush(&self) {}
}

fn start_log() {
    // Without the log the program works as well. The one before stays: a second try must not wipe
    // out what the first one left.
    let _ = std::fs::rename(log_file(), log_file().with_extension("old.log"));
    let file = File::create(log_file()).ok();
    if log::set_boxed_logger(Box::new(Log(file))).is_ok() {
        log::set_max_level(log::LevelFilter::Info);
    }
    log::info!(
        "Modan3 {} on {} {}",
        modan3_core::VERSION,
        std::env::consts::OS,
        std::env::consts::ARCH
    );
    let print = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        print(info);
        log::error!("{info}");
        *PANIC.lock().unwrap_or_else(PoisonError::into_inner) = info.to_string();
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_tries_the_card_first_and_never_vulkan() {
        let all = attempts(None, true);
        assert!(all.iter().all(|g| !g.backends.contains(Backends::VULKAN)));
        let software: Vec<bool> = all.iter().map(|g| g.software).collect();
        assert_eq!(software, [false, false, true]);
        assert_eq!(all[0].backends, Backends::DX12);
        // What the user asks for is the only thing tried.
        let asked = attempts(Some(Backends::VULKAN), true);
        assert_eq!(asked.len(), 1);
        assert_eq!(asked[0].backends, Backends::VULKAN);
        assert_eq!(attempts(None, false).len(), 1);
    }

    #[test]
    fn a_file_dialog_failed_only_if_the_one_in_its_place_did_too() {
        use log::Level::{Error, Warn};
        let says = |level, words: &str| {
            log::Log::log(
                &Log(None),
                &log::Record::builder()
                    .level(level)
                    .target("rfd::backend")
                    .args(format_args!("{words}"))
                    .build(),
            );
        };
        forget_dialog_error();
        says(Error, "Failed to connect to session bus");
        assert!(dialog_failed());
        says(Warn, "Using zenity fallback");
        assert!(!dialog_failed());
        says(Error, "Failed to pick file with zenity");
        assert!(dialog_failed());
        forget_dialog_error();
    }

    #[test]
    fn a_failure_is_explained() {
        let words = explain("Backends(DX12): no adapter\n", false);
        assert!(words.contains("no adapter") && words.contains("드라이버"));
        assert!(words.contains("modan3-egui.log"));
        let words = explain("Library libxkbcommon-x11.so could not be loaded.", false);
        assert!(words.contains("apt install") && !words.contains("드라이버"));
        assert!(!explain("index out of bounds", true).contains("드라이버"));
    }
}
