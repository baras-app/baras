//! Replay maps of a boss encounter (`[[boss.maps]]`)

use serde::{Deserialize, Serialize};

/// A rectangle in world coordinates
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct MapRect {
    pub min_x: f32,
    pub max_x: f32,
    pub min_y: f32,
    pub max_y: f32,
}

/// One map image and the world area it covers. A boss lists several when the
/// fight spans floors or teleports. Entries may overlap: the replay shows the
/// one containing most of the raid, the earliest on a tie. Stacked floors are
/// told apart by height (`min_z`/`max_z`), see [`is_floor_known`].
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct MapDefinition {
    /// File name under a `maps/` definitions directory
    pub image: String,
    /// Name on the map tabs and cards; the image's file name when absent
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// World area the whole image covers
    #[serde(flatten)]
    pub bounds: MapRect,
    /// Degrees the image is turned relative to world axes
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotation: Option<f32>,
    /// Part of the map to open on, for bosses on very large maps
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub view: Option<MapRect>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_z: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_z: Option<f32>,
    /// Phase ids this entry is limited to; empty = any phase
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub phases: Vec<String>,
}

impl MapRect {
    pub fn has_area(&self) -> bool {
        self.max_x > self.min_x && self.max_y > self.min_y
    }

    /// Length of the longer side
    pub fn size(&self) -> f32 {
        (self.max_x - self.min_x).abs().max((self.max_y - self.min_y).abs())
    }
}

/// An entry this many times wider than the smallest one under a position is an
/// overview of the instance, not a floor
const FLOOR_SCALE: f32 = 3.0;

/// Whether height tells `maps` apart at a position: only when a floor (not an
/// overview, which spans every height) holds it in all three dimensions.
/// Thrown above or dropped below every floor, a position counts by footprint alone.
/// A wide entry is still a floor when it does not span the heights of the smaller
/// ones under the position (TFB's surface over its hypergate, far below).
pub fn is_floor_known<'a>(
    maps: impl IntoIterator<Item = &'a MapDefinition, IntoIter: Clone>,
    (x, y, z): (f32, f32, f32),
) -> bool {
    let under = maps.into_iter().filter(|m| m.is_under(x, y));
    let smallest = under.clone().map(|m| m.bounds.size()).fold(f32::MAX, f32::min);
    let Some(level) = under
        .clone()
        .filter(|m| m.is_level(z))
        .min_by(|a, b| a.bounds.size().total_cmp(&b.bounds.size()))
    else {
        return false;
    };
    let size = level.bounds.size();
    size <= smallest * FLOOR_SCALE
        || under
            .filter(|m| m.bounds.size() < size)
            .any(|m| !level.spans_heights(m))
}

impl MapDefinition {
    /// Whether the image is under or over a position, at any height
    pub fn is_under(&self, x: f32, y: f32) -> bool {
        let b = &self.bounds;
        (b.min_x.min(b.max_x)..=b.min_x.max(b.max_x)).contains(&x)
            && (b.min_y.min(b.max_y)..=b.min_y.max(b.max_y)).contains(&y)
    }

    pub fn is_level(&self, z: f32) -> bool {
        self.min_z.is_none_or(|min| z >= min) && self.max_z.is_none_or(|max| z <= max)
    }

    /// Whether this entry's height range holds all of `other`'s (open ends hold anything)
    fn spans_heights(&self, other: &MapDefinition) -> bool {
        self.min_z.is_none_or(|a| other.min_z.is_some_and(|b| a <= b))
            && self.max_z.is_none_or(|a| other.max_z.is_some_and(|b| a >= b))
    }

    /// Whether this entry covers a position; `floor_known` is [`is_floor_known`] of the entries it is among
    pub fn covers(&self, at: (f32, f32, f32), floor_known: bool) -> bool {
        self.is_under(at.0, at.1) && (!floor_known || self.is_level(at.2))
    }

    /// Why the replay could not draw this entry, if it could not
    pub fn problem(&self) -> Option<&'static str> {
        if self.image.trim().is_empty() {
            Some("has no image")
        } else if !self.bounds.has_area() {
            Some("needs Max X above Min X and Max Y above Min Y")
        } else if self.view.is_some_and(|v| !v.has_area()) {
            Some("has an empty zoomed-in area")
        } else {
            None
        }
    }
}
