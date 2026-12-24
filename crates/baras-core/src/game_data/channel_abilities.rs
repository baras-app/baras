//! Base cast and channel times and channel tick counts, generated from
//! assets/game-data/ability_data.csv (`cast_time`, `channel_time`, `channel_ticks`), and
//! proc-shortened channels from assets/game-data/channel_procs.csv.

use super::base_ability_id;

include!(concat!(env!("OUT_DIR"), "/channel_abilities.rs"));

/// Seconds a channelled ability runs with no alacrity; None when it isn't a channel.
pub(crate) fn channel_secs(ability_id: i64) -> Option<f32> {
    CHANNEL_TIMES
        .get(&ability_id)
        .or_else(|| CHANNEL_TIMES.get(&base_ability_id(ability_id)))
        .copied()
}

/// Ticks of a full channel, one at activation plus one per interval; None
/// when it isn't a channel or the data has no tick interval for it.
pub(crate) fn channel_ticks(ability_id: i64) -> Option<u8> {
    CHANNEL_TICKS
        .get(&ability_id)
        .or_else(|| CHANNEL_TICKS.get(&base_ability_id(ability_id)))
        .copied()
}

/// A proc that, consumed when the channel is pressed, shortens it to fewer
/// ticks (assets/game-data/channel_procs.csv): (proc effect id, ticks). Mirror-class
/// abilities are entered at build time
pub(crate) fn channel_proc(ability_id: i64) -> Option<(i64, u8)> {
    CHANNEL_PROCS
        .get(&ability_id)
        .or_else(|| CHANNEL_PROCS.get(&base_ability_id(ability_id)))
        .copied()
}

/// Every proc effect id in assets/game-data/channel_procs.csv
pub(crate) fn channel_proc_effects() -> impl Iterator<Item = i64> {
    CHANNEL_PROCS.values().map(|(proc_id, _)| *proc_id)
}

/// Seconds an ability takes to cast with no alacrity; None when it is instant.
pub(crate) fn cast_secs(ability_id: i64) -> Option<f32> {
    CAST_TIMES
        .get(&ability_id)
        .or_else(|| CAST_TIMES.get(&base_ability_id(ability_id)))
        .copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    const INNERVATE: i64 = 1104395005591552;
    const ADRENALINE_PROBE: i64 = 814776770887680;

    #[test]
    fn channel_ticks_from_data() {
        assert_eq!(channel_ticks(INNERVATE), Some(4));
        assert_eq!(channel_ticks(ADRENALINE_PROBE), None);
    }
}
