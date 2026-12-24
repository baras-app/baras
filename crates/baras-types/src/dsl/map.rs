use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct MapRect {
    pub min_x: f32,
    pub max_x: f32,
    pub min_y: f32,
    pub max_y: f32,
}

/// Overlapping entries: the replay shows the one holding most of the raid, earliest on a tie. Stacked floors differ by
/// `min_z`/`max_z`
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct MapDefinition {
    /// File name under a `maps/` definitions directory
    pub image: String,
    /// Defaults to the image's file name
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(flatten)]
    pub bounds: MapRect,
    /// Relative to world axes
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotation: Option<f32>,
    /// For bosses on very large maps
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub view: Option<MapRect>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_z: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_z: Option<f32>,
    /// Empty = any phase
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub phases: Vec<String>,
}

impl MapRect {
    pub fn has_area(&self) -> bool {
        self.max_x > self.min_x && self.max_y > self.min_y
    }

    pub fn size(&self) -> f32 {
        (self.max_x - self.min_x).abs().max((self.max_y - self.min_y).abs())
    }
}

/// This many times wider than the smallest entry under a position = an instance overview, not a floor
const FLOOR_SCALE: f32 = 3.0;

/// Height decides only when a floor (not an overview) holds the position in 3D; a wide entry not spanning the smaller
/// ones' heights is still a floor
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
    pub fn is_under(&self, x: f32, y: f32) -> bool {
        let b = &self.bounds;
        (b.min_x.min(b.max_x)..=b.min_x.max(b.max_x)).contains(&x)
            && (b.min_y.min(b.max_y)..=b.min_y.max(b.max_y)).contains(&y)
    }

    pub fn is_level(&self, z: f32) -> bool {
        self.min_z.is_none_or(|min| z >= min) && self.max_z.is_none_or(|max| z <= max)
    }

    /// Open ends hold anything
    fn spans_heights(&self, other: &MapDefinition) -> bool {
        self.min_z.is_none_or(|a| other.min_z.is_some_and(|b| a <= b))
            && self.max_z.is_none_or(|a| other.max_z.is_some_and(|b| a >= b))
    }

    /// `floor_known` is [`is_floor_known`] of the entries it is among
    pub fn covers(&self, at: (f32, f32, f32), floor_known: bool) -> bool {
        self.is_under(at.0, at.1) && (!floor_known || self.is_level(at.2))
    }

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
