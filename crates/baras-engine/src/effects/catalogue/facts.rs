//! Convert the upstream wire format into BARAS effect definitions.

use std::collections::HashMap;
use std::sync::LazyLock;

use baras_types::RefreshScope;
use serde::{Deserialize, Serialize, Serializer};
use serde_json::{Map, Value, json};

use super::{CatalogueMeta, EffectDefinition};
use crate::effects::{DisplayTarget, RefreshAbility};
use crate::game_data::Discipline;

#[derive(Deserialize)]
pub(super) struct EffectFacts {
    id: String,
    name: String,
    trigger: EventFacts,
    duration_secs: Option<f32>,
    #[serde(default)]
    alacrity: bool,
    disciplines: Vec<Discipline>,
    icon: Option<u64>,
    #[serde(default)]
    mechanics: Mechanics,
    #[serde(flatten)]
    meta: CatalogueMeta,
}

/// Read under the wire format's names, written under the DSL's
#[derive(Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
struct Mechanics {
    #[serde(rename(serialize = "refresh_abilities"))]
    refreshed_by: Vec<RefreshAbility>,
    is_aoe_refresh: bool,
    aoe_refresh_immediate: bool,
    is_refreshed_on_modify: bool,
    default_charges: Option<u8>,
    single_instance_per_target: bool,
    ignore_effect_removed: bool,
    ignore_refreshes: bool,
    refresh_scope: RefreshScope,
    #[serde(rename(serialize = "modifiers"))]
    duration_rules: Vec<DurationRule>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct DurationRule {
    trigger: EventFacts,
    #[serde(default)]
    adjust_duration_secs: f32,
    max_duration_secs: Option<f32>,
    icd_secs: Option<f32>,
    #[serde(default)]
    refill_duration: bool,
    #[serde(default)]
    cancel: bool,
    #[serde(default)]
    requires_crit: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EventFacts {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    ids: Vec<u64>,
    #[serde(default)]
    names: Vec<String>,
    #[serde(default)]
    source: String,
    #[serde(default)]
    target: String,
    direction: Option<String>,
    #[serde(default)]
    mitigation: Vec<String>,
}

/// As the DSL trigger, which reads only the fields its type has
impl Serialize for EventFacts {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let ids = self.ids.iter().map(|id| json!(id));
        let selectors: Vec<Value> = ids.chain(self.names.iter().map(|name| json!(name))).collect();
        json!({
            "type": dsl_word(&self.kind), "abilities": selectors, "effects": selectors,
            "source": dsl_word(&self.source), "target": dsl_word(&self.target),
            "direction": self.direction, "mitigation": self.mitigation,
        })
        .serialize(serializer)
    }
}

/// The DSL's word for an event or a participant; it refuses the ones neither knows
fn dsl_word(word: &str) -> &str {
    match word {
        "cast" => "ability_cast",
        "applied" => "effect_applied",
        "removed" => "effect_removed",
        "heal" => "healing_taken",
        "heal_dealt" => "healing_dealt",
        "damage_received" => "damage_taken",
        "stack_change" => "charges_changed",
        "own_stack_change" => "self_charges_changed",
        "self" => "local_player",
        "others" => "other_players",
        "player" => "any_player",
        "other_entity" => "any_except_local",
        "" => "any",
        same => same,
    }
}

const PRESENTATION: &str = include_str!("../../../../../definitions/catalogue-presentation.toml");

/// Definition fields that differ from the defaults below, by effect id
pub(super) static OVERRIDES: LazyLock<HashMap<String, Map<String, Value>>> =
    LazyLock::new(|| toml::from_str(PRESENTATION).expect("bundled catalogue presentation must parse"));

impl EffectFacts {
    pub(super) fn into_definition(self) -> Result<(EffectDefinition, CatalogueMeta), String> {
        let id = &self.id;
        if id.trim().is_empty()
            || self.name.trim().is_empty()
            || self.trigger.ids.is_empty()
            || self.disciplines.is_empty()
            || self.duration_secs.is_some_and(|s| !s.is_finite() || s < 0.0)
        {
            return Err(format!("Invalid catalogue effect {id:?}"));
        }
        let category = self.meta.category.as_str();
        let (target, item_color) = category_defaults(category)?;
        let is_cooldown = category == "cooldown";
        // As the built-in effects do: a cooldown shows Ready for 10 s, DoTs and debuffs end with combat
        let defaults = json!({
            "id": id, "name": self.name, "enabled": false, "trigger": self.trigger, "duration_secs": self.duration_secs,
            "is_affected_by_alacrity": self.alacrity, "disciplines": self.disciplines, "icon_ability_id": self.icon,
            "display_targets": [target], "color": item_color.or_else(|| class_color(id)),
            "display_text": self.name.strip_suffix(" Cooldown").filter(|_| is_cooldown),
            "cooldown_ready_secs": if is_cooldown { 10.0 } else { 0.0 },
            "track_outside_combat": !matches!(category, "dot" | "debuff"),
        });
        let mut fields = OVERRIDES.get(id).cloned().unwrap_or_default();
        for (key, value) in [defaults, json!(self.mechanics)]
            .iter()
            .filter_map(Value::as_object)
            .flatten()
        {
            fields.entry(key).or_insert_with(|| value.clone());
        }
        let mut def: EffectDefinition =
            serde_json::from_value(fields.into()).map_err(|e| format!("Invalid catalogue effect {id}: {e}"))?;
        // An exception can only clear the text by leaving it empty
        def.display_text = def.display_text.filter(|text| !text.is_empty());
        Ok((def, self.meta))
    }
}

fn category_defaults(category: &str) -> Result<(DisplayTarget, Option<[u8; 4]>), String> {
    use DisplayTarget::{Cooldowns, DotTracker, EffectsA, EffectsB, RaidFrames};
    Ok(match category {
        "buff" | "proc" | "defensive" => (EffectsA, None),
        "self_debuff" => (EffectsB, None),
        "hot" => (RaidFrames, None),
        "dot" | "debuff" => (DotTracker, None),
        "cooldown" => (Cooldowns, None),
        "tactical" => (EffectsA, Some([205, 175, 95, 255])),
        "implant" => (EffectsA, Some([215, 120, 195, 255])),
        "relic" => (EffectsA, Some([90, 185, 200, 255])),
        _ => return Err(format!("Unknown catalogue category {category:?}")),
    })
}

fn class_color(id: &str) -> Option<[u8; 4]> {
    Some(match id.split_once('.')?.0 {
        "assassin_shadow" => [120, 60, 160, 255],
        "sorcerer_sage" => [150, 90, 210, 255],
        "juggernaut_guardian" => [200, 60, 50, 255],
        "marauder_sentinel" => [230, 110, 40, 255],
        "mercenary_commando" => [60, 140, 210, 255],
        "powertech_vanguard" => [230, 180, 40, 255],
        "operative_scoundrel" => [60, 170, 110, 255],
        "sniper_gunslinger" => [110, 150, 80, 255],
        "warrior_knight" => [215, 85, 45, 255],
        "inquisitor_consular" => [135, 75, 185, 255],
        "bounty_hunter_trooper" => [145, 160, 125, 255],
        "agent_smuggler" => [85, 160, 95, 255],
        _ => return None,
    })
}
