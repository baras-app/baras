use std::path::{Path, PathBuf};

#[cfg(any(target_os = "windows", target_os = "macos", test))]
const GAME_LOGS: &str = "Star Wars - The Old Republic/CombatLogs";

/// Where the game writes its logs on this system, whether or not it is there. On Linux in Steam's Proton prefix, on
/// macOS the first of the places `newer_folder` knows
pub fn default_folder() -> Option<PathBuf> {
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    {
        dirs::document_dir().map(|p| p.join(GAME_LOGS))
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        const STEAM_ROOTS: [&str; 3] = [
            ".local/share/Steam",
            ".steam/steam",
            ".var/app/com.valvesoftware.Steam/.local/share/Steam",
        ];
        const PREFIX_LOGS: &str = "steamapps/compatdata/1286830/pfx/drive_c/users/steamuser/Documents/Star Wars - The Old Republic/CombatLogs";

        let home = dirs::home_dir()?;
        let candidates = STEAM_ROOTS.map(|root| home.join(root).join(PREFIX_LOGS));
        let found = candidates.iter().position(|p| p.is_dir()).unwrap_or(0);
        candidates.into_iter().nth(found)
    }
}

/// On macOS each app that runs the game can keep the logs in a place of its own. When `saved` is one of those places,
/// the one with the newest log. None to stay, as always for a folder the player chose elsewhere and on other systems.
///
/// Waits while macOS asks the player for access to the Documents folder.
pub fn newer_folder(saved: &Path) -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        newer_on_mac(&dirs::home_dir()?, saved)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = saved;
        None
    }
}

/// Not in Whisky: macOS asks the player before a program looks into another app's container
#[cfg(any(target_os = "macos", test))]
fn newer_on_mac(home: &Path, saved: &Path) -> Option<PathBuf> {
    let support = home.join("Library/Application Support");
    let official = "com.broadsword.swtor/Star Wars - The Old Republic/swtor-precompiled/Libraries/Wine";
    let prefixes = [support.join(official), home.join(".wine")];
    let holding_prefixes = [support.join("SWTOR on Mac"), support.join("CrossOver/Bottles")];

    let usual = home.join("Documents").join(GAME_LOGS);
    // By the path alone: an update of the app can have taken the prefix it was in away
    let mut apps = prefixes.iter().chain(&holding_prefixes);
    let is_known = saved == usual || (saved.ends_with(GAME_LOGS) && apps.any(|app| saved.starts_with(app)));
    if !is_known {
        return None;
    }
    let current = match newest_log_start(saved) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return None,
        listed => listed.ok(),
    };

    let inside = |folder: &Path| {
        let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
        entries.map(|entry| entry.path()).collect::<Vec<_>>()
    };
    let bottles = holding_prefixes.iter().flat_map(|folder| inside(folder));
    let users = prefixes
        .iter()
        .cloned()
        .chain(bottles)
        .flat_map(|prefix| inside(&prefix.join("drive_c/users")));
    let in_prefixes = users.flat_map(|user| ["Documents", "My Documents"].map(|name| user.join(name).join(GAME_LOGS)));
    let mut folders: Vec<PathBuf> = std::iter::once(usual).chain(in_prefixes).collect();
    // Wine usually links a prefix's Documents to the player's own
    let mut seen = std::collections::HashSet::new();
    folders.retain(|folder| seen.insert(folder.canonicalize().unwrap_or_else(|_| folder.clone())));

    // A folder that is not there counts less than one without a log. The last of equals wins, so the first one listed
    let (newest, folder) = folders
        .into_iter()
        .rev()
        .map(|folder| (newest_log_start(&folder).ok(), folder))
        .max_by_key(|(newest, _)| *newest)?;
    (newest > current).then_some(folder)
}

/// None without a log in it
#[cfg(any(target_os = "macos", test))]
fn newest_log_start(folder: &Path) -> std::io::Result<Option<crate::GameTime>> {
    let entries = std::fs::read_dir(folder)?.flatten();
    Ok(entries.filter_map(|entry| super::game_log_started(&entry.path())).max())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn on_a_mac_the_known_folder_with_the_newest_log_wins() {
        let home = tempfile::tempdir().unwrap();
        let home = home.path();
        let bottle = "Library/Application Support/CrossOver/Bottles/SWTOR/drive_c/users/crossover/Documents";
        let gone = "Library/Application Support/SWTOR on Mac/prefix/drive_c/users/crossover/Documents";
        let [usual, bottle, gone] = ["Documents", bottle, gone].map(|dir| home.join(dir).join(GAME_LOGS));
        let chosen = home.join("Logs");
        for (folder, log) in [
            (&usual, "combat_2026-11-01_10_00_00_000001.txt"),
            (&bottle, "combat_2026-11-02_10_00_00_000001.txt"),
            (&chosen, "combat_2026-10-01_10_00_00_000001.txt"),
        ] {
            std::fs::create_dir_all(folder).unwrap();
            std::fs::write(folder.join(log), "").unwrap();
        }
        assert_eq!(newer_on_mac(home, &usual), Some(bottle.clone()));
        assert_eq!(newer_on_mac(home, &gone), Some(bottle.clone()));
        assert_eq!(newer_on_mac(home, &bottle), None);
        assert_eq!(newer_on_mac(home, &chosen), None);
    }
}
