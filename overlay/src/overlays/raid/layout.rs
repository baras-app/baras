//! Raid grid geometry: slots, buttons, hit tests and window sizing for a grid change

use baras_types::RaidOverlaySettings;

use super::RaidOverlay;
use crate::platform::MonitorInfo;

/// Layout configuration for the raid grid
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RaidGridLayout {
    /// Number of columns
    pub columns: u8,
    /// Number of rows
    pub rows: u8,
}

impl RaidGridLayout {
    /// Create a layout from config-defined columns/rows
    pub fn from_config(settings: &RaidOverlaySettings) -> Self {
        Self {
            columns: settings.grid_columns.clamp(1, 6),
            rows: settings.grid_rows.clamp(1, 24),
        }
    }

    /// Total number of slots
    pub fn capacity(&self) -> u8 {
        self.columns * self.rows
    }
}

impl Default for RaidGridLayout {
    fn default() -> Self {
        Self { columns: 2, rows: 4 }
    }
}

/// Base dimensions for scaling calculations
pub(super) const BASE_WIDTH: f32 = 220.0;
pub(super) const BASE_HEIGHT: f32 = 180.0;
const BASE_PADDING: f32 = 8.0;
const DETECT_BUTTON_EDGE_OVERLAP: f32 = 2.0;
const DETECT_BUTTON_HIT_PADDING: f32 = 5.0;

pub(crate) struct RaidSlotGeometry {
    pub(crate) padding: f32,
    pub(crate) gap: f32,
    pub(crate) frame_width: f32,
    pub(crate) frame_height: f32,
}

pub(crate) fn raid_slot_geometry(
    width: u32,
    height: u32,
    layout: RaidGridLayout,
    frame_spacing: f32,
) -> RaidSlotGeometry {
    let width = width as f32;
    let height = height as f32;
    let columns = layout.columns.max(1) as f32;
    let rows = layout.rows.max(1) as f32;
    let scale = ((width / BASE_WIDTH) * (height / BASE_HEIGHT)).sqrt();
    let padding = BASE_PADDING * scale;
    let gap = frame_spacing;

    RaidSlotGeometry {
        padding,
        gap,
        frame_width: ((width - 2.0 * padding - (columns - 1.0) * gap) / columns).max(20.0),
        frame_height: ((height - 2.0 * padding - (rows - 1.0) * gap) / rows).max(20.0),
    }
}

/// The slot rectangles used by both the overlay and OCR harness.
pub fn raid_slot_rects(
    width: u32,
    height: u32,
    layout: RaidGridLayout,
    frame_spacing: f32,
) -> Vec<(u8, i32, i32, u32, u32)> {
    let geometry = raid_slot_geometry(width, height, layout, frame_spacing);
    let rows = layout.rows.max(1);
    let capacity = layout.columns.max(1).saturating_mul(rows);

    (0..capacity)
        .map(|slot| {
            let col = (slot / rows) as f32;
            let row = (slot % rows) as f32;
            let x = geometry.padding + col * (geometry.frame_width + geometry.gap);
            let y = geometry.padding + row * (geometry.frame_height + geometry.gap);
            (
                slot,
                x.round() as i32,
                y.round() as i32,
                geometry.frame_width.round().max(1.0) as u32,
                geometry.frame_height.round().max(1.0) as u32,
            )
        })
        .collect()
}

impl RaidOverlay {
    fn padding(&self) -> f32 {
        self.geometry().padding
    }

    fn gap(&self) -> f32 {
        // frame_spacing is a user-configured pixel value — use it directly
        // without scaling (unlike BASE_PADDING which is a design constant)
        self.geometry().gap
    }

    fn geometry(&self) -> RaidSlotGeometry {
        raid_slot_geometry(
            self.frame.width(),
            self.frame.height(),
            self.layout,
            self.frame_spacing(),
        )
    }

    /// Calculate frame width based on container size and column count
    pub(super) fn frame_width(&self) -> f32 {
        self.geometry().frame_width
    }

    /// Calculate frame height based on container size and row count
    pub(super) fn frame_height(&self) -> f32 {
        self.geometry().frame_height
    }

    /// Calculate the pixel bounds for a given slot (column-first ordering)
    pub(super) fn slot_bounds(&self, slot: u8) -> (f32, f32, f32, f32) {
        let col = (slot / self.layout.rows) as f32;
        let row = (slot % self.layout.rows) as f32;

        let x = self.padding() + col * (self.frame_width() + self.gap());
        let y = self.padding() + row * (self.frame_height() + self.gap());

        (x, y, self.frame_width(), self.frame_height())
    }

    pub(super) fn detect_button_bounds(&self) -> (f32, f32, f32, f32) {
        let padding = self.padding();
        let size = padding.clamp(14.0, 22.0);
        let x = (self.frame.width() as f32 - padding - DETECT_BUTTON_EDGE_OVERLAP)
            .min(self.frame.width() as f32 - size - 2.0)
            .max(2.0);
        let y = (padding - size + DETECT_BUTTON_EDGE_OVERLAP).max(2.0);
        (x, y, size, size)
    }

    pub(super) fn detect_button_hit_bounds(&self) -> (f32, f32, f32, f32) {
        let (x, y, w, h) = self.detect_button_bounds();
        let padding = self.frame.scaled(DETECT_BUTTON_HIT_PADDING).clamp(4.0, 8.0);
        let left = (x - padding).max(0.0);
        let top = (y - padding).max(0.0);
        let right = (x + w + padding).min(self.frame.width() as f32);
        let bottom = (y + h + padding).min(self.frame.height() as f32);
        (left, top, right - left, bottom - top)
    }

    pub(super) fn hit_test_detect_button(&self, px: f32, py: f32) -> bool {
        let (x, y, w, h) = self.detect_button_hit_bounds();
        px >= x && px < x + w && py >= y && py < y + h
    }

    /// Top-left corner: the far side of the overlay from the detect button,
    /// so a miss on one cannot land on the other.
    /// A labeled vertical pill rather than an "×": it must not be mistaken
    /// for the per-frame clear button. Vertically centered on the top row
    /// of frames, clear of the detect button in the corner.
    pub(super) fn clear_all_button_bounds(&self) -> (f32, f32, f32, f32) {
        let (x, _, size, _) = self.detect_button_bounds();
        let row_mid = self.padding() + self.frame_height() * 0.5;
        // Stay below the top-right frame's own "x" button, which shares this edge
        let (_, btn_y, btn_size) = self.clear_button_rect(0);
        let top = btn_y + btn_size + 2.0;
        let y = (row_mid - size * 1.7).max(top);
        let h = (size * 3.4).min(self.frame.height() as f32 - y - 2.0).max(0.0);
        (x, y, size, h)
    }

    pub(super) fn hit_test_clear_all_button(&self, px: f32, py: f32) -> bool {
        let (x, y, w, h) = self.clear_all_button_bounds();
        h >= w * 2.0 && px >= x && px < x + w && py >= y && py < y + h
    }

    /// Find which slot (if any) contains the given point
    pub(super) fn hit_test(&self, px: f32, py: f32) -> Option<u8> {
        for slot in 0..self.layout.capacity() {
            let (x, y, w, h) = self.slot_bounds(slot);
            if px >= x && px < x + w && py >= y && py < y + h {
                return Some(slot);
            }
        }
        None
    }

    /// Per-frame clear ("x") button: (x, y, size), top-right of the slot
    pub(super) fn clear_button_rect(&self, slot: u8) -> (f32, f32, f32) {
        let (x, y, w, h) = self.slot_bounds(slot);
        let size = (h * 0.35).clamp(12.0, 18.0);
        (x + w - size - 3.0, y + 3.0, size)
    }

    /// Slot whose clear button contains the point (occupied frames only)
    pub(super) fn clear_button_slot_at(&self, px: f32, py: f32) -> Option<u8> {
        self.frames
            .iter()
            .filter(|f| !f.is_empty())
            .map(|f| f.slot)
            .find(|&slot| {
                let (bx, by, size) = self.clear_button_rect(slot);
                px >= bx && px < bx + size && py >= by && py < by + size
            })
    }
}

/// Window size for `new` that keeps each frame the size it has at `(width, height)` with `old`
pub(super) fn grown_size(
    width: u32,
    height: u32,
    old: RaidGridLayout,
    new: RaidGridLayout,
    frame_spacing: f32,
) -> (u32, u32) {
    let frame = raid_slot_geometry(width, height, old, frame_spacing);
    let columns = new.columns.max(1) as f32;
    let rows = new.rows.max(1) as f32;
    let mut padding = frame.padding;
    let (mut w, mut h) = (width as f32, height as f32);

    // Padding scales with the window size, so settle it over a few passes
    for _ in 0..3 {
        w = 2.0 * padding + columns * frame.frame_width + (columns - 1.0) * frame.gap;
        h = 2.0 * padding + rows * frame.frame_height + (rows - 1.0) * frame.gap;
        padding = raid_slot_geometry(w.round() as u32, h.round() as u32, new, frame_spacing).padding;
    }

    (w.round().max(1.0) as u32, h.round().max(1.0) as u32)
}

/// Cap `(width, height)` to the monitor, then shift `(x, y)` so the window lies inside it.
/// A window flush against the right or bottom edge stays flush, so a grid placed
/// against that edge stays there as it grows and shrinks. A grid the edge pushed
/// inward while growing counts as flush once it touches it.
pub(super) fn fit_to_monitor(
    (x, y): (i32, i32),
    (old_width, old_height): (u32, u32),
    (width, height): (u32, u32),
    monitor: &MonitorInfo,
) -> (i32, i32, u32, u32) {
    let width = width.min(monitor.width);
    let height = height.min(monitor.height);
    let right = monitor.x + monitor.width as i32;
    let bottom = monitor.y + monitor.height as i32;
    let x = if x + old_width as i32 >= right {
        right - width as i32
    } else {
        x
    };
    let y = if y + old_height as i32 >= bottom {
        bottom - height as i32
    } else {
        y
    };
    let x = x.min(right - width as i32).max(monitor.x);
    let y = y.min(bottom - height as i32).max(monitor.y);
    (x, y, width, height)
}
