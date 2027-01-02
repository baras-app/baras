use std::sync::atomic::{AtomicU8, Ordering};

use tiny_skia::Color;

// ─────────────────────────────────────────────────────────────────────────
// Color Vision
// ─────────────────────────────────────────────────────────────────────────

/// Shared by every overlay thread; remaps meaningful colors (damage/healing, alerts) like `color-vision.css`
static VISION: AtomicU8 = AtomicU8::new(STANDARD);
const STANDARD: u8 = 0;
const RED_GREEN: u8 = 1;
const TRITAN: u8 = 2;

/// Set from `DisplaySettings::color_vision`; unknown or empty is standard
pub fn set_color_vision(mode: &str) {
    let vision = match mode {
        "protanopia" | "deuteranopia" => RED_GREEN,
        "tritanopia" => TRITAN,
        _ => STANDARD,
    };
    VISION.store(vision, Ordering::Relaxed);
}

#[inline]
fn by_vision(standard: [u8; 3], red_green: [u8; 3], tritan: [u8; 3]) -> Color {
    let [r, g, b] = match VISION.load(Ordering::Relaxed) {
        RED_GREEN => red_green,
        TRITAN => tritan,
        _ => standard,
    };
    Color::from_rgba8(r, g, b, 255)
}

#[inline]
pub(crate) fn transparent() -> Color {
    Color::from_rgba8(0, 0, 0, 0)
}

#[inline]
pub(crate) fn white() -> Color {
    Color::from_rgba8(255, 255, 255, 255)
}

#[inline]
pub(crate) fn yellow() -> Color {
    Color::from_rgba8(255, 255, 0, 255)
}

#[inline]
pub(crate) fn header_band() -> Color {
    Color::from_rgba8(0, 0, 0, 110)
}

#[inline]
pub(crate) fn dps_bar_bg() -> Color {
    Color::from_rgba8(60, 60, 60, 180)
}

#[inline]
pub fn dps_bar_fill() -> Color {
    Color::from_rgba8(180, 50, 50, 255)
}

#[inline]
pub(crate) fn enemy_cell_bg() -> Color {
    Color::from_rgba8(25, 25, 28, 190)
}

#[inline]
pub(crate) fn enemy_stale_dim() -> Color {
    Color::from_rgba8(0, 0, 0, 150)
}

#[inline]
pub(crate) fn enemy_unknown_class() -> Color {
    Color::from_rgba8(130, 130, 135, 255)
}

#[inline]
pub(crate) fn guard_blue() -> Color {
    Color::from_rgba8(80, 150, 230, 255)
}

#[inline]
pub(crate) fn alert_red() -> Color {
    by_vision([235, 80, 80], [239, 138, 60], [242, 112, 110])
}

#[inline]
pub(crate) fn label_dim() -> Color {
    Color::from_rgba8(180, 180, 180, 255)
}

// ─────────────────────────────────────────────────────────────────────────
// Personal Stat Category Colors
// ─────────────────────────────────────────────────────────────────────────

#[inline]
pub(crate) fn stat_damage() -> Color {
    by_vision([220, 80, 80], [232, 163, 58], [242, 112, 110])
}

#[inline]
pub(crate) fn stat_healing() -> Color {
    by_vision([80, 200, 80], [98, 184, 236], [60, 202, 196])
}

#[inline]
pub(crate) fn stat_mitigation() -> Color {
    by_vision([210, 150, 60], [228, 140, 188], [247, 168, 200])
}

#[inline]
pub(crate) fn stat_threat() -> Color {
    by_vision([80, 140, 220], [236, 224, 112], [154, 166, 174])
}

#[inline]
pub(crate) fn separator_line() -> Color {
    Color::from_rgba8(80, 80, 80, 180)
}

// ─────────────────────────────────────────────────────────────────────────
// Effect Type Colors
// ─────────────────────────────────────────────────────────────────────────

#[inline]
pub(crate) fn cooldown_ready() -> Color {
    Color::from_rgba8(100, 200, 255, 255)
}

// ─────────────────────────────────────────────────────────────────────────
// Frame/Window Colors
// ─────────────────────────────────────────────────────────────────────────

#[inline]
pub(crate) fn frame_border() -> Color {
    Color::from_rgba8(128, 128, 128, 200)
}

#[inline]
pub(crate) fn resize_indicator() -> Color {
    Color::from_rgba8(255, 255, 255, 150)
}

// ─────────────────────────────────────────────────────────────────────────
// Raid Frame Colors
// ─────────────────────────────────────────────────────────────────────────

#[inline]
pub(crate) fn raid_guide() -> Color {
    Color::from_rgba8(180, 180, 180, 200)
}

#[inline]
pub(crate) fn raid_selected_slot() -> Color {
    Color::from_rgba8(80, 120, 180, 154)
}

#[inline]
pub(crate) fn raid_empty_slot() -> Color {
    Color::from_rgba8(50, 50, 50, 98)
}

#[inline]
pub(crate) fn raid_slot_text() -> Color {
    Color::from_rgba8(120, 180, 255, 255)
}

#[inline]
pub(crate) fn raid_slot_number() -> Color {
    Color::from_rgba8(120, 120, 120, 200)
}

#[inline]
pub(crate) fn raid_clear_button() -> Color {
    Color::from_rgba8(180, 60, 60, 220)
}

#[inline]
pub(crate) fn raid_button_bg() -> Color {
    Color::from_rgba8(20, 24, 32, 150)
}

#[inline]
pub(crate) fn raid_button_ink() -> Color {
    Color::from_rgba8(226, 232, 240, 230)
}

#[inline]
pub(crate) fn raid_message_bg() -> Color {
    Color::from_rgba8(20, 24, 32, 225)
}

#[inline]
pub(crate) fn raid_name_provisional() -> Color {
    Color::from_rgba8(255, 180, 100, 255)
}

// ─────────────────────────────────────────────────────────────────────────
// Effect Icon Colors
// ─────────────────────────────────────────────────────────────────────────

#[inline]
pub(crate) fn effect_icon_bg() -> Color {
    Color::from_rgba8(80, 80, 80, 150)
}

#[inline]
pub(crate) fn effect_icon_border() -> Color {
    Color::from_rgba8(150, 150, 150, 200)
}

#[inline]
pub(crate) fn effect_bar_bg() -> Color {
    Color::from_rgba8(20, 20, 20, 220)
}

#[inline]
pub(crate) fn effect_bar_border() -> Color {
    Color::from_rgba8(60, 60, 60, 255)
}

pub(crate) const TEXT_SHADOW_ALPHA: u8 = 160;

pub(crate) const HEAVY_OUTLINE_ALPHA: u8 = 235;

#[inline]
pub(crate) fn text_outline_heavy() -> Color {
    Color::from_rgba8(0, 0, 0, HEAVY_OUTLINE_ALPHA)
}

#[inline]
pub(crate) fn icon_badge_bg() -> Color {
    Color::from_rgba8(0, 0, 0, 165)
}

/// A black veil dims every pixel by the same factor, so light and dark art keep contrast
#[inline]
pub(crate) fn icon_wipe_tint() -> Color {
    Color::from_rgba8(0, 0, 0, 105)
}

#[inline]
pub(crate) fn icon_wipe_edge() -> Color {
    Color::from_rgba8(235, 248, 255, 235)
}

#[inline]
pub(crate) fn icon_countdown() -> Color {
    Color::from_rgba8(255, 210, 0, 255)
}

/// Seconds until an effect's max: orange once a refresh can't extend it
pub(crate) fn max_time(is_at_max: bool) -> Color {
    if is_at_max {
        by_vision([255, 140, 40], [255, 150, 60], [255, 120, 110])
    } else {
        Color::from_rgba8(170, 200, 235, 255)
    }
}

const COUNTDOWN_SOON_SECS: f32 = 10.0;
const COUNTDOWN_URGENT_SECS: f32 = 3.0;

/// Red, or a hue apart from the yellow stage under the color vision mode
#[inline]
fn countdown_urgent() -> Color {
    by_vision([245, 85, 85], [235, 130, 190], [242, 112, 110])
}

pub fn countdown(remaining_secs: f32) -> Color {
    if remaining_secs <= COUNTDOWN_URGENT_SECS {
        countdown_urgent()
    } else if remaining_secs <= COUNTDOWN_SOON_SECS {
        icon_countdown()
    } else {
        white()
    }
}

#[inline]
pub(crate) fn text_muted() -> Color {
    Color::from_rgba8(150, 150, 150, 200)
}
