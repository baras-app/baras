//! What the log leaves out about when a buff ends, generated from effect_data.csv and unlogged_ends.txt.

include!(concat!(env!("OUT_DIR"), "/buff_ends.rs"));

/// One id for all the ids of a buff several abilities give (Voltage of Voltaic Slash and of Saber Conduit): they
/// replace each other. Any other effect keeps its own
pub fn shared_buff_id(effect_id: i64) -> i64 {
    SHARED_BUFFS.get(&effect_id).copied().unwrap_or(effect_id)
}

/// Every id `shared_buff_id` gives the same id for
pub fn shared_buff_ids(effect_id: i64) -> Vec<i64> {
    let shared = shared_buff_id(effect_id);
    let mut ids: Vec<i64> = SHARED_BUFFS
        .entries()
        .filter(|(_, id)| **id == shared)
        .map(|(id, _)| *id)
        .collect();
    if ids.is_empty() {
        ids.push(effect_id);
    }
    ids
}

/// Seconds a buff lasts whose end is mostly not logged
pub fn unlogged_end_secs(effect_id: i64) -> Option<f32> {
    UNLOGGED_ENDS.get(&effect_id).copied()
}
