//! Tie blocks on the timers overlay: rows of equal-priority casts outlined together, with one
//! countdown in a tab on the block's right. The rows narrow so nothing draws under the tab

use tiny_skia::Color;

use super::timers::TimerEntry;
use crate::frame::OverlayFrame;
use crate::utils::color_from_rgba;
use crate::widgets::IconBarRow;

/// Gap between the narrowed rows and the tab, before scale
const TAB_GAP: f32 = 3.0;
/// Space each side of the tab's text, before scale
const TAB_PAD: f32 = 5.0;
/// The NEXT label's size against the countdown's
const LABEL_SCALE: f32 = 0.7;
/// Text on a tab: dark on the light (text-colour or gold) fill
const TAB_TEXT: [u8; 4] = [17, 17, 17, 255];
/// Where a line of text sits below its centre, as a share of its size
const BASELINE_DROP: f32 = 0.35;
pub(super) const NEXT_LABEL: &str = "NEXT";

/// Rows `start..=end` of the visible list share one outline and one countdown tab
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Block {
    pub start: usize,
    pub end: usize,
    /// The member whose countdown the tab shows: the soonest still counting
    pub soonest: usize,
    /// The boss's next cast: gold, with NEXT on the tab (unless the overlay turns that off)
    pub next: bool,
}

/// Tied runs of two or more rows. A lone bar, the next cast included, reads as a plain timer.
/// `highlight_next` off: the next cast's block is drawn like any other
pub(super) fn find_blocks(visible: &[&TimerEntry], highlight_next: bool) -> Vec<Block> {
    let mut blocks = Vec::new();
    let mut i = 0;
    while i < visible.len() {
        let tie = visible[i].tie;
        let mut end = i;
        while tie != 0 && visible.get(end + 1).is_some_and(|e| e.tie == tie) {
            end += 1;
        }
        let soonest = (i..=end)
            .reduce(|s, j| {
                let (a, b) = (visible[s], visible[j]);
                let sooner = !b.upcoming && (a.upcoming || b.remaining_secs < a.remaining_secs);
                if sooner { j } else { s }
            })
            .unwrap_or(i);
        let next = highlight_next && visible[end].next;
        if end > i {
            blocks.push(Block {
                start: i,
                end,
                soonest,
                next,
            });
        }
        i = end + 1;
    }
    blocks
}

/// Index of the block row `i` belongs to, if any
pub(super) fn block_of(blocks: &[Block], i: usize) -> Option<usize> {
    blocks.iter().position(|b| (b.start..=b.end).contains(&i))
}

/// A block row narrowed to leave room for a tab `tab_w` wide, and the tab's left edge
pub(super) fn split_row(row: &IconBarRow, tab_w: f32, scale: f32) -> (IconBarRow, f32) {
    let tab_x = row.x + row.width - tab_w;
    let bars = IconBarRow::new(
        row.x,
        row.width - tab_w - TAB_GAP * scale,
        row.height,
        row.radius,
        scale,
    );
    (bars, tab_x)
}

/// Width of a tab showing `time` (and NEXT when `next`: beside the time in a one-row tab, above it otherwise)
pub(super) fn tab_width(
    frame: &mut OverlayFrame,
    time: &str,
    next: bool,
    one_row: bool,
    font_size: f32,
    scale: f32,
) -> f32 {
    let (time_w, _) = frame.measure_text_styled(time, font_size, true, false);
    let text_w = match next {
        false => time_w,
        true => {
            let (label_w, _) = frame.measure_text_styled(NEXT_LABEL, font_size * LABEL_SCALE, true, false);
            if one_row {
                label_w + TAB_GAP * scale + time_w
            } else {
                time_w.max(label_w)
            }
        }
    };
    text_w + TAB_PAD * scale * 2.0
}

/// Draw a tab: a solid `fill` box with the countdown (and NEXT) centred in dark text
#[allow(clippy::too_many_arguments)]
pub(super) fn draw_tab(
    frame: &mut OverlayFrame,
    (x, y, w, h): (f32, f32, f32, f32),
    radius: f32,
    fill: Color,
    time: &str,
    next: bool,
    font_size: f32,
    scale: f32,
) {
    frame.fill_rounded_rect(x, y, w, h, radius, fill);
    let text = color_from_rgba(TAB_TEXT);
    let label_size = font_size * LABEL_SCALE;
    let (time_w, _) = frame.measure_text_styled(time, font_size, true, false);
    let cy = y + h / 2.0;
    if !next {
        frame.draw_text_styled(
            time,
            x + (w - time_w) / 2.0,
            cy + font_size * BASELINE_DROP,
            font_size,
            text,
            true,
            false,
        );
        return;
    }
    let (label_w, _) = frame.measure_text_styled(NEXT_LABEL, label_size, true, false);
    let one_row = h < font_size + label_size + 4.0 * scale;
    if one_row {
        let left = x + (w - label_w - TAB_GAP * scale - time_w) / 2.0;
        frame.draw_text_styled(
            NEXT_LABEL,
            left,
            cy + label_size * BASELINE_DROP,
            label_size,
            text,
            true,
            false,
        );
        let time_x = left + label_w + TAB_GAP * scale;
        frame.draw_text_styled(
            time,
            time_x,
            cy + font_size * BASELINE_DROP,
            font_size,
            text,
            true,
            false,
        );
    } else {
        // NEXT above the time, the pair centred
        let gap = 2.0 * scale;
        let top = cy - (label_size + gap + font_size) / 2.0;
        let label_base = top + label_size * (0.5 + BASELINE_DROP);
        let time_base = top + label_size + gap + font_size * (0.5 + BASELINE_DROP);
        frame.draw_text_styled(
            NEXT_LABEL,
            x + (w - label_w) / 2.0,
            label_base,
            label_size,
            text,
            true,
            false,
        );
        frame.draw_text_styled(time, x + (w - time_w) / 2.0, time_base, font_size, text, true, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(remaining_secs: f32, tie: u8, next: bool) -> TimerEntry {
        TimerEntry {
            key: 0,
            name: "Extraneous Expulsion".into(),
            remaining_secs,
            total_secs: 30.0,
            color: [0; 4],
            icon_ability_id: None,
            icon: None,
            upcoming: false,
            window_secs: 0.0,
            dropped: false,
            tie,
            next,
        }
    }

    #[test]
    fn blocks_are_tied_runs_only() {
        let rows = [
            entry(14.0, 0, false),
            entry(6.4, 1, false),
            entry(6.2, 1, false),
            entry(2.0, 0, true),
            entry(1.5, 2, true),
            entry(1.0, 2, true),
        ];
        let visible: Vec<&TimerEntry> = rows.iter().collect();
        let blocks = find_blocks(&visible, true);
        assert_eq!(blocks.len(), 2, "a lone bar has no block, next cast or not");
        assert_eq!(
            (blocks[0].start, blocks[0].end, blocks[0].soonest, blocks[0].next),
            (1, 2, 2, false)
        );
        assert_eq!((blocks[1].start, blocks[1].end, blocks[1].next), (4, 5, true));
        assert_eq!(block_of(&blocks, 2).map(|k| blocks[k].start), Some(1));
        assert!(block_of(&blocks, 0).is_none());
    }

    #[test]
    fn next_highlight_can_be_turned_off() {
        let rows = [entry(1.5, 2, true), entry(1.0, 2, true)];
        let visible: Vec<&TimerEntry> = rows.iter().collect();
        let blocks = find_blocks(&visible, false);
        assert_eq!((blocks.len(), blocks[0].next), (1, false), "still one block, not gold");
    }

    #[test]
    fn tab_never_overlaps_names() {
        for scale in [1.0, 2.0] {
            let row = IconBarRow::new(4.0 * scale, 212.0 * scale, 18.0 * scale, 3.0 * scale, scale);
            let tab_w = 40.0 * scale;
            let (bars, tab_x) = split_row(&row, tab_w, scale);
            assert!(
                bars.x + bars.width <= tab_x,
                "scale {scale}: the names end before the tab"
            );
            assert!(
                (tab_x + tab_w - (row.x + row.width)).abs() < 0.01,
                "the tab ends at the row's edge"
            );
        }
    }
}
