#[derive(Debug, Clone, Default)]
pub struct MetricAccumulator {
    pub damage_dealt: i64,
    pub damage_dealt_boss: i64,
    pub damage_dealt_effective: i64,
    pub damage_hit_count: u32,
    pub damage_crit_count: u32,
    pub damage_crit_total: i64,
    pub damage_received: i64,
    pub damage_received_effective: i64,
    pub damage_absorbed: i64,
    /// Hits + avoidances: denominator for defense %
    pub attacks_received: u32,
    /// dmg_amount > 0: denominator for shield %
    pub hits_received: u32,

    // Defense stats (dodge/parry/resist/deflect/miss)
    pub defense_count: u32,
    // Natural shield rolls (tank stat, not effect shields)
    pub shield_roll_count: u32,
    pub shield_roll_absorbed: i64,
    pub healing_done: i64,
    pub healing_effective: i64,
    pub heal_count: u32,
    pub heal_crit_count: u32,
    pub healing_received: i64,
    pub healing_received_effective: i64,
    pub shielding_given: i64,
    pub actions: u32,
    pub threat_generated: f64,
    pub taunt_count: u32,
    pub interrupt_casts: u32,
}
