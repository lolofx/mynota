//! Pure decisions behind the storage-location scope check: which folders
//! the webview may read (Tauri asset-protocol scope) and the payload of the
//! refusal. No Tauri types here so the module is testable on its own.

use std::path::{Path, PathBuf};

/// Separator of the refusal payload (`rejected|allowed1|allowed2…`). A pipe
/// cannot appear in a Windows path; the UI splits on it to fill its message.
pub const SCOPE_PAYLOAD_SEPARATOR: char = '|';

/// Whether `path` lies inside the Tauri asset-protocol scope: `~/mynota`,
/// iCloud Drive (`~/Library/Mobile Documents/`), or one of `extra_roots`
/// (the app-data parent/dir and resource dir in production).
pub fn storage_path_in_scope(path: &Path, home: &Path, extra_roots: &[PathBuf]) -> bool {
    if path.starts_with(home.join("mynota")) {
        return true;
    }
    if path.starts_with(home.join("Library").join("Mobile Documents")) {
        return true;
    }
    extra_roots.iter().any(|root| path.starts_with(root))
}

/// The folders to *show* the user as valid choices on this platform:
/// `~/mynota`, the app-data directory, and iCloud Drive on macOS only.
pub fn allowed_storage_roots(home: &Path, app_data: Option<&Path>, macos: bool) -> Vec<PathBuf> {
    let mut roots = vec![home.join("mynota")];
    if let Some(dir) = app_data {
        roots.push(dir.to_path_buf());
    }
    if macos {
        roots.push(home.join("Library").join("Mobile Documents"));
    }
    roots
}

/// Payload of the dedicated refusal: the rejected path first, then every
/// allowed root, joined by [`SCOPE_PAYLOAD_SEPARATOR`].
pub fn scope_refusal_payload(rejected: &Path, allowed: &[PathBuf]) -> String {
    let mut parts = vec![rejected.display().to_string()];
    parts.extend(allowed.iter().map(|root| root.display().to_string()));
    parts.join(&SCOPE_PAYLOAD_SEPARATOR.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_allowed_roots_are_home_mynota_and_app_data_without_icloud() {
        let roots = allowed_storage_roots(
            Path::new("/u/me"),
            Some(Path::new("/u/me/AppData/Roaming/app")),
            false,
        );
        assert_eq!(
            roots,
            vec![
                PathBuf::from("/u/me/mynota"),
                PathBuf::from("/u/me/AppData/Roaming/app")
            ]
        );
    }

    #[test]
    fn macos_allowed_roots_keep_icloud() {
        let roots = allowed_storage_roots(Path::new("/Users/me"), None, true);
        assert_eq!(
            roots,
            vec![
                PathBuf::from("/Users/me/mynota"),
                PathBuf::from("/Users/me/Library/Mobile Documents")
            ]
        );
    }

    #[test]
    fn payload_lists_rejected_path_then_allowed_roots() {
        let payload = scope_refusal_payload(
            Path::new("/d/stock"),
            &[PathBuf::from("/u/mynota"), PathBuf::from("/u/app")],
        );
        assert_eq!(payload, "/d/stock|/u/mynota|/u/app");
    }

    #[test]
    fn scope_accepts_home_mynota_and_extra_roots_only() {
        let home = Path::new("/u/me");
        let extra = [PathBuf::from("/u/me/AppData")];
        assert!(storage_path_in_scope(
            Path::new("/u/me/mynota/a"),
            home,
            &extra
        ));
        assert!(storage_path_in_scope(
            Path::new("/u/me/AppData/x"),
            home,
            &extra
        ));
        assert!(!storage_path_in_scope(Path::new("/d/stock"), home, &extra));
    }
}
