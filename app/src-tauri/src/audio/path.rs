//! Sound references take three forms: folder-relative (`"mechanic-sounds/Acid Deluge.mp3"`, and
//! `sounds/` also under the user's `~/.config/baras/sounds/`), a legacy bare filename (General
//! folder: user dir, then bundled `sounds/`), or an absolute path returned verbatim if it exists.

use std::path::{Path, PathBuf};

use tauri::{AppHandle, Manager};

/// The parent of `sounds/` and `mechanic-sounds/`. Prefers the source tree's `assets/`: in dev it
/// is complete, even for folders not yet in `tauri.conf.json` `resources`. Release falls back to
/// bundled resources, which keep the sounds under `definitions/`.
pub fn resolve_bundled_sounds_dir(app: &AppHandle) -> PathBuf {
    let source = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| PathBuf::from("."))
        .join("assets");

    if source.join("sounds").is_dir() {
        return source;
    }

    app.path()
        .resolve("definitions", tauri::path::BaseDirectory::Resource)
        .ok()
        .filter(|p| p.exists())
        .unwrap_or(source)
}

/// `Some(path)` only if the file exists.
pub fn resolve_sound_path(file_ref: &str, user_sounds_dir: &Path, bundled_sounds_dir: &Path) -> Option<PathBuf> {
    if file_ref.is_empty() {
        return None;
    }

    let absolute = PathBuf::from(file_ref);
    if absolute.is_absolute() {
        return absolute.exists().then_some(absolute);
    }

    let (folder, name) = match file_ref.split_once('/') {
        Some((f, n)) if !f.is_empty() && !n.is_empty() => (f, n),
        _ => ("sounds", file_ref),
    };

    if folder == "sounds" {
        let user = user_sounds_dir.join(name);
        if user.exists() {
            return Some(user);
        }
    }

    let bundled = bundled_sounds_dir.join(folder).join(name);
    bundled.exists().then_some(bundled)
}
