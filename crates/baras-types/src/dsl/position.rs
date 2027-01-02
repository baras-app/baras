use serde::{Deserialize, Serialize};

// ─────────────────────────────────────────────────────────────────────────────
// Position Types (world coordinates + trigger constraints)
// ─────────────────────────────────────────────────────────────────────────────

/// `(x,y,z,facing)` from a combat log entity segment
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Position {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub facing: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum PositionEntity {
    Source,
    Target,
}

/// Diagonals describe a 45° line in the XY plane (`x - y > -490`) that a box can only approximate
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum PositionAxis {
    X,
    Y,
    Z,
    Facing,
    XMinusY,
    XPlusY,
}

/// No exact float equality: use a tight `Between`
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case", tag = "op")]
pub enum PositionOp {
    Gt {
        value: f32,
    },
    Gte {
        value: f32,
    },
    Lt {
        value: f32,
    },
    Lte {
        value: f32,
    },
    /// Inclusive
    Between {
        min: f32,
        max: f32,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct PositionConstraint {
    pub entity: PositionEntity,
    pub axis: PositionAxis,
    #[serde(flatten)]
    pub op: PositionOp,
}

impl PositionConstraint {
    /// Missing position data fails the constraint
    pub fn matches(&self, source: Option<Position>, target: Option<Position>) -> bool {
        let pos = match self.entity {
            PositionEntity::Source => source,
            PositionEntity::Target => target,
        };
        let Some(pos) = pos else {
            return false;
        };
        let v = match self.axis {
            PositionAxis::X => pos.x,
            PositionAxis::Y => pos.y,
            PositionAxis::Z => pos.z,
            PositionAxis::Facing => pos.facing,
            PositionAxis::XMinusY => pos.x - pos.y,
            PositionAxis::XPlusY => pos.x + pos.y,
        };
        match self.op {
            PositionOp::Gt { value } => v > value,
            PositionOp::Gte { value } => v >= value,
            PositionOp::Lt { value } => v < value,
            PositionOp::Lte { value } => v <= value,
            PositionOp::Between { min, max } => v >= min && v <= max,
        }
    }
}

/// AND; an empty list passes
pub fn matches_position_constraints(
    constraints: &[PositionConstraint],
    source: Option<Position>,
    target: Option<Position>,
) -> bool {
    constraints.iter().all(|c| c.matches(source, target))
}
