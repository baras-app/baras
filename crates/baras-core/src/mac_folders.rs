//! On macOS, brings over what older versions kept elsewhere: `config.toml` and the files beside it were in confy's
//! `~/.config/baras`, parsed fights were among the files to keep, and so in every Time Machine backup

use baras_engine::shown;
use std::fs;
use std::io;
use std::path::Path;

const BESIDE_CONFIG: [&str; 4] = ["profiles", ".parsely", "config.toml.pre-profiles.bak", "config.toml"];

/// Before anything reads the config. Returns what went wrong, for there is no log to write it to yet
#[cfg(target_os = "macos")]
pub fn bring_over() -> Vec<String> {
    use crate::paths;

    if paths::is_overridden() {
        return Vec::new();
    }
    let Some(config_dir) = paths::config_dir() else {
        return Vec::new();
    };
    let environments = paths::list_environments();
    let environments = environments
        .iter()
        .map(|name| config_dir.join("environments").join(name));
    for dir in std::iter::once(config_dir.clone()).chain(environments) {
        remove_parsed(&dir.join("data"));
        remove_parsed(&dir.join("compare"));
    }
    match confy::get_configuration_file_path("baras", "config") {
        Ok(config) => config
            .parent()
            .map(|old| move_config(old, &config_dir))
            .unwrap_or_default(),
        Err(e) => vec![e.to_string()],
    }
}

/// Each goes over whole or stays, and `paths::config_item` finds it either way. Left alone are those the new folder
/// already has, and links: a player who keeps their settings elsewhere made them.
fn move_config(from: &Path, to: &Path) -> Vec<String> {
    if from.is_symlink() {
        return Vec::new();
    }
    let is_there = |path: &Path| path.symlink_metadata().is_ok();
    let mut problems = Vec::new();
    for name in BESIDE_CONFIG {
        let (old, new) = (from.join(name), to.join(name));
        if !is_there(&old) || old.is_symlink() || is_there(&new) {
            continue;
        }
        let moved = fs::create_dir_all(to).and_then(|()| fs::rename(&old, &new).or_else(|_| move_by_copy(&old, &new)));
        if let Err(e) = moved {
            problems.push(format!(
                "{} could not be moved and is used where it is: {e}",
                shown(&old)
            ));
        }
    }
    // Refused while anything is left in it
    let _ = fs::remove_dir(from);
    problems
}

/// To another disk: under another name until the copy is complete
fn move_by_copy(from: &Path, to: &Path) -> io::Result<()> {
    let part = to.with_added_extension("moving");
    // Of a move that was cut short
    let _ = remove(&part);
    if let Err(e) = copy(from, &part).and_then(|()| fs::rename(&part, to)) {
        let _ = remove(&part);
        return Err(e);
    }
    // One that stays does no harm: from now on only the new one is read
    let _ = remove(from);
    Ok(())
}

/// With the modes of the files: the one with the Parsely password is for the player alone
fn copy(from: &Path, to: &Path) -> io::Result<()> {
    if !from.is_dir() {
        fs::copy(from, to)?;
        return fs::File::open(to)?.sync_all();
    }
    fs::create_dir(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        copy(&entry.path(), &to.join(entry.file_name()))?;
    }
    Ok(())
}

fn remove(path: &Path) -> io::Result<()> {
    if path.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    }
}

/// Only parsed fights and the folders that leaves empty. At every start, so never what a player has put there since
fn remove_parsed(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else { continue };
        if kind.is_dir() {
            remove_parsed(&entry.path());
        } else if kind.is_file() && entry.file_name().to_string_lossy().contains(".parquet") {
            // Also `.0001.parquet.<pid>.0.tmp`, of a write that was cut short
            let _ = fs::remove_file(entry.path());
        }
    }
    let _ = fs::remove_dir(dir);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn set_mode(path: &Path, mode: u32) {
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    }

    fn mode(path: &Path) -> u32 {
        path.metadata().unwrap().permissions().mode() & 0o777
    }

    fn read(path: &Path) -> String {
        fs::read_to_string(path).unwrap()
    }

    fn fill(dir: &Path) {
        fs::create_dir_all(dir.join("profiles")).unwrap();
        fs::write(dir.join("config.toml"), "config").unwrap();
        fs::write(dir.join("profiles/Raid.toml"), "raid").unwrap();
        fs::write(dir.join(".parsely"), "password").unwrap();
        set_mode(&dir.join(".parsely"), 0o600);
    }

    fn assert_whole(dir: &Path) {
        assert_eq!(read(&dir.join("config.toml")), "config");
        assert_eq!(read(&dir.join("profiles/Raid.toml")), "raid");
        assert_eq!(read(&dir.join(".parsely")), "password");
        assert_eq!(mode(&dir.join(".parsely")), 0o600);
    }

    #[test]
    fn config_moves_over_and_a_second_run_changes_nothing() {
        let root = tempfile::tempdir().unwrap();
        let (from, to) = (root.path().join("old"), root.path().join("new/baras"));
        fill(&from);
        assert!(move_config(&from, &to).is_empty());
        assert_whole(&to);
        assert!(!from.exists());
        assert!(move_config(&from, &to).is_empty());
        assert_whole(&to);
    }

    #[test]
    fn what_the_new_folder_has_is_never_replaced() {
        let root = tempfile::tempdir().unwrap();
        let (from, to) = (root.path().join("old"), root.path().join("new"));
        fill(&from);
        fs::create_dir(&to).unwrap();
        fs::write(to.join("config.toml"), "newer").unwrap();
        fs::write(from.join("notes.txt"), "mine").unwrap();
        assert!(move_config(&from, &to).is_empty());
        assert_eq!(read(&to.join("config.toml")), "newer");
        assert_eq!(read(&from.join("config.toml")), "config");
        assert_eq!(read(&from.join("notes.txt")), "mine");
        assert_eq!(read(&to.join("profiles/Raid.toml")), "raid");
    }

    #[test]
    fn a_linked_config_stays_where_it_is() {
        let root = tempfile::tempdir().unwrap();
        let (from, to) = (root.path().join("old"), root.path().join("new"));
        fs::create_dir(&from).unwrap();
        fs::write(root.path().join("dotfile"), "config").unwrap();
        std::os::unix::fs::symlink("../dotfile", from.join("config.toml")).unwrap();
        assert!(move_config(&from, &to).is_empty());
        assert_eq!(read(&from.join("config.toml")), "config");
        assert!(!to.join("config.toml").exists());
    }

    #[test]
    fn a_failed_move_keeps_everything_and_is_told() {
        let root = tempfile::tempdir().unwrap();
        let (from, to) = (root.path().join("old"), root.path().join("new"));
        fill(&from);
        fs::create_dir(&to).unwrap();
        set_mode(&to, 0o555);
        let problems = move_config(&from, &to);
        set_mode(&to, 0o755);
        assert_eq!(problems.len(), 3);
        assert_whole(&from);
        assert_eq!(fs::read_dir(&to).unwrap().count(), 0);
    }

    #[test]
    fn move_by_copy_keeps_modes_and_drops_the_original() {
        let root = tempfile::tempdir().unwrap();
        let (from, to) = (root.path().join("old"), root.path().join("new"));
        fill(&from);
        // What a move that was cut short left
        fs::create_dir(root.path().join("new.moving")).unwrap();
        fs::write(root.path().join("new.moving/half.toml"), "ha").unwrap();
        move_by_copy(&from, &to).unwrap();
        assert_whole(&to);
        assert!(!to.join("half.toml").exists());
        assert!(!from.exists());
    }

    #[test]
    fn move_by_copy_that_fails_halfway_keeps_the_original() {
        let root = tempfile::tempdir().unwrap();
        let (from, to) = (root.path().join("old"), root.path().join("new"));
        fill(&from);
        fs::write(from.join("profiles/Solo.toml"), "solo").unwrap();
        set_mode(&from.join("profiles/Solo.toml"), 0o000);
        let moved = move_by_copy(&from, &to);
        set_mode(&from.join("profiles/Solo.toml"), 0o644);
        assert!(moved.is_err());
        assert_whole(&from);
        assert_eq!(read(&from.join("profiles/Solo.toml")), "solo");
        assert!(!to.exists() && !root.path().join("new.moving").exists());
    }

    #[test]
    fn remove_parsed_takes_only_fights() {
        let root = tempfile::tempdir().unwrap();
        let data = root.path().join("data");
        fs::create_dir_all(data.join("combat_1.txt")).unwrap();
        fs::write(data.join("combat_1.txt/0001.parquet"), "x").unwrap();
        remove_parsed(&data);
        assert!(!data.exists());

        fs::create_dir_all(data.join("combat_2.txt")).unwrap();
        fs::write(data.join("combat_2.txt/0001.parquet"), "x").unwrap();
        fs::write(data.join("combat_3.txt.zst"), "archived").unwrap();
        remove_parsed(&data);
        assert!(!data.join("combat_2.txt").exists());
        assert_eq!(read(&data.join("combat_3.txt.zst")), "archived");
        remove_parsed(&root.path().join("missing"));
    }
}
