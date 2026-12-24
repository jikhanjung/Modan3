//! Version consistency (desktop/packaging-release.md §5): the binary reports the
//! workspace version, and CHANGELOG.md has a section for it, so a version bump cannot
//! be tagged without release notes. The lockfiles of the prototypes record it too.

use std::process::Command;

const VERSION: &str = env!("CARGO_PKG_VERSION");

#[test]
fn binary_reports_workspace_version() {
    let out = Command::new(env!("CARGO_BIN_EXE_modan3"))
        .arg("--version")
        .output()
        .unwrap_or_else(|e| panic!("could not run modan3: {e}"));
    assert!(out.status.success());
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        format!("Modan3 {VERSION}")
    );
}

#[test]
fn changelog_has_section_for_current_version() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../CHANGELOG.md");
    let changelog =
        std::fs::read_to_string(path).unwrap_or_else(|e| panic!("could not read {path}: {e}"));
    let heading = format!("## [{VERSION}]");
    assert!(
        changelog.lines().any(|l| l.starts_with(&heading)),
        "CHANGELOG.md has no `{heading}` section"
    );
}

/// The release workflow builds them with `--locked`.
#[test]
fn lockfiles_of_the_prototypes_have_the_current_version() {
    let prototypes = concat!(env!("CARGO_MANIFEST_DIR"), "/../../prototypes");
    for name in ["demo", "egui", "study", "tauri"] {
        let path = format!("{prototypes}/{name}/Cargo.lock");
        let lock =
            std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("could not read {path}: {e}"));
        let mut lines = lock.lines();
        assert!(lines.any(|l| l == r#"name = "modan3-core""#), "{path}");
        assert_eq!(
            lines.next(),
            Some(format!(r#"version = "{VERSION}""#).as_str()),
            "run `cargo update -p modan3-core` in prototypes/{name}"
        );
    }
}
