//! Application menu entry for AppImage users (Linux only)
//!
//! An AppImage has no installer, so its launcher entry never reaches the desktop. This writes
//! `baras.desktop` and an icon into the user's XDG data dir, pointing at the AppImage path the
//! runtime exports in `$APPIMAGE`. The updater replaces the AppImage in place, so the path survives
//! updates; a moved or renamed AppImage is repaired on the next launch.

use std::path::{Path, PathBuf};

const DESKTOP_FILE: &str = "baras.desktop";
const ICON_NAME: &str = "baras";
const ICON: &[u8] = include_bytes!("../icons/128x128@2x.png");
/// Marks entries this module wrote, so startup repair never touches a hand-made file
const MANAGED_KEY: &str = "X-BARAS-Managed=true";

/// Path of the running AppImage, `None` when not launched as one
pub fn appimage_path() -> Option<PathBuf> {
    std::env::var_os("APPIMAGE").map(PathBuf::from).filter(|p| p.is_file())
}

fn data_dir() -> Option<PathBuf> {
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
}

fn desktop_path(data: &Path) -> PathBuf {
    data.join("applications").join(DESKTOP_FILE)
}

fn icon_path(data: &Path) -> PathBuf {
    data.join("icons/hicolor/256x256/apps").join(format!("{ICON_NAME}.png"))
}

/// Exec value per the Desktop Entry spec: quoted, `%` doubled (field codes), and `\`, `"`, `` ` ``
/// and `$` backslash-escaped, with that backslash itself escaped again for the string-value pass
fn exec_value(appimage: &Path) -> String {
    let mut out = String::from("\"");
    for c in appimage.to_string_lossy().chars() {
        match c {
            '%' => out.push('%'),
            '\\' => out.push_str("\\\\\\"),
            '"' | '`' | '$' => out.push_str("\\\\"),
            _ => {}
        }
        out.push(c);
    }
    out.push('"');
    out
}

fn entry_contents(appimage: &Path) -> String {
    // Without `enable_gtk_app_id`, GTK uses the binary name (`mainBinaryName`) as WM class / Wayland app_id
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=BARAS\n\
         Comment=SWTOR Combat Log Parser\n\
         Exec={} %U\n\
         Icon={ICON_NAME}\n\
         Terminal=false\n\
         Categories=Game;\n\
         StartupWMClass=baras\n\
         {MANAGED_KEY}\n",
        exec_value(appimage)
    )
}

/// Write the menu entry and icon, replacing any existing `baras.desktop`
pub fn install() -> Result<(), String> {
    let appimage = appimage_path().ok_or("Not running as an AppImage")?;
    let data = data_dir().ok_or("Couldn't find the home directory")?;
    write_files(&data, &appimage)
}

fn write_files(data: &Path, appimage: &Path) -> Result<(), String> {
    let icon = icon_path(data);
    let desktop = desktop_path(data);
    for path in [&icon, &desktop] {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
    }
    std::fs::write(&icon, ICON).map_err(|e| format!("{}: {e}", icon.display()))?;
    std::fs::write(&desktop, entry_contents(appimage)).map_err(|e| format!("{}: {e}", desktop.display()))
}

/// Point a previously installed entry at the current AppImage if it moved or was renamed
pub fn repair_if_stale() {
    let (Some(appimage), Some(data)) = (appimage_path(), data_dir()) else {
        return;
    };
    let Ok(existing) = std::fs::read_to_string(desktop_path(&data)) else {
        return;
    };
    if existing.contains(MANAGED_KEY)
        && existing != entry_contents(&appimage)
        && let Err(e) = write_files(&data, &appimage)
    {
        tracing::warn!(error = %e, "Failed to repair application menu entry");
    }
}
