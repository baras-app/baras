use baras_types::{AbilitySelector, Condition, EffectHolder, EffectSelector};
use dioxus::prelude::*;

use super::effect_conditions::name_from_id;
use super::effect_kit::KitBuild;
use crate::api;
use crate::components::form_fields::Field;
use crate::components::mirror_names::on_side;

/// A condition the form has no fields for, in words
#[component]
pub(super) fn ConditionLine(condition: Condition, kit: KitBuild, of_caster: bool, is_first: bool) -> Element {
    let is_republic = kit.is_republic;
    let effects = condition.effect_selectors().into_iter().filter_map(|s| match s {
        EffectSelector::Id(id) => Some(on_side(*id, is_republic)),
        EffectSelector::Name(_) => None,
    });
    let abilities = condition.ability_selectors().into_iter().filter_map(|s| match s {
        AbilitySelector::Id(id) => Some(on_side(*id, is_republic)),
        AbilitySelector::Name(_) => None,
    });
    let ids: Vec<u64> = effects.chain(abilities).collect();
    let names = use_resource(use_reactive!(|ids| async move {
        match ids.is_empty() {
            true => Vec::new(),
            false => api::get_ability_names(&ids).await,
        }
    }));
    let names = names.read();
    let words = Words {
        names: names.as_deref().unwrap_or_default(),
        kit: &kit,
        of_caster,
    };
    let (label, text) = match &condition {
        Condition::Not { condition } => ("Unless", words.of(condition, false)),
        _ if is_first => ("If", words.of(&condition, false)),
        _ => ("Also", words.of(&condition, false)),
    };
    rsx! {
        Field { label, span { class: "text-sm", "{text}" } }
    }
}

struct Words<'a> {
    names: &'a [(u64, String)],
    kit: &'a KitBuild,
    of_caster: bool,
}

impl Words<'_> {
    fn of(&self, condition: &Condition, is_inside: bool) -> String {
        let joined = |conditions: &[Condition], word: &str| {
            let parts: Vec<String> = conditions.iter().map(|c| self.of(c, true)).collect();
            match is_inside && parts.len() > 1 {
                true => format!("({})", parts.join(word)),
                false => parts.join(word),
            }
        };
        let by = |only_mine: bool| match (only_mine, self.of_caster) {
            (false, _) => "",
            (true, false) => " applied by you",
            (true, true) => " applied by the caster",
        };
        match condition {
            Condition::AllOf { conditions } => joined(conditions, " and "),
            Condition::AnyOf { conditions } => joined(conditions, " or "),
            Condition::Not { condition } => format!("not ({})", self.of(condition, false)),
            Condition::Talent { id } | Condition::Gear { id } => {
                let name = self.kit.pick_name(id).unwrap_or_else(|| name_from_id(id));
                format!("{name} is picked")
            }
            Condition::Discipline { disciplines } => {
                let who = if self.of_caster { "the caster plays" } else { "you play" };
                let names = disciplines.iter().map(|d| d.name().to_string());
                format!("{who} {}", any_of(names))
            }
            Condition::EffectActive { effects, on, only_mine } => {
                format!("{}{} is on {}", self.effects(effects), by(*only_mine), self.who(*on))
            }
            Condition::EffectStacks {
                effects,
                on,
                only_mine,
                operator,
                value,
            } => format!(
                "{}{} on {} has {} {value} stacks",
                self.effects(effects),
                by(*only_mine),
                self.who(*on),
                operator.label(),
            ),
            Condition::AbilityUsed { abilities, within_secs } => {
                let names = abilities.iter().map(|s| match s {
                    AbilitySelector::Id(id) => self.name(*id),
                    AbilitySelector::Name(name) => name.clone(),
                });
                format!("{} was used in the last {within_secs}s", any_of(names))
            }
            Condition::Health { on, operator, percent } => {
                format!("health of {} is {} {percent}%", self.who(*on), operator.label())
            }
            _ => condition.label().to_string(),
        }
    }

    fn who(&self, on: EffectHolder) -> &'static str {
        match (on, self.of_caster) {
            (EffectHolder::Player, false) => "you",
            (EffectHolder::Player, true) => "the caster",
            (EffectHolder::Target, false) => "your target",
            (EffectHolder::Target, true) => "the caster's target",
            (EffectHolder::HitTarget, _) => "the target hit",
        }
    }

    fn effects(&self, effects: &[EffectSelector]) -> String {
        any_of(effects.iter().map(|s| match s {
            EffectSelector::Id(id) => self.name(*id),
            EffectSelector::Name(name) => name.clone(),
        }))
    }

    fn name(&self, id: u64) -> String {
        let id = on_side(id, self.kit.is_republic);
        (self.names.iter().find(|(of, _)| *of == id)).map_or_else(|| id.to_string(), |(_, name)| name.clone())
    }
}

/// Several ids often share a name
fn any_of(names: impl Iterator<Item = String>) -> String {
    let mut once: Vec<String> = Vec::new();
    for name in names {
        if !once.contains(&name) {
            once.push(name);
        }
    }
    once.join(" or ")
}
