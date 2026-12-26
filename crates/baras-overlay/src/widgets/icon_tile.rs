use tiny_skia::Color;

use crate::frame::OverlayFrame;
use crate::icons::IconData;
use crate::utils::scaled_icon;
use crate::widgets::{Align, TextLine, TextLook, colors, draw_icon_wipe};

/// One square ability icon. The picture is scaled once and cached; the rest is
/// drawn over it each time
pub(crate) struct IconTile<'a> {
    /// Ability id and its picture; without one the tile is a `color` square
    pub icon: Option<(u64, &'a IconData)>,
    pub gray: bool,
    pub color: Color,
    /// Share of the icon the wipe dims, from the top (0 = clear)
    pub dimmed: f32,
    pub border: IconBorder,
    pub center: Option<IconText<'a>>,
    pub badges: &'a [(IconCorner, IconText<'a>)],
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum IconBorder {
    None,
    Outline,
    /// Outline and a border: white around a picture, the square's own color
    /// otherwise, so it stays recognizable under the wipe
    Auto,
    Color(Color),
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct IconText<'a> {
    pub text: &'a str,
    pub font_size: f32,
    pub color: Color,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum IconCorner {
    TopLeft,
    TopRight,
    BottomRight,
}

impl IconCorner {
    /// Left end and baseline, from the icon's top left
    fn text_position(self, width: f32, font_size: f32, size: f32) -> (f32, f32) {
        match self {
            Self::TopLeft => (2.0, font_size * 0.75 + 3.0),
            Self::TopRight => (size - width - 2.0, font_size + 2.0),
            Self::BottomRight => (size - width - 2.0, size - 3.0),
        }
    }
}

pub fn tile_icon(ability_id: u64, icon: &Option<IconData>, show: bool) -> Option<(u64, &IconData)> {
    icon.as_ref().filter(|_| show).map(|icon| (ability_id, icon))
}

impl<'a> IconTile<'a> {
    pub(crate) const RADIUS: f32 = 3.0;

    pub fn plain(icon: Option<(u64, &'a IconData)>) -> Self {
        Self {
            icon,
            gray: false,
            color: colors::effect_icon_bg(),
            dimmed: 0.0,
            border: IconBorder::None,
            center: None,
            badges: &[],
        }
    }

    pub fn render(&self, frame: &mut OverlayFrame, x: f32, y: f32, size: f32) {
        let px = size.round() as u32;
        let picture = self.icon.map(|(id, icon)| scaled_icon(id, icon, px, self.gray));
        match &picture {
            Some(picture) => frame.draw_image(picture, px, px, x, y, size, size),
            None => frame.fill_rounded_rect(x, y, size, size, Self::RADIUS, self.color),
        }

        draw_icon_wipe(frame, x, y, size, self.dimmed);
        let border = match self.border {
            IconBorder::None | IconBorder::Outline => None,
            IconBorder::Auto if picture.is_some() => Some(colors::white()),
            IconBorder::Auto => {
                let mut opaque = self.color;
                opaque.set_alpha(1.0);
                Some(opaque)
            }
            IconBorder::Color(color) => Some(color),
        };
        if !matches!(self.border, IconBorder::None) {
            frame.stroke_icon_outline(x, y, size, Self::RADIUS);
        }
        if let Some(color) = border {
            frame.stroke_rounded_rect(x, y, size, size, Self::RADIUS, 1.0, color);
        }

        let shrink = self.text_shrink(frame, size);
        if let Some(IconText { text, font_size, color }) = self.center {
            TextLine::new(text, font_size * shrink, color, TextLook::Heavy)
                .with_bold(true)
                .with_align(Align::Center)
                .draw_middle(frame, x + size / 2.0, y + size / 2.0);
        }
        for (corner, IconText { text, font_size, color }) in self.badges {
            let font_size = font_size * shrink;
            let (text_x, text_y) = corner.text_position(frame.measure_icon_text(text, font_size), font_size, size);
            frame.draw_icon_badge(text, x + text_x, y + text_y, font_size, *color);
        }
    }

    /// What the texts are multiplied by so that none covers another or leaves the icon
    fn text_shrink(&self, frame: &mut OverlayFrame, size: f32) -> f32 {
        const STEP: f32 = 0.04;
        const MIN: f32 = 0.3;
        let Some(center) = self.center else {
            return 1.0;
        };
        // Measured as zeros: a ticking countdown would change the size with every digit
        let mut width = |text: &IconText| {
            let zeros = text.text.replace(|c: char| c.is_ascii_digit(), "0");
            frame.measure_icon_text(&zeros, text.font_size)
        };
        let center_width = width(&center);
        if self.badges.is_empty() {
            return (size * 0.9 / center_width.max(1.0)).min(1.0);
        }
        let badges: Vec<_> = self.badges.iter().map(|(c, t)| (*c, t.font_size, width(t))).collect();

        let mut shrink = 1.0;
        while shrink > MIN {
            let font_size = center.font_size * shrink;
            let text_x = (size - center_width * shrink) / 2.0;
            let center_box = text_box(
                (text_x, size / 2.0 + font_size * 0.35),
                center_width * shrink,
                font_size,
            );
            let mut boxes = vec![center_box];
            boxes.extend(badges.iter().map(|&(corner, font_size, width)| {
                let (font_size, width) = (font_size * shrink, width * shrink);
                text_box(corner.text_position(width, font_size, size), width, font_size)
            }));
            let is_inside = boxes.iter().all(|b| b[0] >= 0.0 && b[2] <= size);
            let is_apart = (1..boxes.len()).all(|i| boxes[..i].iter().all(|b| !overlaps(b, &boxes[i])));
            if is_inside && is_apart {
                break;
            }
            shrink -= STEP;
        }
        shrink
    }
}

/// Left, top, right and bottom of digits with their outline, like the plate of `draw_icon_badge`
fn text_box((x, baseline): (f32, f32), width: f32, font_size: f32) -> [f32; 4] {
    let pad = (font_size * 0.15).max(1.0);
    [
        x - pad,
        baseline - font_size * 0.75 - pad,
        x + width + pad,
        baseline + pad,
    ]
}

fn overlaps(a: &[f32; 4], b: &[f32; 4]) -> bool {
    a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3]
}
