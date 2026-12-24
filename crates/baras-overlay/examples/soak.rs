//! Creates and drops one overlay over and over, the way hiding and showing the
//! overlays does, and prints the process memory before and after. A leak in an
//! overlay's teardown shows up as memory that keeps climbing.
//!
//! Run with: cargo run --release -p baras-overlay --example soak -- [CYCLES]

use baras_core::context::TimerOverlayConfig;
use baras_overlay::{Overlay, OverlayConfig, PlatformError, TimerOverlay};

/// Resident memory in KiB and the number of overlay pixel buffers still mapped
fn memory() -> (u64, usize) {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let rss = status
        .lines()
        .find_map(|line| line.strip_prefix("VmRSS:"))
        .and_then(|kb| kb.trim().trim_end_matches(" kB").parse().ok())
        .unwrap_or(0);
    let maps = std::fs::read_to_string("/proc/self/maps").unwrap_or_default();
    let buffers = maps.lines().filter(|line| line.contains("overlay-buffer")).count();
    (rss, buffers)
}

fn cycle() -> Result<(), PlatformError> {
    let window = OverlayConfig {
        width: 390,
        height: 240,
        namespace: "baras-soak".into(),
        ..Default::default()
    };
    let mut overlay = TimerOverlay::new(window, TimerOverlayConfig::default(), "Timers")?;
    for _ in 0..3 {
        overlay.poll_events();
        overlay.render();
    }
    Ok(())
}

fn main() -> Result<(), PlatformError> {
    let cycles: usize = std::env::args().nth(1).and_then(|n| n.parse().ok()).unwrap_or(200);

    // The first overlay fills one-time caches (fonts, glyphs); measure from the second
    cycle()?;
    let (start_rss, _) = memory();
    for _ in 0..cycles {
        cycle()?;
    }
    let (end_rss, buffers) = memory();

    let growth = end_rss as i64 - start_rss as i64;
    println!(
        "{cycles} cycles: RSS {start_rss} -> {end_rss} KiB ({growth:+} KiB, {:+.1} KiB per cycle), {buffers} buffers still mapped",
        growth as f64 / cycles as f64
    );
    Ok(())
}
