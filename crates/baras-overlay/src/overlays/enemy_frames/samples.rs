use super::EnemyFrame;

pub(super) fn placeholder_frames() -> Vec<EnemyFrame> {
    (1..=8)
        .map(|i| EnemyFrame {
            entity_id: i,
            name: format!("Enemy {i}"),
            class_name: None,
            discipline_icon: None,
            current_hp: 50_000 * i,
            max_hp: 400_000,
            target_name: Some("Teammate".to_string()),
            targeting_you: i == 2,
            is_dead: false,
            guarded: false,
            stale_secs: None,
        })
        .collect()
}
