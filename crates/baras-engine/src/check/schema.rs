//! JSON Schema of the two file kinds. Stricter than the loader: an unknown field is an error, so an editor marks it

use schemars::{JsonSchema, SchemaGenerator};
use serde_json::{Map, Value, json};

use super::fields::OLD_TRIGGERS;
use crate::dsl::BossConfig;
use crate::effects::DefinitionConfig;
use crate::effects::user_overrides::FILE_VERSION;

pub fn encounter_schema() -> Value {
    build::<BossConfig>(&[
        ("BossEncounterDefinition", "entities", "entity", false),
        ("BossEncounterDefinition", "maps", "map", false),
        ("BossEncounterDefinition", "phases", "phase", false),
        ("BossEncounterDefinition", "counters", "counter", false),
        ("BossEncounterDefinition", "challenges", "challenge", false),
        (
            "BossEncounterDefinition",
            "hold_combat_until_victory",
            "has_victory_trigger",
            true,
        ),
        ("PhaseDefinition", "start_trigger", "trigger", true),
        ("BossTimerDefinition", "display_targets", "display_target", true),
        ("AreaConfig", "area_id", "id", false),
    ])
}

pub fn effect_schema() -> Value {
    let mut schema = build::<DefinitionConfig>(&[
        ("EffectDefinition", "display_targets", "display_target", true),
        ("EffectDefinition", "ignore_effect_removed", "fixed_duration", true),
        ("EffectDefinition", "default_stacks", "default_charges", true),
        ("EffectDefinition", "tracked_per", "refresh_scope", true),
    ]);
    // The player's own file is version 2, and an entry there may hold only what it changes in a bundled effect
    schema["properties"]["dsl_version"] = json!({ "type": "integer", "minimum": 1 });
    let effect = &mut schema["$defs"]["EffectDefinition"];
    effect["properties"]["reset"] = json!({ "type": "array", "items": { "type": "string" } });
    effect["required"] = json!(["id"]);
    let old = |kind: &str| json!({ "type": kind, "deprecated": true });
    effect["properties"]["alert_text"] = old("string");
    effect["properties"]["alert_on"] =
        json!({ "enum": ["none", "on_apply", "on_expire", "countdown"], "deprecated": true });
    effect["properties"]["alert_countdown_secs"] = old("number");
    let audio = &mut schema["$defs"]["EffectAudio"]["properties"];
    for (key, kind) in [
        ("file", "string"),
        ("offset", "integer"),
        ("countdown_start", "integer"),
        ("countdown_voice", "string"),
    ] {
        audio[key] = old(kind);
    }
    schema["if"] = json!({ "required": ["version"], "properties": { "version": { "const": FILE_VERSION } } });
    schema["else"] = json!({ "properties": { "effect": { "items": { "required": ["name", "trigger"] } } } });
    schema
}

/// `aliases`: (type, field, other name, whether that is an old one). Schemars leaves serde's aliases out.
fn build<T: JsonSchema>(aliases: &[(&str, &str, &str, bool)]) -> Value {
    let mut schema = SchemaGenerator::default().into_root_schema_for::<T>().to_value();
    close(&mut schema, false);
    for (name, field, alias, is_old) in aliases {
        if let Some(definition) = schema["$defs"].get_mut(name).and_then(Value::as_object_mut) {
            add_alias(definition, field, alias, *is_old);
        }
    }
    for (name, value) in OLD_VALUES {
        if let Some(definition) = schema["$defs"].get_mut(name).and_then(Value::as_object_mut) {
            add_old_value(definition, value);
        }
    }
    for branch in schema["$defs"]["Trigger"]["oneOf"].as_array_mut().into_iter().flatten() {
        let tag = &mut branch["properties"]["type"];
        if let Some((old, new)) = OLD_TRIGGERS.iter().find(|(_, new)| tag["const"] == **new) {
            *tag = json!({ "type": "string", "enum": [new, old] });
        }
    }
    schema
}

/// (type, value it still reads)
const OLD_VALUES: [(&str, &str); 6] = [
    ("EntityFilter", "group_members"),
    ("EntityFilter", "group_members_except_local"),
    ("DisplayTarget", "personal_buffs"),
    ("DisplayTarget", "personal_debuffs"),
    ("TimerDisplayTarget", "ability_queue"),
    ("StackDirection", "refreshed"),
];

fn add_old_value(definition: &mut Map<String, Value>, value: &str) {
    if let Some(values) = definition.get_mut("enum").and_then(Value::as_array_mut) {
        values.push(value.into());
    } else if let Some(branches) = definition.get_mut("oneOf").and_then(Value::as_array_mut) {
        branches.push(json!({ "const": value, "deprecated": true }));
    }
}

fn add_alias(definition: &mut Map<String, Value>, field: &str, alias: &str, is_old: bool) {
    let Some(properties) = definition.get_mut("properties").and_then(Value::as_object_mut) else {
        return;
    };
    let Some(mut value) = properties.get(field).cloned() else {
        return;
    };
    if is_old && let Some(value) = value.as_object_mut() {
        value.insert("deprecated".into(), true.into());
    }
    properties.insert(alias.into(), value);

    if let Some(required) = definition.get_mut("required").and_then(Value::as_array_mut)
        && let Some(index) = required.iter().position(|r| r == field)
    {
        required.remove(index);
        let either = json!([{ "required": [field] }, { "required": [alias] }]);
        definition.insert("anyOf".into(), either);
    }
}

const BRANCHES: [&str; 3] = ["oneOf", "anyOf", "allOf"];

/// Forbids unknown fields. A flattened enum's branches stay open, since each sees the fields of the whole table.
fn close(schema: &mut Value, is_branch: bool) {
    let Some(map) = schema.as_object_mut() else { return };
    let has_fields = map.contains_key("properties");
    let has_branches = has_fields && BRANCHES.iter().any(|b| map.contains_key(*b));
    if has_fields {
        map.remove("additionalProperties");
        if !is_branch {
            let keyword = if has_branches {
                "unevaluatedProperties"
            } else {
                "additionalProperties"
            };
            map.insert(keyword.into(), false.into());
        }
    }
    for (key, value) in map.iter_mut() {
        match key.as_str() {
            "properties" | "$defs" => {
                let children = value.as_object_mut().into_iter().flatten();
                children.for_each(|(_, child)| close(child, false));
            }
            "items" => close(value, false),
            key if BRANCHES.contains(&key) => {
                let children = value.as_array_mut().into_iter().flatten();
                children.for_each(|child| close(child, has_branches || is_branch));
            }
            _ => {}
        }
    }
}
