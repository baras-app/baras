//! One-time fold of the metric Bar Corner Radius into the shared bar radius.

use super::kind::MetricType;
use super::settings::{METRIC_STYLE_KEY, OverlaySettings};

impl OverlaySettings {
    /// Meters had a radius of their own beside the one every other bar used.
    /// The global metric value becomes a metric layer override where it
    /// differed, and each overlay's own value an override where it differs
    /// from what the overlay now resolves to.
    /// Idempotent: the legacy fields are consumed and never written back.
    pub(super) fn migrate_bar_radius(&mut self) {
        if let Some(radius) = self.legacy_metric_bar_radius.take()
            && radius != self.frame_style_for(METRIC_STYLE_KEY).element_radius
        {
            self.frame_overrides
                .entry(METRIC_STYLE_KEY.to_string())
                .or_default()
                .element_radius = Some(radius);
        }
        for a in self.default_appearances.values_mut() {
            a.legacy_bar_radius = None;
        }
        for key in MetricType::keys().chain(["challenges"]) {
            let Some(radius) = self.appearances.get_mut(key).and_then(|a| a.legacy_bar_radius.take()) else {
                continue;
            };
            if radius != self.frame_style_for(key).element_radius {
                self.frame_overrides.entry(key.to_string()).or_default().element_radius = Some(radius);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OLD: &str = r#"
metric_bar_radius = 6.0

[frame_style]
element_radius = 2.0

[appearances.hps]
bar_radius = 0.0

[appearances.tps]
bar_radius = 6.0
"#;

    #[test]
    fn metric_radius_moves_to_layer_and_overrides() {
        let mut s: OverlaySettings = toml::from_str(OLD).unwrap();
        s.migrate_legacy();
        assert_eq!(s.frame_style_for("dps").element_radius, 6.0);
        assert_eq!(s.frame_style_for("hps").element_radius, 0.0);
        assert_eq!(s.frame_style_for("tps").element_radius, 6.0);
        assert_eq!(s.frame_style_for("timers_a").element_radius, 2.0);
        // Same as the layer, so no override of its own
        assert!(s.frame_overrides.get("tps").is_none_or(|o| o.element_radius.is_none()));

        let saved = toml::to_string(&s).unwrap();
        assert!(!saved.contains("bar_radius"));
        let mut again: OverlaySettings = toml::from_str(&saved).unwrap();
        again.migrate_legacy();
        assert_eq!(again.frame_overrides, s.frame_overrides);
    }

    #[test]
    fn matching_radius_adds_no_layer() {
        let mut s: OverlaySettings = toml::from_str("metric_bar_radius = 2.0").unwrap();
        s.migrate_legacy();
        assert!(
            s.frame_overrides
                .get(METRIC_STYLE_KEY)
                .is_none_or(|o| o.element_radius.is_none())
        );
    }
}
