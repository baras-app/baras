/// As last logged; `None` before 8.0 or until logged
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PlayerGear {
    pub item_rating: Option<u16>,
    /// Average, 0-1
    pub durability: Option<f32>,
}
