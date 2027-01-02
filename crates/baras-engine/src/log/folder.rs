use std::path::PathBuf;

/// Where the game writes its logs on this system, whether or not it is there. On Linux in Steam's Proton prefix
pub fn default_folder() -> Option<PathBuf> {
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    {
        dirs::document_dir().map(|p| p.join("Star Wars - The Old Republic/CombatLogs"))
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
