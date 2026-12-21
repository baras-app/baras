//! One-time move of Tinted Bar Track and the metric Show Background Bar
//! toggles into `FrameStyle::bar_track`.

use super::kind::MetricType;
use super::settings::{METRIC_STYLE_KEY, OverlaySettings};
use crate::frame_style::BarTrack;

impl OverlaySettings {
    /// Tinting won over Show Background Bar, and only metric bars could hide
    /// their track. The global track is Tinted or Dark as other bars drew; the
    /// metric layer holds what metric overlays showed, and a metric overlay (or
    /// Challenges) whose own toggle drew something else gets an override.
    /// Idempotent: runs only for a config with the old toggle, which is consumed
    /// with the other legacy fields and never written back.
    pub(super) fn migrate_bar_track(&mut self) {
        let tint = self.frame_style.legacy_bar_track_tint.take();
        let metric_toggle = self.legacy_metric_show_background_bar.take();
        let metric = metric_toggle.unwrap_or(false);
        for a in self.default_appearances.values_mut() {
            a.overrides.legacy_show_background_bar = None;
        }
        // Configs from before v2026.12.15 lack the tint but always saved the metric toggle
        let Some(tint) = tint.or(metric_toggle.is_some().then_some(false)) else {
            return;
        };
        let track = |show: bool| match (tint, show) {
            (true, _) => BarTrack::Tinted,
            (false, true) => BarTrack::Dark,
            (false, false) => BarTrack::None,
        };
        self.frame_style.bar_track = track(true);
        let layer = self.frame_overrides.entry(METRIC_STYLE_KEY.to_string()).or_default();
        layer.bar_track = (track(metric) != track(true)).then(|| track(metric));
        for key in MetricType::keys().chain(["challenges"]) {
            let own = self
                .appearances
                .get_mut(key)
                .and_then(|a| a.overrides.legacy_show_background_bar.take());
            if let Some(show) = own
                && track(show) != self.frame_style_for(key).bar_track
            {
                self.frame_overrides.entry(key.to_string()).or_default().bar_track = Some(track(show));
            }
        }
        if self.frame_overrides.get(METRIC_STYLE_KEY).is_some_and(|o| o.is_empty()) {
            self.frame_overrides.remove(METRIC_STYLE_KEY);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_tracks_keep_their_look() {
        let old = "metric_show_background_bar = true\n[frame_style]\nbar_track_tint = false\n[appearances.dps.overrides]\nshow_background_bar = false\n";
        let mut s: OverlaySettings = toml::from_str(old).unwrap();
        s.migrate_legacy();
        assert_eq!(s.frame_style.bar_track, BarTrack::Dark);
        assert_eq!(s.frame_overrides[METRIC_STYLE_KEY].bar_track, None);
        assert_eq!(s.frame_style_for("timers_a").bar_track, BarTrack::Dark);
        assert_eq!(s.frame_style_for("dps").bar_track, BarTrack::None);
        assert_eq!(s.frame_style_for("hps").bar_track, BarTrack::Dark);

        let saved = toml::to_string(&s).unwrap();
        assert!(!saved.contains("show_background_bar"), "{saved}");
        let mut again: OverlaySettings = toml::from_str(&saved).unwrap();
        again.migrate_legacy();
        assert_eq!(again.frame_style, s.frame_style);
        assert_eq!(again.frame_overrides, s.frame_overrides);
    }

    #[test]
    fn configs_before_tint_still_migrate() {
        let old = "metric_show_background_bar = false\n[frame_style]\nopacity = 180\n";
        let mut s: OverlaySettings = toml::from_str(old).unwrap();
        s.migrate_legacy();
        assert_eq!(s.frame_style_for("timers_a").bar_track, BarTrack::Dark);
        assert_eq!(s.frame_style_for("dps").bar_track, BarTrack::None);
    }

    #[test]
    fn tint_wins_over_hidden_metric_tracks() {
        let old = "[frame_style]\nbar_track_tint = true\n[appearances.dps.overrides]\nshow_background_bar = false\n";
        let mut s: OverlaySettings = toml::from_str(old).unwrap();
        s.migrate_legacy();
        assert_eq!(s.frame_style.bar_track, BarTrack::Tinted);
        assert_eq!(s.frame_style_for("dps").bar_track, BarTrack::Tinted);
        assert!(s.frame_overrides.values().all(|o| o.bar_track.is_none()));
    }

    #[test]
    fn metric_content_opacity_moves_to_the_layer() {
        let mut s: OverlaySettings = toml::from_str("metric_content_opacity = 128\n").unwrap();
        s.migrate_legacy();
        assert_eq!(s.frame_style_for("dps").content_opacity, 128);
        assert_eq!(s.frame_style_for("challenges").content_opacity, 128);
        assert_eq!(s.frame_style_for("timers_a").content_opacity, 255);
        let saved = toml::to_string(&s).unwrap();
        assert!(!saved.contains("metric_content_opacity"));
    }

    #[test]
    fn bar_outline_keeps_the_border_color() {
        let old =
            "[frame_style]\nborder_color = [1, 2, 3, 255]\n[frame_overrides.dps]\nborder_color = [9, 9, 9, 255]\n";
        let mut s: OverlaySettings = toml::from_str(old).unwrap();
        s.migrate_legacy();
        assert_eq!(s.frame_style_for("hps").bar_outline_color, Some([1, 2, 3, 255]));
        assert_eq!(s.frame_style_for("dps").bar_outline_color, Some([9, 9, 9, 255]));

        // Changed later, it stays independent of the border
        s.frame_style.border_color = [5, 5, 5, 255];
        let mut again: OverlaySettings = toml::from_str(&toml::to_string(&s).unwrap()).unwrap();
        again.migrate_legacy();
        assert_eq!(again.frame_style.bar_outline_color, Some([1, 2, 3, 255]));
    }

    #[test]
    fn hidden_metric_tracks_go_to_the_layer() {
        let old = "[frame_style]\nbar_track_tint = false\n";
        let mut s: OverlaySettings = toml::from_str(old).unwrap();
        s.migrate_legacy();
        assert_eq!(s.frame_style_for("timers_a").bar_track, BarTrack::Dark);
        assert_eq!(s.frame_style_for("dps").bar_track, BarTrack::None);
        assert_eq!(s.frame_overrides[METRIC_STYLE_KEY].bar_track, Some(BarTrack::None));
    }
}
