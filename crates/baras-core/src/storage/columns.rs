use std::sync::{Arc, LazyLock};

use arrow::array::{
    ArrayBuilder, ArrayRef, BooleanBuilder, Float32Builder, Int32Builder, Int64Builder, StringBuilder,
    TimestampMillisecondBuilder, UInt32Builder, UInt64Builder,
};
use arrow::datatypes::{DataType, Field, Schema, SchemaRef, TimeUnit};
use arrow::error::ArrowError;
use arrow::record_batch::RecordBatch;

use super::shield_column::ShieldColumn;
use crate::combat_log::{CombatEvent, EntityType};
use crate::context::resolve;
use crate::engine::EventContext;

static SCHEMA: LazyLock<SchemaRef> = LazyLock::new(|| {
    Arc::new(Schema::new(vec![
        // ─── Core Event Identity ─────────────────────────────────────────
        Field::new("timestamp", DataType::Timestamp(TimeUnit::Millisecond, None), false),
        Field::new("line_number", DataType::UInt64, false),
        // ─── Source Entity ───────────────────────────────────────────────
        Field::new("source_id", DataType::Int64, false),
        Field::new("source_name", DataType::Utf8, false),
        Field::new("source_class_id", DataType::Int64, false),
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
        Field::new("target_class_id", DataType::Int64, false),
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
        Field::new("dmg_amount", DataType::Int32, false),
        Field::new("dmg_effective", DataType::Int32, false),
        Field::new("dmg_absorbed", DataType::Int32, false),
        Field::new("dmg_type_id", DataType::Int64, false),
        Field::new("dmg_type", DataType::Utf8, false),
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
        Field::new("encounter_idx", DataType::UInt32, false),
        Field::new("combat_time_secs", DataType::Float32, true),
        Field::new("phase_id", DataType::Utf8, true),
        Field::new("phase_name", DataType::Utf8, true),
        Field::new("area_name", DataType::Utf8, false),
        Field::new("boss_name", DataType::Utf8, true),
        Field::new("difficulty", DataType::Utf8, true),
        // ─── Shield Attribution ─────────────────────────────────────────
        Field::new("shield_credits", ShieldColumn::data_type(), true),
    ]))
});

/// Of a pull's file and of the rows of a fight still going
pub(super) fn encounter_schema() -> SchemaRef {
    Arc::clone(&SCHEMA)
}

/// Written straight into Arrow's own buffers, one row per event
pub(super) struct Columns {
    timestamp: TimestampMillisecondBuilder,
    line_number: UInt64Builder,
    source_id: Int64Builder,
    source_name: StringBuilder,
    source_class_id: Int64Builder,
    source_entity_type: StringBuilder,
    source_hp: Int32Builder,
    source_max_hp: Int32Builder,
    source_x: Float32Builder,
    source_y: Float32Builder,
    source_z: Float32Builder,
    source_facing: Float32Builder,
    target_id: Int64Builder,
    target_name: StringBuilder,
    target_class_id: Int64Builder,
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
    dmg_amount: Int32Builder,
    dmg_effective: Int32Builder,
    dmg_absorbed: Int32Builder,
    dmg_type_id: Int64Builder,
    dmg_type: StringBuilder,
    is_crit: BooleanBuilder,
    is_reflect: BooleanBuilder,
    defense_type_id: Int64Builder,
    heal_amount: Int32Builder,
    heal_effective: Int32Builder,
    threat: Float32Builder,
    charges: Int32Builder,
    resource_amount: Float32Builder,
    encounter_idx: UInt32Builder,
    combat_time_secs: Float32Builder,
    phase_id: StringBuilder,
    phase_name: StringBuilder,
    area_name: StringBuilder,
    boss_name: StringBuilder,
    difficulty: StringBuilder,
    shield_credits: ShieldColumn,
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
            Arc::new(columns.source_class_id.$finish()),
            Arc::new(columns.source_entity_type.$finish()),
            Arc::new(columns.source_hp.$finish()),
            Arc::new(columns.source_max_hp.$finish()),
            Arc::new(columns.source_x.$finish()),
            Arc::new(columns.source_y.$finish()),
            Arc::new(columns.source_z.$finish()),
            Arc::new(columns.source_facing.$finish()),
            Arc::new(columns.target_id.$finish()),
            Arc::new(columns.target_name.$finish()),
            Arc::new(columns.target_class_id.$finish()),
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
            Arc::new(columns.dmg_amount.$finish()),
            Arc::new(columns.dmg_effective.$finish()),
            Arc::new(columns.dmg_absorbed.$finish()),
            Arc::new(columns.dmg_type_id.$finish()),
            Arc::new(columns.dmg_type.$finish()),
            Arc::new(columns.is_crit.$finish()),
            Arc::new(columns.is_reflect.$finish()),
            Arc::new(columns.defense_type_id.$finish()),
            Arc::new(columns.heal_amount.$finish()),
            Arc::new(columns.heal_effective.$finish()),
            Arc::new(columns.threat.$finish()),
            Arc::new(columns.charges.$finish()),
            Arc::new(columns.resource_amount.$finish()),
            Arc::new(columns.encounter_idx.$finish()),
            Arc::new(columns.combat_time_secs.$finish()),
            Arc::new(columns.phase_id.$finish()),
            Arc::new(columns.phase_name.$finish()),
            Arc::new(columns.area_name.$finish()),
            Arc::new(columns.boss_name.$finish()),
            Arc::new(columns.difficulty.$finish()),
            Arc::new(columns.shield_credits.$finish()?),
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
            source_class_id: Int64Builder::with_capacity(capacity),
            source_entity_type: StringBuilder::with_capacity(capacity, capacity * 8),
            source_hp: Int32Builder::with_capacity(capacity),
            source_max_hp: Int32Builder::with_capacity(capacity),
            source_x: Float32Builder::with_capacity(capacity),
            source_y: Float32Builder::with_capacity(capacity),
            source_z: Float32Builder::with_capacity(capacity),
            source_facing: Float32Builder::with_capacity(capacity),
            target_id: Int64Builder::with_capacity(capacity),
            target_name: StringBuilder::with_capacity(capacity, capacity * 16),
            target_class_id: Int64Builder::with_capacity(capacity),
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
            dmg_amount: Int32Builder::with_capacity(capacity),
            dmg_effective: Int32Builder::with_capacity(capacity),
            dmg_absorbed: Int32Builder::with_capacity(capacity),
            dmg_type_id: Int64Builder::with_capacity(capacity),
            dmg_type: StringBuilder::with_capacity(capacity, capacity * 12),
            is_crit: BooleanBuilder::with_capacity(capacity),
            is_reflect: BooleanBuilder::with_capacity(capacity),
            defense_type_id: Int64Builder::with_capacity(capacity),
            heal_amount: Int32Builder::with_capacity(capacity),
            heal_effective: Int32Builder::with_capacity(capacity),
            threat: Float32Builder::with_capacity(capacity),
            charges: Int32Builder::with_capacity(capacity),
            resource_amount: Float32Builder::with_capacity(capacity),
            encounter_idx: UInt32Builder::with_capacity(capacity),
            combat_time_secs: Float32Builder::with_capacity(capacity),
            phase_id: StringBuilder::with_capacity(capacity, capacity * 8),
            phase_name: StringBuilder::with_capacity(capacity, capacity * 16),
            area_name: StringBuilder::with_capacity(capacity, capacity * 24),
            boss_name: StringBuilder::with_capacity(capacity, capacity * 24),
            difficulty: StringBuilder::with_capacity(capacity, capacity * 8),
            shield_credits: ShieldColumn::with_capacity(capacity),
        }
    }

    pub fn len(&self) -> usize {
        self.timestamp.len()
    }

    #[inline]
    pub fn append(&mut self, event: &CombatEvent, encounter_idx: u32, context: &EventContext<'_>) {
        self.timestamp
            .append_value(event.timestamp.and_utc().timestamp_millis());
        self.line_number.append_value(event.line_number);

        self.source_id.append_value(event.source_entity.log_id);
        self.source_name.append_value(resolve(event.source_entity.name));
        self.source_class_id.append_value(event.source_entity.class_id);
        self.source_entity_type
            .append_value(entity_type_str(&event.source_entity.entity_type));
        self.source_hp.append_value(event.source_entity.health.0);
        self.source_max_hp.append_value(event.source_entity.health.1);
        let src_pos = event.source_entity.position;
        self.source_x.append_option(src_pos.map(|p| p.x));
        self.source_y.append_option(src_pos.map(|p| p.y));
        self.source_z.append_option(src_pos.map(|p| p.z));
        self.source_facing.append_option(src_pos.map(|p| p.facing));

        self.target_id.append_value(event.target_entity.log_id);
        self.target_name.append_value(resolve(event.target_entity.name));
        self.target_class_id.append_value(event.target_entity.class_id);
        self.target_entity_type
            .append_value(entity_type_str(&event.target_entity.entity_type));
        self.target_is_boss.append_value(context.target_is_boss);
        self.target_hp.append_value(event.target_entity.health.0);
        self.target_max_hp.append_value(event.target_entity.health.1);
        let tgt_pos = event.target_entity.position;
        self.target_x.append_option(tgt_pos.map(|p| p.x));
        self.target_y.append_option(tgt_pos.map(|p| p.y));
        self.target_z.append_option(tgt_pos.map(|p| p.z));
        self.target_facing.append_option(tgt_pos.map(|p| p.facing));

        self.ability_id.append_value(event.action.action_id);
        self.ability_name.append_value(resolve(event.action.name));

        self.effect_id.append_value(event.effect.effect_id);
        self.effect_name.append_value(resolve(event.effect.effect_name));
        self.effect_type_id.append_value(event.effect.type_id);
        self.effect_type_name.append_value(resolve(event.effect.type_name));

        self.dmg_amount.append_value(event.details.dmg_amount);
        self.dmg_effective.append_value(event.details.dmg_effective);
        self.dmg_absorbed.append_value(event.details.dmg_absorbed);
        self.dmg_type_id.append_value(event.details.dmg_type_id);
        self.dmg_type.append_value(resolve(event.details.dmg_type));
        self.is_crit.append_value(event.details.is_crit);
        self.is_reflect.append_value(event.details.is_reflect);
        self.defense_type_id.append_value(event.details.defense_type_id);

        self.heal_amount.append_value(event.details.heal_amount);
        self.heal_effective.append_value(event.details.heal_effective);

        self.threat.append_value(event.details.threat);
        self.charges.append_value(event.details.charges);
        self.resource_amount.append_value(event.details.resource_amount);

        self.encounter_idx.append_value(encounter_idx);
        self.combat_time_secs.append_option(context.combat_time_secs);
        self.phase_id.append_option(context.phase_id);
        self.phase_name.append_option(context.phase_name);
        self.area_name.append_value(context.area_name);
        self.boss_name.append_option(context.boss_name);
        self.difficulty.append_option(context.difficulty);
        self.shield_credits.append(context.shield_credits);
    }

    pub fn take_batch(&mut self) -> Result<RecordBatch, ArrowError> {
        batch!(self, finish)
    }

    pub fn batch(&self) -> Result<RecordBatch, ArrowError> {
        batch!(self, finish_cloned)
    }
}

const fn entity_type_str(entity_type: &EntityType) -> &'static str {
    match entity_type {
        EntityType::Player => "Player",
        EntityType::Npc => "Npc",
        EntityType::Companion => "Companion",
        EntityType::Empty => "",
        EntityType::SelfReference => "Self",
    }
}
