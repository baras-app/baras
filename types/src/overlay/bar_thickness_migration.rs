//! One-time fold of the old metric Bar Thickness into each overlay's scale.

use super::kind::MetricType;
use super::settings::OverlaySettings;

impl OverlaySettings {
    /// Thickness multiplied the bar height on top of the scale. Each metric
    /// overlay (and Challenges) that had one other than 100% gets it multiplied
    /// into its scale, and its font scale divided by it, so bars and row text
    /// keep their size; titles and padding follow the new scale.
    /// Idempotent: the legacy fields are consumed and never written back.
    pub(super) fn migrate_bar_thickness(&mut self) {
        let global = self.legacy_metric_bar_thickness.take();
        for a in self.default_appearances.values_mut() {
            a.overrides.legacy_bar_thickness = None;
        }
        for key in MetricType::keys().chain(["challenges"]) {
            let own = self
                .appearances
                .get_mut(key)
                .and_then(|a| a.overrides.legacy_bar_thickness.take());
            let thickness = own.or(global).unwrap_or(1.0).clamp(0.3, 2.0);
            if thickness == 1.0 {
                continue;
            }
            if let Some(scale) = self.list_scale(key) {
                self.set_list_scale(key, scale * thickness);
            }
            let font_scale = (self.frame_style_for(key).font_scale / thickness).clamp(0.3, 3.0);
            self.frame_overrides.entry(key.to_string()).or_default().font_scale = Some(font_scale);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MAX_LIST_SCALE;

    const OLD: &str = r#"
metric_scaling_factor = 1.5

[scales]
dps = 1.0
hps = 2.0
tps = 1.0

[appearances.tps.overrides]
scaling_factor = 1.0
"#;

    #[test]
    fn thickness_folds_into_scale_and_font() {
        let mut s: OverlaySettings = toml::from_str(OLD).unwrap();
        s.migrate_legacy();
        assert_eq!(s.scales["dps"], 1.5);
        assert_eq!(s.scales["hps"], 3.0);
        // Its own override was 100%
        assert_eq!(s.scales["tps"], 1.0);
        assert!((s.frame_style_for("dps").font_scale - 1.0 / 1.5).abs() < 1e-6);
        assert_eq!(s.frame_style_for("tps").font_scale, 1.0);

        // Legacy fields are never written back, so a second load changes nothing
        let saved = toml::to_string(&s).unwrap();
        assert!(!saved.contains("scaling_factor"));
        let mut again: OverlaySettings = toml::from_str(&saved).unwrap();
        again.migrate_legacy();
        assert_eq!(again.scales, s.scales);
        assert_eq!(again.frame_overrides, s.frame_overrides);
    }

    #[test]
    fn extreme_thickness_stays_in_bounds_and_default_is_untouched() {
        let mut s: OverlaySettings = toml::from_str("metric_scaling_factor = 2.0\n[scales]\ndps = 3.0").unwrap();
        s.migrate_legacy();
        assert_eq!(s.scales["dps"], MAX_LIST_SCALE);
        assert!(s.frame_style_for("dps").font_scale >= 0.3);

        let mut plain = OverlaySettings::default();
        let before = plain.clone();
        plain.migrate_legacy();
        assert_eq!(plain.scales, before.scales);
        assert!(plain.frame_overrides.is_empty());
    }
}
