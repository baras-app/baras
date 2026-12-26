use serde::{Deserialize, Serialize};

use crate::{
    Condition, Discipline, DisciplineFilter, DisplayTarget, EffectAlert, EffectAudio, EffectContent, EffectDefinition,
    EffectKind, EffectList, EffectModifier, RefreshAbility, RefreshScope, Trigger,
};

/// An effect as the editor shows it: disciplines by display name, and where it comes from
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EffectListItem {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub mirror_name: Option<String>,
    pub display_text: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
    pub is_user_override: bool,
    pub is_bundled: bool,
    #[serde(default)]
    pub list: EffectList,
    #[serde(default)]
    pub kind: EffectKind,
    /// Modifiers without a trigger leave the duration alone
    #[serde(default)]
    pub is_duration_from_player: bool,
    pub enabled: bool,
    pub trigger: Trigger,
    #[serde(default)]
    pub conditions: Vec<Condition>,
    #[serde(default)]
    pub comes_from: Vec<String>,
    pub ignore_effect_removed: bool,
    pub refresh_abilities: Vec<RefreshAbility>,
    pub is_aoe_refresh: bool,
    #[serde(default)]
    pub aoe_refresh_immediate: bool,
    pub duration_secs: Option<f32>,
    #[serde(default)]
    pub max_charges: Option<u8>,
    pub is_refreshed_on_modify: bool,
    #[serde(default)]
    pub single_instance_per_target: bool,
    pub default_stacks: Option<u8>,
    pub color: Option<[u8; 4]>,
    pub show_at_secs: f32,
    #[serde(default, alias = "display_target")]
    pub display_targets: Vec<DisplayTarget>,
    pub icon_ability_id: Option<u64>,
    pub show_icon: bool,
    pub display_source: bool,
    #[serde(default)]
    pub show_target: bool,
    #[serde(default)]
    pub track_uptime: bool,
    #[serde(default)]
    pub track_uptime_after_first: bool,
    #[serde(default)]
    pub stack_priority: bool,
    #[serde(default = "crate::serde_defaults::default_true")]
    pub show_countdown: bool,
    #[serde(default)]
    pub show_single_stack: bool,
    pub is_affected_by_alacrity: bool,
    pub cooldown_ready_secs: f32,
    #[serde(default)]
    pub content: EffectContent,
    /// Empty = all
    #[serde(default)]
    pub disciplines: Vec<String>,
    /// Empty = no constraint
    #[serde(default)]
    pub source_disciplines: Vec<String>,
    /// Empty = no constraint
    #[serde(default)]
    pub target_disciplines: Vec<String>,
    #[serde(default)]
    pub ignore_refreshes: bool,
    #[serde(default)]
    pub retrigger_lockout_secs: Option<f32>,
    #[serde(default)]
    pub refresh_scope: RefreshScope,
    pub persist_past_death: bool,
    pub track_outside_combat: bool,
    pub on_apply_trigger_timer: Option<String>,
    pub on_expire_trigger_timer: Option<String>,
    #[serde(default)]
    pub is_alert: bool,
    #[serde(default)]
    pub alerts: Vec<EffectAlert>,
    pub audio: EffectAudio,
    #[serde(default)]
    pub modifiers: Vec<EffectModifier>,
}

impl EffectListItem {
    /// `bundled` is the shipped effect with this id
    pub fn from_definition(def: &EffectDefinition, is_user_override: bool, bundled: Option<&EffectDefinition>) -> Self {
        Self {
            id: def.id.clone(),
            name: def.name.clone(),
            mirror_name: def.mirror_name.clone(),
            display_text: def.display_text.clone(),
            note: def.note.clone(),
            is_user_override,
            is_bundled: bundled.is_some(),
            list: bundled.map_or(EffectList::Custom, EffectDefinition::bundled_list),
            kind: bundled.unwrap_or(def).kind(),
            is_duration_from_player: def.is_duration_from_player,
            enabled: def.enabled,
            trigger: def.trigger.clone(),
            conditions: def.conditions.clone(),
            comes_from: def.comes_from.clone(),
            ignore_effect_removed: def.ignore_effect_removed,
            refresh_abilities: def.refresh_abilities.clone(),
            is_aoe_refresh: def.is_aoe_refresh,
            aoe_refresh_immediate: def.aoe_refresh_immediate,
            duration_secs: def.duration_secs,
            max_charges: def.max_charges,
            is_refreshed_on_modify: def.is_refreshed_on_modify,
            single_instance_per_target: def.single_instance_per_target,
            default_stacks: def.default_stacks,
            color: def.color,
            show_at_secs: def.show_at_secs,
            display_targets: def.display_targets.clone(),
            icon_ability_id: def.icon_ability_id,
            show_icon: def.show_icon,
            display_source: def.display_source,
            show_target: def.show_target,
            track_uptime: def.track_uptime,
            track_uptime_after_first: def.track_uptime_after_first,
            stack_priority: def.stack_priority,
            show_countdown: def.show_countdown,
            show_single_stack: def.show_single_stack,
            is_affected_by_alacrity: def.is_affected_by_alacrity,
            cooldown_ready_secs: def.cooldown_ready_secs,
            content: def.content,
            disciplines: def.disciplines.iter().map(|d| d.name().to_string()).collect(),
            source_disciplines: def.source_disciplines.iter().map(|d| d.name().to_string()).collect(),
            target_disciplines: def.target_disciplines.iter().map(|d| d.name().to_string()).collect(),
            ignore_refreshes: def.ignore_refreshes,
            retrigger_lockout_secs: def.retrigger_lockout_secs,
            refresh_scope: def.refresh_scope,
            persist_past_death: def.persist_past_death,
            track_outside_combat: def.track_outside_combat,
            on_apply_trigger_timer: def.on_apply_trigger_timer.clone(),
            on_expire_trigger_timer: def.on_expire_trigger_timer.clone(),
            is_alert: def.is_alert,
            alerts: def.alerts.clone(),
            audio: def.audio.clone(),
            modifiers: def.modifiers.clone(),
        }
    }

    pub fn to_definition(&self) -> EffectDefinition {
        EffectDefinition {
            id: self.id.clone(),
            name: self.name.clone(),
            mirror_name: self.mirror_name.clone(),
            display_text: self.display_text.clone(),
            note: self.note.clone(),
            enabled: self.enabled,
            trigger: self.trigger.clone(),
            conditions: self.conditions.clone(),
            comes_from: self.comes_from.clone(),
            ignore_effect_removed: self.ignore_effect_removed,
            refresh_abilities: self.refresh_abilities.clone(),
            is_aoe_refresh: self.is_aoe_refresh,
            aoe_refresh_immediate: self.aoe_refresh_immediate,
            duration_secs: self.duration_secs,
            max_charges: self.max_charges,
            is_duration_from_player: false,
            is_refreshed_on_modify: self.is_refreshed_on_modify,
            single_instance_per_target: self.single_instance_per_target,
            default_stacks: self.default_stacks,
            color: self.color,
            show_at_secs: self.show_at_secs,
            content: self.content,
            disciplines: self
                .disciplines
                .iter()
                .filter_map(|name| Discipline::from_name(name))
                .collect(),
            source_disciplines: self
                .source_disciplines
                .iter()
                .filter_map(|name| DisciplineFilter::from_name(name))
                .collect(),
            target_disciplines: self
                .target_disciplines
                .iter()
                .filter_map(|name| DisciplineFilter::from_name(name))
                .collect(),
            ignore_refreshes: self.ignore_refreshes,
            retrigger_lockout_secs: self.retrigger_lockout_secs,
            refresh_scope: self.refresh_scope,
            persist_past_death: self.persist_past_death,
            track_outside_combat: self.track_outside_combat,
            on_apply_trigger_timer: self.on_apply_trigger_timer.clone(),
            on_expire_trigger_timer: self.on_expire_trigger_timer.clone(),
            is_alert: self.is_alert,
            alerts: self.alerts.clone(),
            audio: self.audio.clone(),
            display_targets: self.display_targets.clone(),
            icon_ability_id: self.icon_ability_id,
            is_affected_by_alacrity: self.is_affected_by_alacrity,
            cooldown_ready_secs: self.cooldown_ready_secs,
            show_icon: self.show_icon,
            display_source: self.display_source,
            show_target: self.show_target,
            track_uptime: self.track_uptime,
            track_uptime_after_first: self.track_uptime_after_first,
            stack_priority: self.stack_priority,
            show_countdown: self.show_countdown,
            show_single_stack: self.show_single_stack,
            modifiers: self.modifiers.clone(),
        }
    }

    pub fn name_for(&self, is_republic: bool) -> &str {
        super::effect_definition::side_name(&self.name, self.mirror_name.as_deref(), is_republic)
    }

    /// Of the side it is shown for; the other keeps its name
    pub fn rename(&mut self, name: String, is_republic: bool) {
        match &mut self.mirror_name {
            Some(mirror) if is_republic => *mirror = name,
            _ => self.name = name,
        }
    }

    /// Why it can not be saved
    pub fn save_problem(&self) -> Option<&'static str> {
        let starts = |trigger: &Trigger| {
            trigger.starts_effects()
                && match trigger {
                    Trigger::HealthBelow { .. } => true,
                    Trigger::While => !self.conditions.is_empty(),
                    _ => !trigger.effects().is_empty() || !trigger.abilities().is_empty(),
                }
        };
        let branches = self.trigger.branches();
        let has_trigger = !branches.is_empty() && branches.into_iter().all(starts);
        if !has_trigger && self.refresh_abilities.is_empty() {
            return Some("The trigger has nothing to look for");
        }
        let mut conditions = (self.conditions.iter())
            .chain(self.alerts.iter().flat_map(|a| &a.conditions))
            .chain(self.modifiers.iter().flat_map(|m| &m.conditions));
        conditions
            .any(Condition::is_unfilled)
            .then_some("A condition has no effect or ability")
    }
}
