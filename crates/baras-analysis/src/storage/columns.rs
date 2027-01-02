use std::sync::{Arc, LazyLock};

use arrow::array::{
    ArrayBuilder, ArrayRef, BooleanBuilder, Float32Builder, Int32Builder, Int64Builder, StringBuilder,
    TimestampMillisecondBuilder, UInt8Builder, UInt32Builder, UInt64Builder,
};
use arrow::datatypes::{DataType, Field, Schema, SchemaRef, TimeUnit};
use arrow::error::ArrowError;
use arrow::record_batch::RecordBatch;

use super::shield_column::ShieldColumn;
use baras_engine::log::EntityKind;
use baras_engine::{CombatEvent, EventContext};

static SCHEMA: LazyLock<SchemaRef> = LazyLock::new(|| {
    Arc::new(Schema::new(vec![
        // ─── Core Event Identity ─────────────────────────────────────────
        Field::new("timestamp", DataType::Timestamp(TimeUnit::Millisecond, None), false),
        Field::new("line_number", DataType::UInt64, false),
        // ─── Source Entity ───────────────────────────────────────────────
        Field::new("source_id", DataType::Int64, false),
        Field::new("source_name", DataType::Utf8, false),
        Field::new("source_npc_id", DataType::Int64, false),
        Field::new("source_entity_type", DataType::Utf8, false),
        Field::new("source_hp", DataType::Int32, false),
        Field::new("source_max_hp", DataType::Int32, false),
        Field::new("source_x", DataType::Float32, true),
        Field::new("source_y", DataType::Float32, true),
        Field::new("source_z", DataType::Float32, true),
        Field::new("source_facing", DataType::Float32, true),
        // ─── Target Entity ───────────────────────────────────────────────
        Field::new("target_id", DataType::Int64, false),
        Field::new("target_name", DataType::Utf8, false),
        Field::new("target_npc_id", DataType::Int64, false),
        Field::new("target_entity_type", DataType::Utf8, false),
        Field::new("target_is_boss", DataType::Boolean, false),
        Field::new("target_hp", DataType::Int32, false),
        Field::new("target_max_hp", DataType::Int32, false),
        Field::new("target_x", DataType::Float32, true),
        Field::new("target_y", DataType::Float32, true),
        Field::new("target_z", DataType::Float32, true),
        Field::new("target_facing", DataType::Float32, true),
        // ─── Action ──────────────────────────────────────────────────────
        Field::new("ability_id", DataType::Int64, false),
        Field::new("ability_name", DataType::Utf8, false),
        // ─── Effect ──────────────────────────────────────────────────────
        Field::new("effect_id", DataType::Int64, false),
        Field::new("effect_name", DataType::Utf8, false),
        Field::new("effect_type_id", DataType::Int64, false),
        Field::new("effect_type_name", DataType::Utf8, false),
        // ─── Damage Details ──────────────────────────────────────────────
        Field::new("damage", DataType::Int32, false),
        Field::new("damage_effective", DataType::Int32, false),
        Field::new("damage_absorbed", DataType::Int32, false),
        Field::new("damage_type_id", DataType::Int64, false),
        Field::new("damage_type", DataType::Utf8, false),
        Field::new("is_crit", DataType::Boolean, false),
        Field::new("is_reflect", DataType::Boolean, false),
        Field::new("defense_type_id", DataType::Int64, false),
        // ─── Healing Details ─────────────────────────────────────────────
        Field::new("heal_amount", DataType::Int32, false),
        Field::new("heal_effective", DataType::Int32, false),
        // ─── Other Combat Values ─────────────────────────────────────────
        Field::new("threat", DataType::Float32, false),
        Field::new("charges", DataType::Int32, false),
        Field::new("resource_amount", DataType::Float32, false),
        // ─── Denormalized Encounter Metadata ─────────────────────────────
        Field::new("fight_id", DataType::UInt32, false),
        Field::new("combat_time_secs", DataType::Float32, true),
        Field::new("phase_id", DataType::Utf8, true),
        Field::new("phase_name", DataType::Utf8, true),
        Field::new("area_name", DataType::Utf8, false),
        Field::new("boss_name", DataType::Utf8, true),
        Field::new("difficulty", DataType::Utf8, true),
        // ─── Shield Attribution ─────────────────────────────────────────
        Field::new("shield_credits", ShieldColumn::data_type(), true),
        // ─── RaidStarted / RaidEnded ─────────────────────────────────────
        Field::new("raid_encounter_id", DataType::Int64, true),
        Field::new("raid_pull_id", DataType::UInt32, true),
        Field::new("raid_players", DataType::UInt8, true),
        Field::new("raid_difficulty", DataType::UInt8, true),
        Field::new("raid_nightmare", DataType::Boolean, true),
    ]))
});

/// Of a fight's file and of the rows of a fight still going
pub(super) fn encounter_schema() -> SchemaRef {
    Arc::clone(&SCHEMA)
}

/// Written straight into Arrow's own buffers, one row per event
pub(super) struct Columns {
    timestamp: TimestampMillisecondBuilder,
    line_number: UInt64Builder,
    source_id: Int64Builder,
    source_name: StringBuilder,
    source_npc_id: Int64Builder,
    source_entity_type: StringBuilder,
    source_hp: Int32Builder,
    source_max_hp: Int32Builder,
    source_x: Float32Builder,
    source_y: Float32Builder,
    source_z: Float32Builder,
    source_facing: Float32Builder,
    target_id: Int64Builder,
    target_name: StringBuilder,
    target_npc_id: Int64Builder,
    target_entity_type: StringBuilder,
    target_is_boss: BooleanBuilder,
    target_hp: Int32Builder,
    target_max_hp: Int32Builder,
    target_x: Float32Builder,
    target_y: Float32Builder,
    target_z: Float32Builder,
    target_facing: Float32Builder,
    ability_id: Int64Builder,
    ability_name: StringBuilder,
    effect_id: Int64Builder,
    effect_name: StringBuilder,
    effect_type_id: Int64Builder,
    effect_type_name: StringBuilder,
    damage: Int32Builder,
    damage_effective: Int32Builder,
    damage_absorbed: Int32Builder,
    damage_type_id: Int64Builder,
    damage_type: StringBuilder,
    is_crit: BooleanBuilder,
    is_reflect: BooleanBuilder,
    defense_type_id: Int64Builder,
    heal_amount: Int32Builder,
    heal_effective: Int32Builder,
    threat: Float32Builder,
    charges: Int32Builder,
    resource_amount: Float32Builder,
    fight_id: UInt32Builder,
    combat_time_secs: Float32Builder,
    phase_id: StringBuilder,
    phase_name: StringBuilder,
    area_name: StringBuilder,
    boss_name: StringBuilder,
    difficulty: StringBuilder,
    shield_credits: ShieldColumn,
    raid_encounter_id: Int64Builder,
    raid_pull_id: UInt32Builder,
    raid_players: UInt8Builder,
    raid_difficulty: UInt8Builder,
    raid_nightmare: BooleanBuilder,
}

/// `finish` empties the builders, `finish_cloned` copies what is in them
macro_rules! batch {
    ($columns:expr, $finish:ident) => {{
        let columns = $columns;
        let arrays: Vec<ArrayRef> = vec![
            Arc::new(columns.timestamp.$finish()),
            Arc::new(columns.line_number.$finish()),
            Arc::new(columns.source_id.$finish()),
            Arc::new(columns.source_name.$finish()),
            Arc::new(columns.source_npc_id.$finish()),
            Arc::new(columns.source_entity_type.$finish()),
            Arc::new(columns.source_hp.$finish()),
            Arc::new(columns.source_max_hp.$finish()),
            Arc::new(columns.source_x.$finish()),
            Arc::new(columns.source_y.$finish()),
            Arc::new(columns.source_z.$finish()),
            Arc::new(columns.source_facing.$finish()),
            Arc::new(columns.target_id.$finish()),
            Arc::new(columns.target_name.$finish()),
            Arc::new(columns.target_npc_id.$finish()),
            Arc::new(columns.target_entity_type.$finish()),
            Arc::new(columns.target_is_boss.$finish()),
            Arc::new(columns.target_hp.$finish()),
            Arc::new(columns.target_max_hp.$finish()),
            Arc::new(columns.target_x.$finish()),
            Arc::new(columns.target_y.$finish()),
            Arc::new(columns.target_z.$finish()),
            Arc::new(columns.target_facing.$finish()),
            Arc::new(columns.ability_id.$finish()),
            Arc::new(columns.ability_name.$finish()),
            Arc::new(columns.effect_id.$finish()),
            Arc::new(columns.effect_name.$finish()),
            Arc::new(columns.effect_type_id.$finish()),
            Arc::new(columns.effect_type_name.$finish()),
            Arc::new(columns.damage.$finish()),
            Arc::new(columns.damage_effective.$finish()),
            Arc::new(columns.damage_absorbed.$finish()),
            Arc::new(columns.damage_type_id.$finish()),
            Arc::new(columns.damage_type.$finish()),
            Arc::new(columns.is_crit.$finish()),
            Arc::new(columns.is_reflect.$finish()),
            Arc::new(columns.defense_type_id.$finish()),
            Arc::new(columns.heal_amount.$finish()),
            Arc::new(columns.heal_effective.$finish()),
            Arc::new(columns.threat.$finish()),
            Arc::new(columns.charges.$finish()),
            Arc::new(columns.resource_amount.$finish()),
            Arc::new(columns.fight_id.$finish()),
            Arc::new(columns.combat_time_secs.$finish()),
            Arc::new(columns.phase_id.$finish()),
            Arc::new(columns.phase_name.$finish()),
            Arc::new(columns.area_name.$finish()),
            Arc::new(columns.boss_name.$finish()),
            Arc::new(columns.difficulty.$finish()),
            Arc::new(columns.shield_credits.$finish()?),
            Arc::new(columns.raid_encounter_id.$finish()),
            Arc::new(columns.raid_pull_id.$finish()),
            Arc::new(columns.raid_players.$finish()),
            Arc::new(columns.raid_difficulty.$finish()),
            Arc::new(columns.raid_nightmare.$finish()),
        ];
        RecordBatch::try_new(encounter_schema(), arrays)
    }};
}

impl Columns {
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            timestamp: TimestampMillisecondBuilder::with_capacity(capacity),
            line_number: UInt64Builder::with_capacity(capacity),
            source_id: Int64Builder::with_capacity(capacity),
            source_name: StringBuilder::with_capacity(capacity, capacity * 16),
            source_npc_id: Int64Builder::with_capacity(capacity),
            source_entity_type: StringBuilder::with_capacity(capacity, capacity * 8),
            source_hp: Int32Builder::with_capacity(capacity),
            source_max_hp: Int32Builder::with_capacity(capacity),
            source_x: Float32Builder::with_capacity(capacity),
            source_y: Float32Builder::with_capacity(capacity),
            source_z: Float32Builder::with_capacity(capacity),
            source_facing: Float32Builder::with_capacity(capacity),
            target_id: Int64Builder::with_capacity(capacity),
            target_name: StringBuilder::with_capacity(capacity, capacity * 16),
            target_npc_id: Int64Builder::with_capacity(capacity),
            target_entity_type: StringBuilder::with_capacity(capacity, capacity * 8),
            target_is_boss: BooleanBuilder::with_capacity(capacity),
            target_hp: Int32Builder::with_capacity(capacity),
            target_max_hp: Int32Builder::with_capacity(capacity),
            target_x: Float32Builder::with_capacity(capacity),
            target_y: Float32Builder::with_capacity(capacity),
            target_z: Float32Builder::with_capacity(capacity),
            target_facing: Float32Builder::with_capacity(capacity),
            ability_id: Int64Builder::with_capacity(capacity),
            ability_name: StringBuilder::with_capacity(capacity, capacity * 24),
            effect_id: Int64Builder::with_capacity(capacity),
            effect_name: StringBuilder::with_capacity(capacity, capacity * 24),
            effect_type_id: Int64Builder::with_capacity(capacity),
            effect_type_name: StringBuilder::with_capacity(capacity, capacity * 16),
            damage: Int32Builder::with_capacity(capacity),
            damage_effective: Int32Builder::with_capacity(capacity),
            damage_absorbed: Int32Builder::with_capacity(capacity),
            damage_type_id: Int64Builder::with_capacity(capacity),
            damage_type: StringBuilder::with_capacity(capacity, capacity * 12),
            is_crit: BooleanBuilder::with_capacity(capacity),
            is_reflect: BooleanBuilder::with_capacity(capacity),
            defense_type_id: Int64Builder::with_capacity(capacity),
            heal_amount: Int32Builder::with_capacity(capacity),
            heal_effective: Int32Builder::with_capacity(capacity),
            threat: Float32Builder::with_capacity(capacity),
            charges: Int32Builder::with_capacity(capacity),
            resource_amount: Float32Builder::with_capacity(capacity),
            fight_id: UInt32Builder::with_capacity(capacity),
            combat_time_secs: Float32Builder::with_capacity(capacity),
            phase_id: StringBuilder::with_capacity(capacity, capacity * 8),
            phase_name: StringBuilder::with_capacity(capacity, capacity * 16),
            area_name: StringBuilder::with_capacity(capacity, capacity * 24),
            boss_name: StringBuilder::with_capacity(capacity, capacity * 24),
            difficulty: StringBuilder::with_capacity(capacity, capacity * 8),
            shield_credits: ShieldColumn::with_capacity(capacity),
            raid_encounter_id: Int64Builder::with_capacity(capacity),
            raid_pull_id: UInt32Builder::with_capacity(capacity),
            raid_players: UInt8Builder::with_capacity(capacity),
            raid_difficulty: UInt8Builder::with_capacity(capacity),
            raid_nightmare: BooleanBuilder::with_capacity(capacity),
        }
    }

    pub fn len(&self) -> usize {
        self.timestamp.len()
    }

    #[inline]
    pub fn append(&mut self, event: &CombatEvent, fight_id: u32, context: &EventContext<'_>) {
        self.timestamp.append_value(event.timestamp.millis());
        self.line_number.append_value(event.line_number);

        self.source_id.append_value(event.source.id);
        self.source_name.append_value(event.source.name.as_str());
        self.source_npc_id.append_value(event.source.npc_id);
        self.source_entity_type
            .append_value(entity_type_str(&event.source.kind));
        self.source_hp.append_value(event.source.health.0);
        self.source_max_hp.append_value(event.source.health.1);
        let src_pos = event.source.position;
        self.source_x.append_option(src_pos.map(|p| p.x));
        self.source_y.append_option(src_pos.map(|p| p.y));
        self.source_z.append_option(src_pos.map(|p| p.z));
        self.source_facing.append_option(src_pos.map(|p| p.facing));

        self.target_id.append_value(event.target.id);
        self.target_name.append_value(event.target.name.as_str());
        self.target_npc_id.append_value(event.target.npc_id);
        self.target_entity_type
            .append_value(entity_type_str(&event.target.kind));
        self.target_is_boss.append_value(context.target_is_boss);
        self.target_hp.append_value(event.target.health.0);
        self.target_max_hp.append_value(event.target.health.1);
        let tgt_pos = event.target.position;
        self.target_x.append_option(tgt_pos.map(|p| p.x));
        self.target_y.append_option(tgt_pos.map(|p| p.y));
        self.target_z.append_option(tgt_pos.map(|p| p.z));
        self.target_facing.append_option(tgt_pos.map(|p| p.facing));

        self.ability_id.append_value(event.ability.id);
        self.ability_name.append_value(event.ability.name.as_str());

        self.effect_id.append_value(event.effect.id);
        self.effect_name.append_value(event.effect.name.as_str());
        self.effect_type_id.append_value(event.effect.type_id);
        self.effect_type_name.append_value(event.effect.type_name.as_str());

        self.damage.append_value(event.details.damage);
        self.damage_effective.append_value(event.details.damage_effective);
        self.damage_absorbed.append_value(event.details.damage_absorbed);
        self.damage_type_id.append_value(event.details.damage_type_id);
        self.damage_type.append_value(event.details.damage_type.as_str());
        self.is_crit.append_value(event.details.is_crit);
        self.is_reflect.append_value(event.details.is_reflect);
        self.defense_type_id.append_value(event.details.defense_type_id);

        self.heal_amount.append_value(event.details.heal_amount);
        self.heal_effective.append_value(event.details.heal_effective);

        self.threat.append_value(event.details.threat);
        self.charges.append_value(event.details.charges);
        self.resource_amount.append_value(event.details.resource_amount);

        self.fight_id.append_value(fight_id);
        self.combat_time_secs.append_option(context.combat_time_secs);
        self.phase_id.append_option(context.phase_id);
        self.phase_name.append_option(context.phase_name);
        self.area_name.append_value(context.area_name);
        self.boss_name.append_option(context.boss_name);
        self.difficulty.append_option(context.difficulty);
        self.shield_credits.append(context.shield_credits);

        let raid = event.details.raid.as_deref();
        self.raid_encounter_id.append_option(raid.map(|r| r.encounter_id));
        self.raid_pull_id.append_option(raid.map(|r| r.pull_id));
        self.raid_players.append_option(raid.map(|r| r.players));
        self.raid_difficulty.append_option(raid.map(|r| r.difficulty));
        self.raid_nightmare.append_option(raid.map(|r| r.nightmare));
    }

    pub fn take_batch(&mut self) -> Result<RecordBatch, ArrowError> {
        batch!(self, finish)
    }

    pub fn batch(&self) -> Result<RecordBatch, ArrowError> {
        batch!(self, finish_cloned)
    }
}

const fn entity_type_str(entity_type: &EntityKind) -> &'static str {
    match entity_type {
        EntityKind::Player => "Player",
        EntityKind::Npc => "Npc",
        EntityKind::Companion => "Companion",
        EntityKind::Empty => "",
        EntityKind::SelfReference => "Self",
    }
}
