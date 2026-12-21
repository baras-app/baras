//! One-time fold of the old metric Bar Thickness into each overlay's scale.

use super::kind::MetricType;
use super::settings::{METRIC_STYLE_KEY, OverlaySettings};

impl OverlaySettings {
    /// Thickness multiplied the bar height on top of the scale. Each metric
    /// overlay (and Challenges) that had one other than 100% gets it multiplied
    /// into its scale, and its font scale divided by it, so bars and row text
    /// keep their size; titles and padding follow the new scale. The global
    /// thickness divides the metric layer's font scale (its own, else the
    /// global one); only an overlay with
    /// its own thickness or font scale gets its own.
    /// Idempotent: the legacy fields are consumed and never written back.
    pub(super) fn migrate_bar_thickness(&mut self) {
        let clamp = |t: f32| t.clamp(0.3, 2.0);
        let global = clamp(self.legacy_metric_bar_thickness.take().unwrap_or(1.0));
        for a in self.default_appearances.values_mut() {
            a.overrides.legacy_bar_thickness = None;
        }
        // Read before the layer is rewritten: overlays without their own font scale inherit it
        let layer_font = self.frame_style_for(METRIC_STYLE_KEY).font_scale;
        if global != 1.0 {
            let layer = self.frame_overrides.entry(METRIC_STYLE_KEY.to_string()).or_default();
            layer.font_scale = Some((layer_font / global).clamp(0.3, 3.0));
        }
        for key in MetricType::keys().chain(["challenges"]) {
            let own = self
                .appearances
                .get_mut(key)
                .and_then(|a| a.overrides.legacy_bar_thickness.take())
                .map(clamp);
            let thickness = own.unwrap_or(global);
            if thickness != 1.0
                && let Some(scale) = self.list_scale(key)
            {
                self.set_list_scale(key, scale * thickness);
            }
            let own_font = self.frame_overrides.get(key).and_then(|o| o.font_scale);
            if own_font.is_some() || thickness != global {
                let font_scale = (own_font.unwrap_or(layer_font) / thickness).clamp(0.3, 3.0);
                self.frame_overrides.entry(key.to_string()).or_default().font_scale = Some(font_scale);
            }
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
    fn global_thickness_divides_the_layer_font_scale() {
        let old = "metric_scaling_factor = 2.0\n[frame_overrides.metrics]\nfont_scale = 1.2\n";
        let mut s: OverlaySettings = toml::from_str(old).unwrap();
        s.migrate_legacy();
        assert_eq!(s.frame_overrides[METRIC_STYLE_KEY].font_scale, Some(0.6));
    }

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
        // The global thickness lives in the metric layer, not on every overlay
        assert!(!s.frame_overrides.contains_key("dps"));
        assert_eq!(s.frame_style_for("timers_a").font_scale, 1.0);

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
        assert_eq!(plain.frame_overrides, before.frame_overrides);
    }
}
