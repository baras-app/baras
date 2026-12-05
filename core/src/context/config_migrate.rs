//! One-time moves of settings out of their old places in `config.toml`

use baras_types::OverlayBehavior;

/// The visibility flags from their old home in `overlay_settings`; `None` once `overlay_behavior` exists.
pub fn legacy_behavior(raw: &toml::Table) -> Option<OverlayBehavior> {
    if raw.contains_key("overlay_behavior") {
        return None;
    }
    let old = raw.get("overlay_settings")?.as_table()?;
    let flag = |key: &str, default: bool| old.get(key).and_then(toml::Value::as_bool).unwrap_or(default);
    Some(OverlayBehavior {
        overlays_visible: flag("overlays_visible", true),
        hide_when_not_live: flag("hide_when_not_live", false),
        hide_during_conversations: flag("hide_during_conversations", false),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_behavior_reads_old_flags() {
        let raw: toml::Table =
            toml::from_str("[overlay_settings]\nhide_when_not_live = true\noverlays_visible = false\n").unwrap();
        assert_eq!(
            legacy_behavior(&raw),
            Some(OverlayBehavior {
                overlays_visible: false,
                hide_when_not_live: true,
                hide_during_conversations: false
            })
        );
        let migrated: toml::Table = toml::from_str("[overlay_behavior]\noverlays_visible = true\n").unwrap();
        assert_eq!(legacy_behavior(&migrated), None);
    }
}
