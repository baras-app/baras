//! Convert the upstream wire format into BARAS effect definitions.

use std::collections::BTreeMap;

use baras_types::{ChargeDirection, MitigationType, RefreshScope};
use serde::Deserialize;

use super::{CatalogueMeta, EffectDefinition};
use crate::dsl::{EntityFilter, Trigger};
use crate::effects::{AbilitySelector, DisplayTarget, EffectSelector, RefreshAbility};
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

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Mechanics {
    refreshed_by: Vec<RefreshAbility>,
    is_aoe_refresh: bool,
    aoe_refresh_immediate: bool,
    is_refreshed_on_modify: bool,
    default_charges: Option<u8>,
    single_instance_per_target: bool,
    ignore_effect_removed: bool,
    ignore_refreshes: bool,
    refresh_scope: RefreshScope,
    duration_rules: Vec<DurationRule>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DurationRule {
    trigger: EventFacts,
    adjust_duration_secs: Option<f32>,
    max_duration_secs: Option<f32>,
    icd_secs: Option<f32>,
    #[serde(default)]
    refill_duration: bool,
    #[serde(default)]
    cancel: bool,
    #[serde(default)]
    requires_crit: bool,
}

#[derive(Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Participant {
    #[serde(rename = "self")]
    Local,
    Others,
    Player,
    OtherEntity,
    Boss,
    #[default]
    Any,
}

impl From<Participant> for EntityFilter {
    fn from(value: Participant) -> Self {
        match value {
            Participant::Local => Self::LocalPlayer,
            Participant::Others => Self::OtherPlayers,
            Participant::Player => Self::AnyPlayer,
            Participant::OtherEntity => Self::AnyExceptLocal,
            Participant::Boss => Self::Boss,
            Participant::Any => Self::Any,
        }
    }
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum EventKind {
    Cast,
    Applied,
    Removed,
    Heal,
    HealDealt,
    DamageReceived,
    StackChange,
    OwnStackChange,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EventFacts {
    #[serde(rename = "type")]
    kind: EventKind,
    #[serde(default)]
    ids: Vec<u64>,
    #[serde(default)]
    names: Vec<String>,
    #[serde(default)]
    source: Participant,
    #[serde(default)]
    target: Participant,
    direction: Option<ChargeDirection>,
    #[serde(default)]
    mitigation: Vec<MitigationType>,
}

impl EventFacts {
    fn into_trigger(self) -> Trigger {
        let Self {
            kind,
            ids,
            names,
            source,
            target,
            direction,
            mitigation,
        } = self;
        let (source, target) = (source.into(), target.into());
        let position = Vec::new();
        let abilities = || {
            ids.iter()
                .copied()
                .map(AbilitySelector::Id)
                .chain(names.iter().cloned().map(AbilitySelector::Name))
                .collect()
        };
        let effects = || {
            ids.iter()
                .copied()
                .map(EffectSelector::Id)
                .chain(names.iter().cloned().map(EffectSelector::Name))
                .collect()
        };
        match kind {
            EventKind::Cast => Trigger::AbilityCast {
                abilities: abilities(),
                source,
                target,
                position,
            },
            EventKind::Applied => Trigger::EffectApplied {
                effects: effects(),
                source,
                target,
                position,
            },
            EventKind::Removed => Trigger::EffectRemoved {
                effects: effects(),
                source,
                target,
                position,
            },
            EventKind::Heal => Trigger::HealingTaken {
                abilities: abilities(),
                source,
                target,
                position,
            },
            EventKind::HealDealt => Trigger::HealingDealt {
                abilities: abilities(),
                source,
                target,
                position,
            },
            EventKind::DamageReceived => Trigger::DamageTaken {
                abilities: abilities(),
                source,
                target,
                mitigation,
                position,
            },
            EventKind::StackChange => Trigger::ChargesChanged {
                effects: effects(),
                direction,
            },
            EventKind::OwnStackChange => Trigger::SelfChargesChanged { direction },
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Presentation {
    color: Option<[u8; 4]>,
    cooldown_ready_secs: Option<f32>,
    display_targets: Option<Vec<DisplayTarget>>,
    display_text: Option<String>,
    track_outside_combat: Option<bool>,
    track_uptime: Option<bool>,
    show_single_stack: Option<bool>,
    stack_priority: Option<bool>,
}

const PRESENTATION: &str = include_str!("../../../../../definitions/catalogue-presentation.toml");

static OVERRIDES: std::sync::LazyLock<BTreeMap<String, Presentation>> =
    std::sync::LazyLock::new(|| toml::from_str(PRESENTATION).expect("bundled catalogue presentation must parse"));

impl EffectFacts {
    pub(super) fn into_definition(self) -> Result<(EffectDefinition, CatalogueMeta), String> {
        let Self {
            id,
            name,
            trigger,
            duration_secs,
            alacrity,
            disciplines,
            icon,
            mechanics,
            meta,
        } = self;
        if id.trim().is_empty()
            || name.trim().is_empty()
            || trigger.ids.is_empty()
            || disciplines.is_empty()
            || duration_secs.is_some_and(|s| !s.is_finite() || s < 0.0)
        {
            return Err(format!("Invalid catalogue effect {id:?}"));
        }
        let (target, item_color) = category_defaults(&meta.category)?;
        // As the built-in effects do: a cooldown shows Ready for 10 s, DoTs and debuffs end with combat
        let ready_secs = if meta.category == "cooldown" { 10.0 } else { 0.0 };
        let track_outside_combat = !matches!(meta.category.as_str(), "dot" | "debuff");
        let color = item_color.or_else(|| class_color(&id));
        let display_text = (meta.category == "cooldown")
            .then(|| name.strip_suffix(" Cooldown"))
            .flatten();
        let Mechanics {
            refreshed_by,
            is_aoe_refresh,
            aoe_refresh_immediate,
            is_refreshed_on_modify,
            default_charges,
            single_instance_per_target,
            ignore_effect_removed,
            ignore_refreshes,
            refresh_scope,
            duration_rules,
        } = mechanics;
        let mut modifiers = Vec::new();
        for rule in duration_rules {
            let DurationRule {
                trigger,
                adjust_duration_secs,
                max_duration_secs,
                icd_secs,
                refill_duration,
                cancel,
                requires_crit,
            } = rule;
            modifiers.push(serde_json::json!({
                "trigger": trigger.into_trigger(), "adjust_duration_secs": adjust_duration_secs.unwrap_or_default(),
                "max_duration_secs": max_duration_secs, "icd_secs": icd_secs, "refill_duration": refill_duration,
                "cancel": cancel, "requires_crit": requires_crit,
            }));
        }
        let mut def: EffectDefinition = serde_json::from_value(serde_json::json!({
            "id": id, "name": name, "enabled": false, "trigger": trigger.into_trigger(), "duration_secs": duration_secs,
            "is_affected_by_alacrity": alacrity, "disciplines": disciplines, "icon_ability_id": icon,
            "display_targets": [target], "color": color, "display_text": display_text, "refresh_abilities": refreshed_by,
            "is_aoe_refresh": is_aoe_refresh, "aoe_refresh_immediate": aoe_refresh_immediate,
            "is_refreshed_on_modify": is_refreshed_on_modify, "default_charges": default_charges,
            "single_instance_per_target": single_instance_per_target, "ignore_effect_removed": ignore_effect_removed,
            "ignore_refreshes": ignore_refreshes, "refresh_scope": refresh_scope, "modifiers": modifiers,
            "cooldown_ready_secs": ready_secs, "track_outside_combat": track_outside_combat,
        })).map_err(|e| format!("Invalid mechanics for {id}: {e}"))?;
        if let Some(over) = OVERRIDES.get(&def.id) {
            def.color = over.color.or(def.color);
            def.cooldown_ready_secs = over.cooldown_ready_secs.unwrap_or(def.cooldown_ready_secs);
            if let Some(targets) = &over.display_targets {
                def.display_targets.clone_from(targets);
            }
            if let Some(text) = &over.display_text {
                def.display_text = (!text.is_empty()).then(|| text.clone());
            }
            def.track_outside_combat = over.track_outside_combat.unwrap_or(def.track_outside_combat);
            def.track_uptime = over.track_uptime.unwrap_or(def.track_uptime);
            def.show_single_stack = over.show_single_stack.unwrap_or(def.show_single_stack);
            def.stack_priority = over.stack_priority.unwrap_or(def.stack_priority);
        }
        Ok((def, meta))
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
