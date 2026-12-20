//! Reset Style for the tabs laid out by purpose.

use baras_types::OverlayType;

use crate::types::{EffectsConfig, OverlaySettings};

/// Put one overlay's page back to defaults: its own options and its overrides
/// of the Global tab. Its scale and position are kept.
pub(super) fn reset_style(s: &mut OverlaySettings, key: &str) {
    match OverlayType::from_config_key(key) {
        Some(OverlayType::Metric(_)) => {
            let default = s.default_appearances.get(key).cloned().unwrap_or_default();
            s.appearances.insert(key.to_string(), default);
        }
        Some(OverlayType::EffectsA) => s.effects_a = EffectsConfig::default(),
        Some(OverlayType::EffectsB) => s.effects_b = EffectsConfig::default(),
        Some(OverlayType::EffectsC) => s.effects_c = EffectsConfig::default(),
        _ => return,
    }
    s.frame_overrides.remove(key);
}
