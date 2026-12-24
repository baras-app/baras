use baras_types::InstanceKind;

use super::{Difficulty, pvp_area_kind};

pub fn instance_context(area_id: i64, difficulty_id: i64) -> (InstanceKind, Option<u8>) {
    if pvp_area_kind(area_id).is_some() {
        return (InstanceKind::Pvp, None);
    }
    match Difficulty::from_difficulty_id(difficulty_id).map(|d| d.group_size()) {
        Some(4) => (InstanceKind::Flashpoint, Some(4)),
        Some(size) => (InstanceKind::Operation, Some(size)),
        None => (InstanceKind::OpenWorld, None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game_data::{difficulty_id, pvp_area_ids};

    #[test]
    fn instance_context_classifies() {
        let warzone = pvp_area_ids().next().unwrap();
        assert_eq!(instance_context(warzone, 0), (InstanceKind::Pvp, None));
        assert_eq!(
            instance_context(1, difficulty_id::MASTER_4),
            (InstanceKind::Flashpoint, Some(4))
        );
        assert_eq!(
            instance_context(1, difficulty_id::STORY_4),
            (InstanceKind::Flashpoint, Some(4))
        );
        assert_eq!(
            instance_context(1, difficulty_id::VETERAN_16),
            (InstanceKind::Operation, Some(16))
        );
        assert_eq!(instance_context(1, 0), (InstanceKind::OpenWorld, None));
    }
}
