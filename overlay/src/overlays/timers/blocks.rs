//! Tie blocks on the timers overlay: rows of equal-priority casts outlined together, with one
//! countdown in a tab on the block's right. The rows narrow so nothing draws under the tab

use tiny_skia::Color;

use super::TimerEntry;
use crate::frame::OverlayFrame;
use crate::utils::color_from_rgba;
use crate::widgets::IconBarRow;

/// Gap between the narrowed rows and the tab, before scale
const TAB_GAP: f32 = 3.0;
/// Space each side of the tab's text, before scale
const TAB_PAD: f32 = 5.0;
/// Text on a tab: dark on the gray (darkened text-color) fill
const TAB_TEXT: [u8; 4] = [17, 17, 17, 255];
/// How much of the border setting's outline is left on rows inside a block
const BLOCK_INNER_OPACITY: f32 = 0.2;
/// Where a line of text sits below its center, as a share of its size
const BASELINE_DROP: f32 = 0.35;

/// One entry per possible block id
const TIE_SLOTS: usize = u8::MAX as usize + 1;

/// Rows `start..=end` of the visible list share one outline and one countdown tab
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Block {
    pub start: usize,
    pub end: usize,
    /// The member whose countdown the tab shows: the soonest still counting
    pub soonest: usize,
}

/// An unsorted list has no blocks (their bars are not together): every bar keeps its own countdown
pub(super) fn unblock(entries: &mut [TimerEntry]) {
    for e in entries.iter_mut() {
        e.tie = 0;
    }
}

/// Soonest first; bars sharing a slot stay together at the soonest one's place, in a fixed order
pub(super) fn sort_entries(entries: &mut [TimerEntry]) {
    let mut soonest = [f32::INFINITY; TIE_SLOTS];
    for e in entries.iter().filter(|e| e.tie != 0) {
        let slot = &mut soonest[e.tie as usize];
        *slot = slot.min(e.remaining_secs);
    }
    let place = |e: &TimerEntry| match e.tie {
        0 => e.remaining_secs,
        tie => soonest[tie as usize],
    };
    entries.sort_by(|a, b| {
        place(a)
            .total_cmp(&place(b))
            .then(a.tie.cmp(&b.tie))
            .then_with(|| match a.tie {
                0 => std::cmp::Ordering::Equal,
                _ => a.name.cmp(&b.name),
            })
    });
}

/// A block is one shared timer: every bar in it shows the time of its soonest bar still counting.
/// Expects a block's bars together (`sort_entries`)
pub(super) fn level_blocks(entries: &mut [TimerEntry]) {
    let mut start = 0;
    while start < entries.len() {
        let tie = entries[start].tie;
        let len = entries[start..].iter().take_while(|e| e.tie == tie).count();
        let block = &mut entries[start..start + len];
        start += len;
        if tie == 0 || len < 2 {
            continue;
        }
        let Some(lead) = block
            .iter()
            .filter(|e| !e.dropped)
            .min_by(|a, b| {
                a.upcoming
                    .cmp(&b.upcoming)
                    .then(a.remaining_secs.total_cmp(&b.remaining_secs))
            })
            .map(|e| (e.remaining_secs, e.total_secs, e.upcoming, e.window_secs))
        else {
            continue;
        };
        for e in block.iter_mut().filter(|e| !e.dropped) {
            (e.remaining_secs, e.total_secs, e.upcoming, e.window_secs) = lead;
        }
    }
}

/// Tied runs of two or more rows; a lone bar reads as a plain timer
pub(super) fn find_blocks(visible: &[&TimerEntry]) -> Vec<Block> {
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
        if end > i {
            blocks.push(Block { start: i, end, soonest });
        }
        i = end + 1;
    }
    blocks
}

/// Index of the block row `i` belongs to, if any
pub(super) fn block_of(blocks: &[Block], i: usize) -> Option<usize> {
    blocks.iter().position(|b| (b.start..=b.end).contains(&i))
}

/// A block row with a fainter border, narrowed to leave room for a tab `tab_w` wide, and the tab's left edge
pub(super) fn split_row(row: &IconBarRow, tab_w: f32) -> (IconBarRow, f32) {
    let bars = IconBarRow {
        width: row.width - tab_w - TAB_GAP * row.scale,
        border: row.border.map(|mut color| {
            color.apply_opacity(BLOCK_INNER_OPACITY);
            color
        }),
        ..*row
    };
    (bars, row.x + row.width - tab_w)
}

/// Width of a tab showing `time`
pub(super) fn tab_width(frame: &mut OverlayFrame, time: &str, font_size: f32, scale: f32) -> f32 {
    let (time_w, _) = frame.measure_text_styled(time, font_size, true, false);
    time_w + TAB_PAD * scale * 2.0
}

/// Draw a tab: a solid `fill` box with the countdown centered in dark text
pub(super) fn draw_tab(
    frame: &mut OverlayFrame,
    (x, y, w, h): (f32, f32, f32, f32),
    radius: f32,
    fill: Color,
    time: &str,
    font_size: f32,
) {
    frame.fill_rounded_rect(x, y, w, h, radius, fill);
    let (time_w, _) = frame.measure_text_styled(time, font_size, true, false);
    frame.draw_text_styled(
        time,
        x + (w - time_w) / 2.0,
        y + h / 2.0 + font_size * BASELINE_DROP,
        font_size,
        color_from_rgba(TAB_TEXT),
        true,
        false,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(remaining_secs: f32, tie: u8) -> TimerEntry {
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
        }
    }

    #[test]
    fn blocks_are_tied_runs_only() {
        let rows = [entry(14.0, 0), entry(6.4, 1), entry(6.2, 1), entry(2.0, 0)];
        let visible: Vec<&TimerEntry> = rows.iter().collect();
        let blocks = find_blocks(&visible);
        assert_eq!(
            blocks,
            [Block {
                start: 1,
                end: 2,
                soonest: 2
            }],
            "a lone bar has no block"
        );
        assert_eq!(block_of(&blocks, 2), Some(0));
        assert!(block_of(&blocks, 0).is_none());
    }

    #[test]
    fn tab_never_overlaps_names() {
        for scale in [1.0, 2.0] {
            let row = IconBarRow {
                x: 4.0 * scale,
                width: 212.0 * scale,
                height: 18.0 * scale,
                radius: 3.0 * scale,
                scale,
                font_size: 11.0 * scale,
                border: None,
            };
            let tab_w = 40.0 * scale;
            let (bars, tab_x) = split_row(&row, tab_w);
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
