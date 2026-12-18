//! Gear values the 8.0 log writes for every group member at each pull start.

/// Item rating and durability as last logged; `None` before 8.0 or until logged
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PlayerGear {
    pub item_rating: Option<u16>,
    /// Average durability, 0-1
    pub durability: Option<f32>,
}
