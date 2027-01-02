//! What a settings save changes. Only that is sent: the whole config would undo what was saved since the page read it

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::AppConfig;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConfigEdit {
    /// The active one when the page read the config: `overlay_settings` are those of the active profile
    profile: Option<String>,
    changes: Vec<Change>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Change {
    /// The fields and map keys to it
    path: Vec<String>,
    to: Edit,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
enum Edit {
    /// Lists are replaced as a whole
    Set(Value),
    Remove,
}

impl ConfigEdit {
    pub fn between(before: &AppConfig, after: &AppConfig) -> Result<Self, String> {
        let mut changes = Vec::new();
        compare(&to_json(before)?, &to_json(after)?, &mut Vec::new(), &mut changes);
        Ok(Self {
            profile: before.active_profile_name.clone(),
            changes,
        })
    }

    /// `current` may have changed since the page read it
    pub fn apply(self, current: &AppConfig) -> Result<AppConfig, String> {
        let is_switched = self.profile != current.active_profile_name;
        let mut json = to_json(current)?;
        for change in self.changes {
            if is_switched && change.path.first().is_some_and(|field| field == "overlay_settings") {
                continue;
            }
            change.apply(&mut json)?;
        }
        let mut edited: AppConfig = serde_json::from_value(json).map_err(|e| e.to_string())?;
        edited.keep_backend_owned(current);
        Ok(edited)
    }
}

impl Change {
    fn apply(self, config: &mut Value) -> Result<(), String> {
        let Some((last, parents)) = self.path.split_last() else {
            return Err("a change without a field".to_string());
        };
        let not_an_object = || format!("{} can't be changed any more", self.path.join("."));
        let mut at = config;
        for field in parents {
            let object = at.as_object_mut().ok_or_else(not_an_object)?;
            at = object.entry(field).or_insert_with(|| Value::Object(Map::new()));
        }
        let object = at.as_object_mut().ok_or_else(not_an_object)?;
        match self.to {
            Edit::Set(value) => object.insert(last.clone(), value),
            Edit::Remove => object.remove(last),
        };
        Ok(())
    }
}

fn to_json(config: &AppConfig) -> Result<Value, String> {
    serde_json::to_value(config).map_err(|e| e.to_string())
}

fn compare(before: &Value, after: &Value, path: &mut Vec<String>, changes: &mut Vec<Change>) {
    if before == after {
        return;
    }
    let (Value::Object(old), Value::Object(new)) = (before, after) else {
        changes.push(Change {
            path: path.clone(),
            to: Edit::Set(after.clone()),
        });
        return;
    };
    for (key, value) in new {
        path.push(key.clone());
        match old.get(key) {
            Some(was) => compare(was, value, path, changes),
            None => changes.push(Change {
                path: path.clone(),
                to: Edit::Set(value.clone()),
            }),
        }
        path.pop();
    }
    for key in old.keys().filter(|key| !new.contains_key(*key)) {
        path.push(key.clone());
        changes.push(Change {
            path: path.clone(),
            to: Edit::Remove,
        });
        path.pop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{OverlayAppearanceConfig, OverlayProfile};

    fn config() -> AppConfig {
        let mut config = AppConfig::with_log_directory("/logs".into());
        config.hotkeys.toggle_visibility = Some("Ctrl+1".into());
        let dps = OverlayAppearanceConfig::default_for_type("dps");
        config.overlay_settings.appearances.insert("dps".into(), dps);
        config.profiles = vec![
            OverlayProfile::new("A".into(), config.overlay_settings.clone()),
            OverlayProfile::new("B".into(), Default::default()),
        ];
        config.active_profile_name = Some("A".into());
        config
    }

    /// As the page does it: through JSON
    fn edit(before: &AppConfig, change: impl FnOnce(&mut AppConfig)) -> ConfigEdit {
        let mut after = before.clone();
        change(&mut after);
        let edit = ConfigEdit::between(before, &after).unwrap();
        serde_json::from_str(&serde_json::to_string(&edit).unwrap()).unwrap()
    }

    fn json(config: &AppConfig) -> Value {
        to_json(config).unwrap()
    }

    #[test]
    fn two_saves_of_one_read_both_last() {
        let read = config();
        let first = edit(&read, |c| {
            c.alacrity_percent = 12.3;
            c.overlay_settings.scales.insert("dps".into(), 1.5);
        });
        let second = edit(&read, |c| {
            c.show_log_ids = true;
            c.overlay_settings.scales.insert("hps".into(), 0.7);
        });
        let saved = second.apply(&first.apply(&read).unwrap()).unwrap();

        let mut expected = read;
        expected.alacrity_percent = 12.3;
        expected.show_log_ids = true;
        expected.overlay_settings.scales.insert("dps".into(), 1.5);
        expected.overlay_settings.scales.insert("hps".into(), 0.7);
        assert_eq!(json(&saved), json(&expected));
    }

    #[test]
    fn values_and_map_entries_can_go_away() {
        let read = config();
        let saved = edit(&read, |c| {
            c.hotkeys.toggle_visibility = None;
            c.overlay_settings.appearances.remove("dps");
        })
        .apply(&read)
        .unwrap();
        assert_eq!(saved.hotkeys.toggle_visibility, None);
        assert!(!saved.overlay_settings.appearances.contains_key("dps"));
    }

    #[test]
    fn a_layout_is_not_saved_into_another_profile() {
        let read = config();
        let edit = edit(&read, |c| {
            c.overlay_settings.overlay_font_family = "a-layout".into();
            c.alacrity_percent = 1.0;
        });
        let mut switched = read;
        switched.active_profile_name = Some("B".into());
        switched.overlay_settings.overlay_font_family = "b-layout".into();
        let saved = edit.apply(&switched).unwrap();
        assert_eq!(saved.overlay_settings.overlay_font_family, "b-layout");
        assert_eq!(saved.alacrity_percent, 1.0);
    }

    #[test]
    fn what_the_backend_owns_stays() {
        let read = config();
        let edit = edit(&read, |c| {
            c.archive_directory = Some("/elsewhere".into());
            c.profiles.clear();
        });
        let saved = edit.apply(&read).unwrap();
        assert_eq!(json(&saved), json(&read));
    }

    #[test]
    fn a_change_that_no_longer_fits_is_refused() {
        let read = config();
        let change = Change {
            path: vec!["log_directory".into(), "x".into()],
            to: Edit::Remove,
        };
        assert!(change.apply(&mut json(&read)).is_err());
    }
}
