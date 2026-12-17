//! Time to draw one frame of two typical overlays, for comparing rendering changes without building the app.
//!
//! Run with: cargo run --release -p baras-overlay --example draw_cost -- [DIR]
//!
//! Saves the last frames to DIR when given.

use std::path::Path;
use std::time::{Duration, Instant};

use baras_core::context::{OverlayAppearanceConfig, TimerOverlayConfig};
use baras_overlay::icons::IconCache;
use baras_overlay::utils::encode_png;
use baras_overlay::{
    MetricData, MetricEntry, MetricOverlay, Overlay, OverlayConfig, OverlayData, PlatformError, TimerData, TimerEntry,
    TimerOverlay, colors,
};
use baras_types::ClassIconMode;

const FRAMES: usize = 2000;
const BARS: [(&str, f32); 5] = [
    ("Fire and Forget", 18.0),
    ("Orbs", 32.0),
    ("Tank Swap", 24.0),
    ("Six Fingers", 45.0),
    ("Beam", 12.0),
];

/// `data` gets the seconds since the start, at 30 frames per second
fn measure(name: &str, mut overlay: impl Overlay, data: impl Fn(f32) -> OverlayData) {
    let mut times = Vec::with_capacity(FRAMES);
    for frame in 0..FRAMES {
        overlay.poll_events();
        overlay.update_data(data(frame as f32 / 30.0));
        let start = Instant::now();
        overlay.render();
        times.push(start.elapsed());
        std::thread::sleep(Duration::from_millis(1));
    }
    times.sort_unstable();
    println!("{name}: {} us per frame", times[FRAMES / 2].as_micros());

    if let Some(dir) = std::env::args().nth(1) {
        let pixels = overlay.frame_mut().window_mut().snapshot_rgba().expect("pixels");
        let png = encode_png(overlay.frame().width(), overlay.frame().height(), pixels).expect("png");
        std::fs::write(Path::new(&dir).join(format!("{name}.png")), png).expect("image");
    }
}

fn window(width: u32, height: u32) -> OverlayConfig {
    OverlayConfig {
        width,
        height,
        namespace: "baras-draw-cost".into(),
        ..Default::default()
    }
}

fn main() -> Result<(), PlatformError> {
    let config = TimerOverlayConfig {
        bar_gradient: true,
        ..Default::default()
    };
    let overlay = TimerOverlay::new(window(390, 240), config, "Timers")?;

    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../icons");
    let csv = dir.join("icons.csv");
    let cache = IconCache::new(&csv, &dir.join("icons.zip"), BARS.len()).expect("icons");
    let text = std::fs::read_to_string(&csv).expect("icons.csv");
    let ids = text.lines().filter_map(|line| line.split(',').next()?.parse().ok());
    let icons: Vec<_> = ids
        .filter_map(|id| Some((id, cache.get_icon(id)?)))
        .take(BARS.len())
        .collect();
    measure("timers", overlay, |t| {
        let entries = BARS.iter().zip(&icons).enumerate();
        let entries = entries.map(|(i, (&(name, total), (id, icon)))| TimerEntry {
            key: i as u64,
            name: name.into(),
            remaining_secs: total - (t + i as f32 * 3.7) % total,
            total_secs: total,
            color: [80, 160, 220, 255],
            icon_ability_id: Some(*id),
            icon: Some(icon.clone()),
            upcoming: false,
            window_secs: 0.0,
            dropped: false,
            tie: 0,
        });
        OverlayData::TimersA(TimerData {
            entries: entries.collect(),
        })
    });

    let overlay = MetricOverlay::new(
        window(260, 270),
        "DPS",
        OverlayAppearanceConfig {
            bar_gradient: true,
            ..Default::default()
        },
        true,
        false,
        1.0,
        ClassIconMode::Class,
        1.0,
        false,
        false,
        0.32,
    )?;
    let classes = ["sorcerer.png", "juggernaut.png", "operative.png", "sniper.png"];
    measure("metrics", overlay, |t| {
        let entries = (0..8).map(|n| {
            // Changes twice a second, like in a fight
            let value = 25_000 - 1_100 * n as i64 + (t * 2.0).floor() as i64 * 37 % 900;
            MetricEntry {
                name: format!("Player {n}"),
                value,
                max_value: 26_000,
                total_value: value * 100,
                color: colors::dps_bar_fill(),
                split_value: None,
                total_split_value: None,
                split_color: None,
                class_icon: Some(classes[n % 4].into()),
                role: None,
                discipline_icon: None,
                class_name: None,
                display_value: None,
                display_total: None,
                player: None,
                is_local: n == 0,
                is_enemy: false,
            }
        });
        OverlayData::Metrics(MetricData {
            entries: entries.collect(),
            hide_totals: false,
        })
    });
    Ok(())
}
