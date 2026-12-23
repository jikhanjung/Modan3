use std::fs;
use std::path::Path;

/// The page can only load what lies in ui/, and both prototypes use the same fonts.
fn copy_fonts() -> std::io::Result<()> {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../fonts");
    fs::create_dir_all("ui/fonts")?;
    for entry in fs::read_dir("../fonts")? {
        let from = entry?.path();
        let to = Path::new("ui/fonts").join(from.file_name().unwrap_or_default());
        let bytes = fs::read(&from)?;
        // Writing again would make Cargo build again.
        if fs::read(&to).ok().as_ref() != Some(&bytes) {
            fs::write(to, bytes)?;
        }
    }
    Ok(())
}

fn main() -> std::io::Result<()> {
    copy_fonts()?;
    #[cfg(feature = "app")]
    tauri_build::build();
    Ok(())
}
