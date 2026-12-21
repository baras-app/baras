//! Renders a DPS meter in each style preset to PNGs, for judging a look without the app.
//!
//! Run with: cargo run -p baras-overlay --example preset_preview -- DIR [WIDTH HEIGHT SCALE FONT_SCALE]

use std::path::Path;

use baras_overlay::utils::encode_png;
use baras_overlay::{MetricData, MetricEntry, MetricOverlay, Overlay, OverlayConfig, OverlayConfigUpdate, OverlayData};
use baras_types::{ClassColorConfig, OverlaySettings, StylePreset};

const PLAYERS: [(&str, &str, &str, i64); 8] = [
    ("Touchmebaby", "Sorcerer", "madness", 1_550_000),
    ("Spockk", "Mercenary", "arsenal", 1_350_000),
    ("Noe", "Marauder", "carnage", 1_260_000),
    ("Nerphys", "Marauder", "annihilation", 1_210_000),
    ("Chillie", "Sorcerer", "lightning", 1_190_000),
    ("Blackadam", "Assassin", "deception", 1_150_000),
    ("Hyzel", "Sniper", "virulence", 1_070_000),
    ("Path", "Powertech", "pyrotech", 1_020_000),
];

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let dir = Path::new(args.get(1).expect("DIR"));
    let num = |i: usize, d: f32| args.get(i).and_then(|a| a.parse().ok()).unwrap_or(d);
    let (width, height, scale) = (num(2, 300.0) as u32, num(3, 260.0) as u32, num(4, 1.0));
    let font_scale = args.get(5).and_then(|a| a.parse().ok());

    for preset in StylePreset::ALL {
        let mut settings = OverlaySettings::default();
        preset.apply(&mut settings);
        if let Some(f) = font_scale {
            settings.frame_style.font_scale = f;
        }
        let appearance = settings.appearances.get("dps").cloned().unwrap_or_default();
        let config = OverlayConfig {
            width,
            height,
            namespace: "baras-preset-preview".into(),
            ..Default::default()
        };
        let mut overlay = MetricOverlay::new(
            config,
            "Damage Done",
            appearance.clone(),
            false,
            false,
            settings.class_icon_mode,
            false,
        )
        .expect("window");
        overlay.update_config(OverlayConfigUpdate::Metric(
            appearance,
            false,
            false,
            settings.class_icon_mode,
            false,
            false,
            ClassColorConfig::default(),
        ));
        overlay.frame_mut().set_fixed_scale(scale);
        overlay.frame_mut().set_style(settings.frame_style_for("dps"));
        overlay.frame_mut().set_font_family(settings.font_family_for("dps"));
        let entries = PLAYERS.iter().map(|&(name, class, disc, dps)| MetricEntry {
            name: name.into(),
            value: dps,
            max_value: PLAYERS[0].3,
            total_value: dps * 207,
            color: baras_overlay::colors::dps_bar_fill(),
            split_value: None,
            total_split_value: None,
            split_color: None,
            class_icon: Some(format!("{}.png", class.to_lowercase())),
            role: None,
            discipline_icon: Some(format!("{disc}.png")),
            class_name: Some(class.into()),
            display_value: None,
            display_total: None,
            player: None,
            is_local: false,
            is_enemy: false,
        });
        overlay.update_data(OverlayData::Metrics(MetricData {
            entries: entries.collect(),
            hide_totals: false,
        }));
        overlay.render();
        let pixels = overlay.frame_mut().window_mut().snapshot_rgba().expect("pixels");
        let png = encode_png(width, height, pixels).expect("png");
        std::fs::write(dir.join(format!("{}.png", preset.label())), png).expect("image");
    }
}
