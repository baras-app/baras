use std::sync::atomic::{AtomicU8, Ordering};

use tiny_skia::Color;

// ─────────────────────────────────────────────────────────────────────────
// Color Vision
// ─────────────────────────────────────────────────────────────────────────

/// The app's color vision mode, shared by every overlay thread. Remaps the
/// colors below that carry meaning (damage vs healing, alerts) to the same
/// hues as the main window's `color-vision.css`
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

/// An opaque color: `standard`, or its remap under the active vision mode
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
pub fn transparent() -> Color {
    Color::from_rgba8(0, 0, 0, 0)
}

#[inline]
pub fn black() -> Color {
    Color::from_rgba8(0, 0, 0, 255)
}

#[inline]
pub fn white() -> Color {
    Color::from_rgba8(255, 255, 255, 255)
}

#[inline]
pub fn red() -> Color {
    Color::from_rgba8(255, 0, 0, 255)
}

#[inline]
pub fn green() -> Color {
    Color::from_rgba8(0, 255, 0, 255)
}

#[inline]
pub fn blue() -> Color {
    Color::from_rgba8(0, 0, 255, 255)
}

#[inline]
pub fn yellow() -> Color {
    Color::from_rgba8(255, 255, 0, 255)
}

/// Darkening band behind overlay titles
#[inline]
pub fn header_band() -> Color {
    Color::from_rgba8(0, 0, 0, 110)
}

/// DPS metric background
#[inline]
pub fn dps_bar_bg() -> Color {
    Color::from_rgba8(60, 60, 60, 180)
}

/// DPS bar fill color
#[inline]
pub fn dps_bar_fill() -> Color {
    Color::from_rgba8(180, 50, 50, 255)
}

/// HPS bar fill color
#[inline]
pub fn hps_bar_fill() -> Color {
    Color::from_rgba8(50, 180, 50, 255)
}

/// Tank bar fill color
#[inline]
pub fn tank_bar_fill() -> Color {
    Color::from_rgba8(50, 100, 180, 255)
}

/// Enemy frame cell background (subtle dark panel)
#[inline]
pub fn enemy_cell_bg() -> Color {
    Color::from_rgba8(25, 25, 28, 190)
}

/// Veil over an enemy frame whose player has dropped out of the log
#[inline]
pub fn enemy_stale_dim() -> Color {
    Color::from_rgba8(0, 0, 0, 150)
}

/// HP bar fill when an enemy's class is not yet detected
#[inline]
pub fn enemy_unknown_class() -> Color {
    Color::from_rgba8(130, 130, 135, 255)
}

/// Guard highlight accent (blue border on guarded enemy frames)
#[inline]
pub fn guard_blue() -> Color {
    Color::from_rgba8(80, 150, 230, 255)
}

/// "Targeting you" alert text (enemy frames target line)
#[inline]
pub fn targeting_you_red() -> Color {
    by_vision([235, 80, 80], [239, 138, 60], [242, 112, 110])
}

/// Dimmed label color for secondary text
#[inline]
pub fn label_dim() -> Color {
    Color::from_rgba8(180, 180, 180, 255)
}

// ─────────────────────────────────────────────────────────────────────────
// Personal Stat Category Colors
// ─────────────────────────────────────────────────────────────────────────

/// Damage stat value color (red)
#[inline]
pub fn stat_damage() -> Color {
    by_vision([220, 80, 80], [232, 163, 58], [242, 112, 110])
}

/// Healing stat value color (green)
#[inline]
pub fn stat_healing() -> Color {
    by_vision([80, 200, 80], [98, 184, 236], [60, 202, 196])
}

/// Mitigation/DTPS stat value color (brownish orange)
#[inline]
pub fn stat_mitigation() -> Color {
    by_vision([210, 150, 60], [228, 140, 188], [247, 168, 200])
}

/// Threat stat value color (blue)
#[inline]
pub fn stat_threat() -> Color {
    by_vision([80, 140, 220], [236, 224, 112], [154, 166, 174])
}

/// Separator line color (subtle)
#[inline]
pub fn separator_line() -> Color {
    Color::from_rgba8(80, 80, 80, 180)
}

// ─────────────────────────────────────────────────────────────────────────
// Effect Type Colors
// ─────────────────────────────────────────────────────────────────────────

/// Debuff effect color - red
#[inline]
pub fn effect_debuff() -> Color {
    by_vision([200, 60, 60], [239, 138, 60], [242, 112, 110])
}

/// Cooldown ready state - bright light-blue
#[inline]
pub fn cooldown_ready() -> Color {
    Color::from_rgba8(100, 200, 255, 255)
}

// ─────────────────────────────────────────────────────────────────────────
// Frame/Window Colors
// ─────────────────────────────────────────────────────────────────────────

/// Frame border color
#[inline]
pub fn frame_border() -> Color {
    Color::from_rgba8(128, 128, 128, 200)
}

/// Resize indicator in corner
#[inline]
pub fn resize_indicator() -> Color {
    Color::from_rgba8(255, 255, 255, 150)
}

// ─────────────────────────────────────────────────────────────────────────
// Raid Frame Colors
// ─────────────────────────────────────────────────────────────────────────

/// Guide lines for rearrange mode
#[inline]
pub fn raid_guide() -> Color {
    Color::from_rgba8(180, 180, 180, 200)
}

/// Slot picked for a swap (rearrange mode)
#[inline]
pub fn raid_selected_slot() -> Color {
    Color::from_rgba8(80, 120, 180, 154)
}

/// Empty slot background
#[inline]
pub fn raid_empty_slot() -> Color {
    Color::from_rgba8(50, 50, 50, 98)
}

/// Empty slot text (rearrange mode)
#[inline]
pub fn raid_slot_text() -> Color {
    Color::from_rgba8(120, 180, 255, 255)
}

/// Slot number indicator
#[inline]
pub fn raid_slot_number() -> Color {
    Color::from_rgba8(120, 120, 120, 200)
}

/// Clear button in rearrange mode
#[inline]
pub fn raid_clear_button() -> Color {
    Color::from_rgba8(180, 60, 60, 220)
}

/// Overflow indicator text
#[inline]
pub fn raid_overflow() -> Color {
    Color::from_rgba8(255, 180, 100, 200)
}

/// OCR name not yet tied to a log player. Shares [`raid_overflow`]'s orange.
#[inline]
pub fn raid_name_provisional() -> Color {
    Color::from_rgba8(255, 180, 100, 255)
}

/// Name backed by a log player. Plain white — the default state carries no
/// color signal; only provisional names are tinted.
#[inline]
pub fn raid_name_confirmed() -> Color {
    Color::from_rgba8(255, 255, 255, 255)
}

// ─────────────────────────────────────────────────────────────────────────
// Health Bar Colors (contextual)
// ─────────────────────────────────────────────────────────────────────────

// ─────────────────────────────────────────────────────────────────────────
// Effect Icon Colors
// ─────────────────────────────────────────────────────────────────────────

/// Effect icon background
#[inline]
pub fn effect_icon_bg() -> Color {
    Color::from_rgba8(80, 80, 80, 150)
}

/// Effect icon border
#[inline]
pub fn effect_icon_border() -> Color {
    Color::from_rgba8(150, 150, 150, 200)
}

/// Effect bar background (inside icon)
#[inline]
pub fn effect_bar_bg() -> Color {
    Color::from_rgba8(20, 20, 20, 220)
}

/// Effect bar border
#[inline]
pub fn effect_bar_border() -> Color {
    Color::from_rgba8(60, 60, 60, 255)
}

/// Text shadow for icons
#[inline]
pub fn text_shadow() -> Color {
    Color::from_rgba8(0, 0, 0, 160)
}

/// Heavy outline for text with no solid backing: over icons, or floating over
/// the game (alerts, timers, labels beside icons)
#[inline]
pub fn text_outline_heavy() -> Color {
    Color::from_rgba8(0, 0, 0, 235)
}

/// Plate behind corner counts on icons (stacks, charges, budgets)
#[inline]
pub fn icon_badge_bg() -> Color {
    Color::from_rgba8(0, 0, 0, 165)
}

/// Countdown wipe over the dimmed part of an icon: a black veil, which dims
/// every pixel by the same factor so light and dark art both keep their contrast
#[inline]
pub fn icon_wipe_tint() -> Color {
    Color::from_rgba8(0, 0, 0, 105)
}

/// Line at the wipe front, so remaining time reads at a glance
#[inline]
pub fn icon_wipe_edge() -> Color {
    Color::from_rgba8(235, 248, 255, 235)
}

/// Yellow countdown/charge text for icons (SWTOR style)
#[inline]
pub fn icon_countdown() -> Color {
    Color::from_rgba8(255, 210, 0, 255)
}

/// Countdowns turn yellow at or below this many seconds left
const COUNTDOWN_SOON_SECS: f32 = 10.0;
/// ...and urgent at or below this many
const COUNTDOWN_URGENT_SECS: f32 = 3.0;

/// Last-seconds countdown color: red, or a hue that stays apart from the
/// yellow stage under the color vision mode
#[inline]
fn countdown_urgent() -> Color {
    by_vision([245, 85, 85], [235, 130, 190], [242, 112, 110])
}

/// Countdown text by time left (effects, DoT tracker, alerts): white, then
/// yellow, then urgent
pub fn countdown(remaining_secs: f32) -> Color {
    if remaining_secs <= COUNTDOWN_URGENT_SECS {
        countdown_urgent()
    } else if remaining_secs <= COUNTDOWN_SOON_SECS {
        icon_countdown()
    } else {
        white()
    }
}

/// Muted/inactive text
#[inline]
pub fn text_muted() -> Color {
    Color::from_rgba8(150, 150, 150, 200)
}

// ─────────────────────────────────────────────────────────────────────────
// Role Icon Colors
// ─────────────────────────────────────────────────────────────────────────
