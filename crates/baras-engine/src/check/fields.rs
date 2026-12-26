//! What every table of a definition file may hold. Mirrors the serde attributes of the definition types, which
//! drop an unknown field without a word

use super::shape::{Field, Shape, field as f};

static LEAF: Shape = Shape::Leaf;
static DIFFICULTY: Shape = Shape::Difficulty;
static DIFFICULTIES: Shape = Shape::List(&DIFFICULTY);
static GROUP_SIZE: Shape = Shape::GroupSize;
static ROLE: Shape = Shape::Role;
static ROLES: Shape = Shape::List(&ROLE);
static DISCIPLINE: Shape = Shape::Discipline;
static DISCIPLINES: Shape = Shape::List(&DISCIPLINE);
static DISCIPLINE_FILTER: Shape = Shape::DisciplineFilter;
static DISCIPLINE_FILTERS: Shape = Shape::List(&DISCIPLINE_FILTER);
static ENTITY_FILTER: Shape = Shape::EntityFilter;

pub(super) static ENTITY_FILTERS: &[&str] = &[
    "local_player",
    "other_players",
    "any_player",
    "any_friendly_player",
    "any_enemy_player",
    "any_companion",
    "any_player_or_companion",
    "any_except_local",
    "current_target",
    "boss",
    "npc_except_boss",
    "any_npc",
    "any",
];

// ═══════════════════════════════════════════════════════════════════════════
// Values
// ═══════════════════════════════════════════════════════════════════════════

static AREA_TYPE: Shape = Shape::Word {
    values: &[
        "operation",
        "flashpoint",
        "uprising",
        "lair_boss",
        "training_dummy",
        "open_world",
    ],
    old: &[
        ("flahpoint", "flashpoint"),
        ("upriing", "uprising"),
        ("lair_bo", "lair_boss"),
    ],
};
static ALERT_ON: Shape = Shape::Word {
    values: &["none", "on_apply", "on_expire", "countdown"],
    old: &[],
};
static ALERT_MOMENT: Shape = Shape::Word {
    values: &[
        "start",
        "end",
        "countdown",
        "ready",
        "refreshed",
        "ended_early",
        "stacks_reach",
        "stacks_below",
    ],
    old: &[],
};
static TIMER_DISPLAY: Shape = Shape::Word {
    values: &["timers_a", "timers_b", "none"],
    old: &[("ability_queue", "none")],
};
static EFFECT_DISPLAY: Shape = Shape::Word {
    values: &[
        "none",
        "raid_frames",
        "effects_a",
        "effects_b",
        "effects_c",
        "cooldowns",
        "cooldowns_b",
        "dot_tracker",
        "boss_health",
        "effects_overlay",
    ],
    old: &[("personal_buffs", "effects_a"), ("personal_debuffs", "effects_b")],
};
static OPERATOR: Shape = Shape::Word {
    values: &["eq", "lt", "gt", "lte", "gte", "ne"],
    old: &[],
};
static METRIC: Shape = Shape::Word {
    values: &[
        "damage",
        "healing",
        "effective_healing",
        "damage_taken",
        "healing_taken",
        "ability_count",
        "effect_count",
        "effect_stacks",
        "damage_absorbed",
        "interrupt_count",
    ],
    old: &[],
};
static COLUMNS: Shape = Shape::Word {
    values: &[
        "total_percent",
        "total_per_second",
        "per_second_percent",
        "total_only",
        "per_second_only",
        "percent_only",
    ],
    old: &[],
};
static AGGREGATION: Shape = Shape::Word {
    values: &["max", "sum", "min"],
    old: &[],
};
static MITIGATION: Shape = Shape::Word {
    values: &[
        "hit",
        "miss",
        "parry",
        "dodge",
        "immune",
        "resist",
        "deflect",
        "shield",
        "absorbed",
        "cover",
        "reflected",
    ],
    old: &[],
};
static STACK_DIRECTION: Shape = Shape::Word {
    values: &["increased", "decreased", "neutral"],
    old: &[("refreshed", "neutral")],
};
static TRACKED_PER: Shape = Shape::Word {
    values: &["both", "source", "target"],
    old: &[],
};
static EFFECT_CONTENT: Shape = Shape::Word {
    values: &["all", "pve", "pvp"],
    old: &[],
};
static REFRESH_TRIGGER: Shape = Shape::Word {
    values: &["activation", "heal", "damage"],
    old: &[],
};
static POSITION_ENTITY: Shape = Shape::Word {
    values: &["source", "target"],
    old: &[],
};
static POSITION_AXIS: Shape = Shape::Word {
    values: &["x", "y", "z", "facing", "x_minus_y", "x_plus_y"],
    old: &[],
};
static POSITION_OP: Shape = Shape::Word {
    values: &["gt", "gte", "lt", "lte", "between"],
    old: &[],
};
static DAMAGE_KIND: Shape = Shape::Word {
    values: &["direct", "periodic"],
    old: &[],
};
static ATTACK_TYPE: Shape = Shape::Word {
    values: &["melee", "ranged", "force", "tech"],
    old: &[],
};
static ATTACK_TYPES: Shape = Shape::List(&ATTACK_TYPE);
static MITIGATIONS: Shape = Shape::List(&MITIGATION);
static TIMER_DISPLAYS: Shape = Shape::OneOrMany(&TIMER_DISPLAY);
static EFFECT_DISPLAYS: Shape = Shape::OneOrMany(&EFFECT_DISPLAY);

// ═══════════════════════════════════════════════════════════════════════════
// Triggers and conditions
// ═══════════════════════════════════════════════════════════════════════════

static TRIGGER: Shape = Shape::Tagged(&[
    ("combat_start", &[]),
    ("combat_end", &[]),
    (
        "ability_cast",
        &[
            f("abilities", &LEAF),
            f("source", &ENTITY_FILTER),
            f("target", &ENTITY_FILTER),
            f("position", &POSITIONS),
        ],
    ),
    (
        "effect_applied",
        &[
            f("effects", &LEAF),
            f("source", &ENTITY_FILTER),
            f("target", &ENTITY_FILTER),
            f("position", &POSITIONS),
        ],
    ),
    (
        "effect_removed",
        &[
            f("effects", &LEAF),
            f("source", &ENTITY_FILTER),
            f("target", &ENTITY_FILTER),
            f("position", &POSITIONS),
        ],
    ),
    (
        "damage_taken",
        &[
            f("abilities", &LEAF),
            f("source", &ENTITY_FILTER),
            f("target", &ENTITY_FILTER),
            f("mitigation", &MITIGATIONS),
            f("damage_kind", &DAMAGE_KIND),
            f("attack_type", &ATTACK_TYPES),
            f("position", &POSITIONS),
        ],
    ),
    (
        "damage_dealt",
        &[
            f("abilities", &LEAF),
            f("source", &ENTITY_FILTER),
            f("target", &ENTITY_FILTER),
            f("mitigation", &MITIGATIONS),
            f("damage_kind", &DAMAGE_KIND),
            f("attack_type", &ATTACK_TYPES),
            f("position", &POSITIONS),
        ],
    ),
    (
        "healing_taken",
        &[
            f("abilities", &LEAF),
            f("source", &ENTITY_FILTER),
            f("target", &ENTITY_FILTER),
            f("position", &POSITIONS),
        ],
    ),
    (
        "healing_dealt",
        &[
            f("abilities", &LEAF),
            f("source", &ENTITY_FILTER),
            f("target", &ENTITY_FILTER),
            f("position", &POSITIONS),
        ],
    ),
    (
        "stacks_changed",
        &[
            f("effects", &LEAF),
            f("direction", &STACK_DIRECTION),
            f("source", &ENTITY_FILTER),
            f("target", &ENTITY_FILTER),
        ],
    ),
    ("self_stacks_changed", &[f("direction", &STACK_DIRECTION)]),
    ("killing_blow", &[]),
    ("cast_canceled", &[f("abilities", &LEAF)]),
    ("target_died", &[f("effects", &LEAF)]),
    ("while", &[]),
    ("health_below", &[f("on", &LEAF), f("percent", &LEAF)]),
    ("resource_spent", &[f("per_amount", &LEAF)]),
    (
        "threat_modified",
        &[
            f("abilities", &LEAF),
            f("source", &ENTITY_FILTER),
            f("target", &ENTITY_FILTER),
            f("threat_value", &LEAF),
        ],
    ),
    ("boss_hp_below", &[f("hp_percent", &LEAF), f("selector", &LEAF)]),
    ("boss_hp_above", &[f("hp_percent", &LEAF), f("selector", &LEAF)]),
    ("npc_appears", &[f("selector", &LEAF), f("position", &POSITIONS)]),
    ("entity_death", &[f("selector", &LEAF), f("position", &POSITIONS)]),
    ("target_set", &[f("selector", &LEAF), f("target", &ENTITY_FILTER)]),
    ("phase_entered", &[f("phase_id", &LEAF)]),
    ("phase_ended", &[f("phase_id", &LEAF)]),
    ("any_phase_change", &[]),
    ("counter_reaches", &[f("counter_id", &LEAF), f("value", &LEAF)]),
    ("counter_changes", &[f("counter_id", &LEAF)]),
    ("timer_expires", &[f("timer_id", &LEAF)]),
    ("timer_started", &[f("timer_id", &LEAF)]),
    ("timer_canceled", &[f("timer_id", &LEAF)]),
    ("time_elapsed", &[f("secs", &LEAF)]),
    ("manual", &[]),
    ("never", &[]),
    ("any_of", &[f("conditions", &TRIGGERS)]),
]);
static TRIGGERS: Shape = Shape::List(&TRIGGER);
/// (old, new)
pub(super) const OLD_TRIGGERS: [(&str, &str); 2] = [
    ("charges_changed", "stacks_changed"),
    ("self_charges_changed", "self_stacks_changed"),
];

static EFFECT_HOLDER: Shape = Shape::Word {
    values: &["player", "target", "hit_target"],
    old: &[],
};
static CONDITION: Shape = Shape::Tagged(&[
    ("phase_active", &[f("phase_ids", &LEAF)]),
    (
        "counter_compare",
        &[f("counter_id", &LEAF), f("operator", &OPERATOR), f("value", &LEAF)],
    ),
    (
        "counter_compare_counter",
        &[
            f("counter_id", &LEAF),
            f("operator", &OPERATOR),
            f("other_counter_id", &LEAF),
        ],
    ),
    (
        "timer_time_remaining",
        &[f("timer_id", &LEAF), f("operator", &OPERATOR), f("value", &LEAF)],
    ),
    ("entities_seen", &[f("selector", &LEAF)]),
    ("entities_dead", &[f("selector", &LEAF)]),
    ("talent", &[f("id", &LEAF)]),
    ("gear", &[f("id", &LEAF)]),
    ("discipline", &[f("disciplines", &DISCIPLINES)]),
    (
        "effect_active",
        &[f("effects", &LEAF), f("on", &EFFECT_HOLDER), f("only_mine", &LEAF)],
    ),
    (
        "effect_stacks",
        &[
            f("effects", &LEAF),
            f("on", &EFFECT_HOLDER),
            f("only_mine", &LEAF),
            f("operator", &OPERATOR),
            f("value", &LEAF),
        ],
    ),
    ("ability_used", &[f("abilities", &LEAF), f("within_secs", &LEAF)]),
    (
        "health",
        &[f("on", &EFFECT_HOLDER), f("operator", &OPERATOR), f("percent", &LEAF)],
    ),
    ("all_of", &[f("conditions", &CONDITIONS)]),
    ("any_of", &[f("conditions", &CONDITIONS)]),
    ("not", &[f("condition", &CONDITION)]),
]);
static CONDITIONS: Shape = Shape::List(&CONDITION);

static CHALLENGE_CONDITION: Shape = Shape::Tagged(&[
    ("phase", &[f("phase_ids", &LEAF)]),
    ("source", &[f("match", &ENTITY_FILTER)]),
    ("target", &[f("match", &ENTITY_FILTER)]),
    ("ability", &[f("ability_ids", &LEAF)]),
    ("effect", &[f("effect_ids", &LEAF)]),
    (
        "counter",
        &[f("counter_id", &LEAF), f("operator", &OPERATOR), f("value", &LEAF)],
    ),
    (
        "boss_hp_range",
        &[f("min_hp", &LEAF), f("max_hp", &LEAF), f("npc_id", &LEAF)],
    ),
]);
static CHALLENGE_CONDITIONS: Shape = Shape::List(&CHALLENGE_CONDITION);

// ═══════════════════════════════════════════════════════════════════════════
// Tables
// ═══════════════════════════════════════════════════════════════════════════

static RECT: Shape = Shape::Table(&[
    f("min_x", &LEAF),
    f("max_x", &LEAF),
    f("min_y", &LEAF),
    f("max_y", &LEAF),
]);

static MAP: Shape = Shape::Table(&[
    f("image", &LEAF),
    f("label", &LEAF),
    f("min_x", &LEAF),
    f("max_x", &LEAF),
    f("min_y", &LEAF),
    f("max_y", &LEAF),
    f("rotation", &LEAF),
    f("view", &RECT),
    f("min_z", &LEAF),
    f("max_z", &LEAF),
    f("phases", &LEAF),
]);
static MAPS: Shape = Shape::List(&MAP);

static POSITION: Shape = Shape::Table(&[
    f("entity", &POSITION_ENTITY),
    f("axis", &POSITION_AXIS),
    f("op", &POSITION_OP),
    f("value", &LEAF),
    f("min", &LEAF),
    f("max", &LEAF),
]);
static POSITIONS: Shape = Shape::List(&POSITION);

static AUDIO: Shape = Shape::Table(&[
    f("enabled", &LEAF),
    f("file", &LEAF),
    f("offset", &LEAF),
    f("countdown_start", &LEAF),
    f("countdown_voice", &LEAF),
    f("alert_text", &LEAF).unread(),
]);

static COUNTER_CONDITION: Shape = Shape::Table(&[f("counter_id", &LEAF), f("operator", &OPERATOR), f("value", &LEAF)]);

static HP_MARKER: Shape = Shape::Table(&[
    f("hp_percent", &LEAF),
    f("label", &LEAF),
    f("difficulties", &DIFFICULTIES),
    f("group_size", &GROUP_SIZE),
    f("conditions", &CONDITIONS),
]);
static HP_MARKERS: Shape = Shape::List(&HP_MARKER);

static SHIELD_HP: Shape = Shape::Table(&[
    f("difficulties", &DIFFICULTIES),
    f("group_size", &GROUP_SIZE),
    f("total", &LEAF),
]);
static SHIELD_HPS: Shape = Shape::List(&SHIELD_HP);

static SHIELD: Shape = Shape::Table(&[
    f("label", &LEAF),
    f("start_trigger", &TRIGGER),
    f("end_trigger", &TRIGGER),
    f("total", &LEAF),
    f("hp", &SHIELD_HPS),
    f("icon_ability_id", &LEAF),
]);
static SHIELDS: Shape = Shape::List(&SHIELD);

static ENTITIES: Shape = Shape::Items(
    "entity",
    &[
        f("reset", &LEAF),
        f("name", &LEAF),
        f("ids", &LEAF),
        f("is_boss", &LEAF),
        f("triggers_encounter", &LEAF),
        f("is_kill_target", &LEAF),
        f("show_on_hp_overlay", &LEAF),
        f("hp_markers", &HP_MARKERS),
        f("shields", &SHIELDS),
        f("pushes_at", &LEAF),
        f("can_return", &LEAF),
        f("single_instance", &LEAF),
    ],
);

static PHASES: Shape = Shape::Items(
    "phase",
    &[
        f("reset", &LEAF),
        f("id", &LEAF),
        f("name", &LEAF),
        f("enabled", &LEAF),
        f("display_text", &LEAF),
        f("note", &LEAF),
        f("start_trigger", &TRIGGER).formerly("trigger"),
        f("end_trigger", &TRIGGER),
        f("preceded_by", &LEAF),
        f("conditions", &CONDITIONS),
        f("counter_condition", &COUNTER_CONDITION).deprecated("use a `counter_compare` condition"),
        f("resets_counters", &LEAF),
        f("difficulties", &DIFFICULTIES),
    ],
);

static EFFECT_STACKS: Shape = Shape::Table(&[
    f("effects", &LEAF),
    f("target", &ENTITY_FILTER),
    f("aggregation", &AGGREGATION),
]);

static COUNTERS: Shape = Shape::Items(
    "counter",
    &[
        f("reset", &LEAF),
        f("id", &LEAF),
        f("name", &LEAF),
        f("enabled", &LEAF),
        f("display_text", &LEAF),
        f("note", &LEAF),
        f("increment_on", &TRIGGER),
        f("decrement_on", &TRIGGER),
        f("reset_on", &TRIGGER),
        f("initial_value", &LEAF),
        f("decrement", &LEAF).deprecated("use `decrement_on`"),
        f("set_value", &LEAF),
        f("track_effect_stacks", &EFFECT_STACKS),
    ],
);

static CHALLENGES: Shape = Shape::Items(
    "challenge",
    &[
        f("reset", &LEAF),
        f("id", &LEAF),
        f("name", &LEAF),
        f("display_text", &LEAF),
        f("description", &LEAF),
        f("metric", &METRIC),
        f("conditions", &CHALLENGE_CONDITIONS),
        f("enabled", &LEAF),
        f("color", &LEAF),
        f("columns", &COLUMNS),
        f("difficulties", &DIFFICULTIES),
        f("per_occurrence", &LEAF),
        f("personal_best", &LEAF),
        f("parsely", &LEAF),
    ],
);

static TIMERS: Shape = Shape::Items(
    "timer",
    &[
        f("reset", &LEAF),
        f("id", &LEAF),
        f("name", &LEAF),
        f("display_text", &LEAF),
        f("note", &LEAF),
        f("trigger", &TRIGGER),
        f("duration_secs", &LEAF),
        f("is_alert", &LEAF),
        f("alert_on", &ALERT_ON),
        f("alert_text", &LEAF),
        f("alert_countdown_secs", &LEAF),
        f("color", &LEAF),
        f("icon_ability_id", &LEAF),
        f("conditions", &CONDITIONS),
        f("phases", &LEAF).deprecated("use a `phase_active` condition"),
        f("counter_condition", &COUNTER_CONDITION).deprecated("use a `counter_compare` condition"),
        f("difficulties", &DIFFICULTIES),
        f("group_size", &GROUP_SIZE),
        f("enabled", &LEAF),
        f("can_be_refreshed", &LEAF),
        f("retrigger_lockout_secs", &LEAF),
        f("repeats", &LEAF),
        f("chains_to", &LEAF),
        f("cancel_trigger", &TRIGGER),
        f("alert_at_secs", &LEAF).unread(),
        f("show_on_raid_frames", &LEAF).unread(),
        f("show_at_secs", &LEAF),
        f("display_targets", &TIMER_DISPLAYS).formerly("display_target"),
        f("audio", &AUDIO),
        f("per_target", &LEAF),
        f("per_source", &LEAF),
        f("roles", &ROLES),
        f("wait_for_ability", &LEAF),
        f("hold_on_near_tie", &LEAF),
        f("window_gcds", &LEAF),
        f("moves_timer", &LEAF),
    ],
);

static BOSS: &[Field] = &[
    f("reset", &LEAF),
    f("id", &LEAF),
    f("name", &LEAF),
    f("enabled", &LEAF),
    f("area_name", &LEAF),
    f("area_id", &LEAF),
    f("area_type", &AREA_TYPE),
    f("difficulties", &DIFFICULTIES),
    f("entities", &ENTITIES).also("entity"),
    f("encounter_trigger", &TRIGGER),
    f("encounter_trigger_fallback_secs", &LEAF),
    f("maps", &MAPS).also("map"),
    f("map_pages", &LEAF),
    f("phases", &PHASES).also("phase"),
    f("counters", &COUNTERS).also("counter"),
    f("timer", &TIMERS),
    f("challenges", &CHALLENGES).also("challenge"),
    f("notes", &LEAF),
    f("victory_trigger", &TRIGGER),
    f("hold_combat_until_victory", &LEAF).formerly("has_victory_trigger"),
    f("victory_trigger_difficulties", &DIFFICULTIES),
    f("wipe_revokes_victory", &LEAF),
    f("victory_conditions", &CONDITIONS),
    f("parsely_slug", &LEAF),
    f("is_final_boss", &LEAF),
    f("unexplained_deaths_are_stuck", &LEAF),
    f("is_optional_boss", &LEAF),
];
static BOSSES: Shape = Shape::Items("", BOSS);

static TIMER_START: Shape = Shape::Table(&[f("difficulties", &DIFFICULTIES), f("position", &POSITIONS)]);

static COMBAT_END: Shape = Shape::Table(&[
    f("difficulties", &DIFFICULTIES),
    f("final_kills", &LEAF),
    f("lingering", &LEAF),
]);

static AREA: Shape = Shape::Table(&[
    f("name", &LEAF),
    f("area_id", &LEAF).also("id"),
    f("area_type", &AREA_TYPE),
    f("timer_start", &TIMER_START),
    f("combat_end", &COMBAT_END),
    f("timed_run_minutes", &LEAF),
    f("timed_run_title", &LEAF),
]);

pub(super) static ENCOUNTER_FILE: Shape = Shape::Table(&[f("version", &LEAF), f("area", &AREA), f("boss", &BOSSES)]);

static MODIFIER: Shape = Shape::Table(&[
    f("trigger", &TRIGGER),
    f("adjust_duration_secs", &LEAF),
    f("add_charges", &LEAF),
    f("per_stack", &LEAF),
    f("requires_crit", &LEAF),
    f("refill_duration", &LEAF),
    f("retrigger_lockout_secs", &LEAF).formerly("icd_secs"),
    f("icd_from_application", &LEAF),
    f("icd_affected_by_alacrity", &LEAF),
    f("max_duration_secs", &LEAF),
    f("cancel", &LEAF),
    f("conditions", &CONDITIONS),
]);
static MODIFIERS: Shape = Shape::List(&MODIFIER);

static EFFECT_ALERT: Shape = Shape::Table(&[
    f("on", &ALERT_MOMENT),
    f("text", &LEAF),
    f("stacks", &LEAF),
    f("secs", &LEAF),
    f("sound", &LEAF),
    f("countdown_voice", &LEAF),
    f("conditions", &CONDITIONS),
    f("retrigger_lockout_secs", &LEAF),
]);
static EFFECT_ALERTS: Shape = Shape::List(&EFFECT_ALERT);

static EFFECT_AUDIO: Shape = Shape::Table(&[
    f("enabled", &LEAF),
    f("file", &LEAF).deprecated("use `sound` in `alerts`"),
    f("offset", &LEAF).deprecated("use a `countdown` in `alerts`"),
    f("countdown_start", &LEAF).deprecated("use a `countdown` in `alerts`"),
    f("countdown_voice", &LEAF).deprecated("use a `countdown` in `alerts`"),
    f("alert_text", &LEAF).unread(),
]);

static EFFECTS: Shape = Shape::Items(
    "",
    &[
        f("id", &LEAF),
        f("name", &LEAF),
        f("mirror_name", &LEAF),
        f("display_text", &LEAF),
        f("note", &LEAF),
        f("enabled", &LEAF),
        f("trigger", &TRIGGER),
        f("conditions", &CONDITIONS),
        f("comes_from", &LEAF),
        f("ignore_effect_removed", &LEAF).formerly("fixed_duration"),
        f("refresh_abilities", &REFRESH_ABILITIES),
        f("is_aoe_refresh", &LEAF),
        f("aoe_refresh_immediate", &LEAF),
        f("is_refreshed_on_modify", &LEAF),
        f("default_stacks", &LEAF).formerly("default_charges"),
        f("max_charges", &LEAF),
        f("single_instance_per_target", &LEAF),
        f("duration_secs", &LEAF),
        f("is_affected_by_alacrity", &LEAF),
        f("cooldown_ready_secs", &LEAF),
        f("color", &LEAF),
        f("show_at_secs", &LEAF),
        f("display_targets", &EFFECT_DISPLAYS).formerly("display_target"),
        f("icon_ability_id", &LEAF),
        f("show_icon", &LEAF),
        f("display_source", &LEAF),
        f("show_target", &LEAF),
        f("track_uptime", &LEAF),
        f("track_uptime_after_first", &LEAF),
        f("stack_priority", &LEAF),
        f("show_countdown", &LEAF),
        f("show_single_stack", &LEAF),
        f("content", &EFFECT_CONTENT),
        f("disciplines", &DISCIPLINES),
        f("source_disciplines", &DISCIPLINE_FILTERS),
        f("target_disciplines", &DISCIPLINE_FILTERS),
        f("ignore_refreshes", &LEAF),
        f("retrigger_lockout_secs", &LEAF),
        f("tracked_per", &TRACKED_PER).formerly("refresh_scope"),
        f("persist_past_death", &LEAF),
        f("track_outside_combat", &LEAF),
        f("on_apply_trigger_timer", &LEAF).unread(),
        f("on_expire_trigger_timer", &LEAF).unread(),
        f("is_alert", &LEAF),
        f("alerts", &EFFECT_ALERTS),
        f("alert_text", &LEAF).deprecated("use `alerts`"),
        f("alert_on", &ALERT_ON).deprecated("use `alerts`"),
        f("alert_countdown_secs", &LEAF).deprecated("use `alerts`"),
        f("audio", &EFFECT_AUDIO),
        f("modifiers", &MODIFIERS),
        f("reset", &LEAF),
    ],
);

pub(super) static EFFECT_FILE: Shape =
    Shape::Table(&[f("version", &LEAF), f("dsl_version", &LEAF), f("effect", &EFFECTS)]);

static REFRESH_ABILITY: Shape = Shape::OrTable(&[
    f("ability", &LEAF),
    f("min_stacks", &LEAF),
    f("trigger", &REFRESH_TRIGGER),
    f("ignore_immune_resist", &LEAF),
    f("on_first_damage", &LEAF),
]);
static REFRESH_ABILITIES: Shape = Shape::List(&REFRESH_ABILITY);

/// Fields of the removed ability queue, still present in old files
pub(super) static REMOVED: &[&str] = &[
    "gcd_secs",
    "queue_on_expire",
    "queue_priority",
    "queue_remove_trigger",
    "queue_blocking_timers",
    "queue_blocking_condition",
    "queue_next_audio",
    "queue_countdown_bar",
    "queue_hide_from_next",
];
