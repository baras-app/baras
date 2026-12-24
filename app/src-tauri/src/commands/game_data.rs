use baras_engine::game_data::MIRROR_ABILITIES;
use baras_types::MirrorAbility;

/// A list because integer map keys don't survive the JSON → JS object round trip.
#[tauri::command]
pub fn get_mirror_abilities() -> Vec<MirrorAbility> {
    MIRROR_ABILITIES
        .entries()
        .map(|(id, m)| MirrorAbility {
            id: *id,
            mirror_id: m.mirror_id,
            mirror_name: m.mirror_name.to_string(),
            is_imperial: m.is_imperial,
        })
        .collect()
}
