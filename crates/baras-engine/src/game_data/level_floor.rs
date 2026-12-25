/// (lowest rating, level): no item a lower level can equip rates that high.
/// From item `itmMinimumLevel` + `itmRatingTablePrototype`; mods, social and level-scaling gear excluded.
const LEVEL_FLOORS: [(u16, u8); 7] = [
    (351, 85),
    (323, 80),
    (271, 75),
    (231, 70),
    (209, 65),
    (193, 60),
    (157, 55),
];

/// Lowest character level that can reach this item rating; `None` below level 55 gear.
pub fn level_floor(item_rating: u16) -> Option<u8> {
    LEVEL_FLOORS
        .iter()
        .find(|(rating, _)| item_rating >= *rating)
        .map(|(_, level)| *level)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn floors() {
        assert_eq!(level_floor(412), Some(85));
        assert_eq!(level_floor(351), Some(85));
        assert_eq!(level_floor(350), Some(80));
        assert_eq!(level_floor(323), Some(80));
        assert_eq!(level_floor(322), Some(75));
        assert_eq!(level_floor(156), None);
    }
}
