//! The only way to the player's `definitions/effects.toml`. Loading it can migrate and write it, so readers lock too.

use std::path::Path;
use std::sync::Mutex;

use baras_engine::effects::{DefinitionSet, UserEffects, UserEffectsError};

use crate::state::MutexExt;

static FILE: Mutex<()> = Mutex::new(());

pub(crate) fn load_user_effects(path: &Path, bundled: &DefinitionSet) -> Result<UserEffects, UserEffectsError> {
    let _file = FILE.locked();
    UserEffects::load(path, bundled)
}

/// Saved only when `change` succeeds. `change` must not load or edit the file itself: the lock is held
pub(crate) fn edit_user_effects<T>(
    path: &Path,
    bundled: &DefinitionSet,
    change: impl FnOnce(&mut UserEffects) -> Result<T, String>,
) -> Result<T, String> {
    let _file = FILE.locked();
    let mut user = UserEffects::load(path, bundled).map_err(|e| e.to_string())?;
    let out = change(&mut user)?;
    user.save(path).map_err(|e| e.to_string())?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use baras_engine::effects::parse_effect_definitions;

    #[test]
    fn edits_at_the_same_time_all_stay() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("effects.toml");
        let bundled = DefinitionSet::new();
        let probe = parse_effect_definitions(
            r#"
            version = 1
            [[effect]]
            id = "probe"
            name = "Probe"
            duration_secs = 20.0
            [effect.trigger]
            type = "effect_applied"
            effects = [42]
            "#,
        )
        .unwrap()
        .effects
        .remove(0);

        let start = std::sync::Barrier::new(8);
        std::thread::scope(|s| {
            for n in 0..8 {
                let (mut def, path, bundled, start) = (probe.clone(), &path, &bundled, &start);
                def.id = format!("probe_{n}");
                s.spawn(move || {
                    start.wait();
                    edit_user_effects(path, bundled, |user| user.upsert(&def, None).map_err(|e| e.to_string()))
                        .unwrap();
                });
            }
        });

        let user = load_user_effects(&path, &bundled).unwrap();
        assert!((0..8).all(|n| user.contains(&format!("probe_{n}"))));

        let refused = edit_user_effects(&path, &bundled, |user| {
            user.remove("probe_0");
            Err::<(), _>("no".to_string())
        });
        assert!(refused.is_err());
        assert!(load_user_effects(&path, &bundled).unwrap().contains("probe_0"));
    }
}
