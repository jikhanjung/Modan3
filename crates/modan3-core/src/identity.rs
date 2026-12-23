//! Load-bearing identifiers (guides/branding.md §2, desktop/file-locations.md §6).
//!
//! These are keys, not labels: config and data paths, the installer and macOS derive
//! from them. Changing one after the first release splits the installed base.
//! Define them here only and derive everything else.

/// Vendor (brand) segment of install, config and data paths.
pub const VENDOR: &str = "PaleoBytes";

/// Application name.
pub const APP_NAME: &str = "Modan3";

/// macOS bundle identifier (`CFBundleIdentifier`).
pub const BUNDLE_ID: &str = "com.paleobytes.modan3";

/// Windows installer `AppId`. A fresh GUID, deliberately not derived from the names
/// and not shared with Modan2, so Modan2 and Modan3 can be installed side by side.
pub const INSTALLER_APP_ID: &str = "{23454D3F-C638-43E1-AE88-8EA625D5133F}";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundle_id_is_lowercase_vendor_and_app() {
        let expected = format!("com.{}.{}", VENDOR.to_lowercase(), APP_NAME.to_lowercase());
        assert_eq!(BUNDLE_ID, expected);
    }

    #[test]
    fn installer_app_id_is_a_braced_guid() {
        let inner = INSTALLER_APP_ID
            .strip_prefix('{')
            .and_then(|s| s.strip_suffix('}'));
        let parts: Vec<usize> = inner
            .map(|s| s.split('-').map(str::len).collect())
            .unwrap_or_default();
        assert_eq!(parts, vec![8, 4, 4, 4, 12]);
    }
}
