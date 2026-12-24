//! An effect as the player sees it: all a UI needs to draw one

use super::*;
use crate::context::resolve;

/// The name is looked up only when asked for: some overlays never need it
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ViewEntity {
    pub id: i64,
    name: IStr,
}

impl ViewEntity {
    pub fn name(self) -> &'static str {
        resolve(self.name)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EffectState {
    Active,
    /// A cooldown that is up again, shown until `ready_until`
    Ready,
}

#[derive(Debug, Clone, Copy)]
pub struct EffectView<'a> {
    /// Definition id
    pub id: &'a str,
    /// The game effect or ability that started it
    pub game_id: u64,
    pub name: &'a str,
    pub display_text: &'a str,
    pub source: ViewEntity,
    /// Whose frame or health bar the effect belongs on
    pub holder: ViewEntity,
    /// Who it was cast on. Not always the holder: a cast shown on no per-target overlay is held by its caster
    pub target: ViewEntity,
    /// Cast by the local player
    pub is_mine: bool,
    pub color: [u8; 4],
    pub icon_ability_id: u64,
    pub stacks: u8,
    pub state: EffectState,
    pub started_at: NaiveDateTime,
    /// `None` = until the game removes it
    pub ends_at: Option<NaiveDateTime>,
    /// `ends_at` plus the ready state
    pub ready_until: Option<NaiveDateTime>,
    pub total_secs: Option<f32>,
    /// The furthest refills can move the end
    pub max_ends_at: Option<NaiveDateTime>,
    pub display_targets: &'a [DisplayTarget],
    /// 0 = from the start
    pub show_at_secs: f32,
    pub show_icon: bool,
    pub show_source: bool,
    pub show_target: bool,
    pub show_countdown: bool,
    /// A lone stack still shows its "1"
    pub show_single_stack: bool,
    pub stack_priority: bool,
    /// `display_text` already carries the stack count
    pub stack_in_text: bool,
}

impl<'a> EffectView<'a> {
    fn new(
        effect: &'a ActiveEffect,
        def: &'a EffectDefinition,
        local_player_id: Option<i64>,
        now: NaiveDateTime,
    ) -> Self {
        let source = ViewEntity {
            id: effect.source_entity_id,
            name: effect.source_name,
        };
        let target = ViewEntity {
            id: effect.cast_target_id.unwrap_or(effect.target_entity_id),
            name: effect.target_name,
        };
        let ready = chrono::Duration::milliseconds((effect.cooldown_ready_secs * 1000.0).round() as i64);
        let ends_at = effect.expires_at.map(|at| at - ready);
        Self {
            id: &effect.definition_id,
            game_id: effect.game_effect_id,
            name: &effect.name,
            display_text: &effect.display_text,
            source,
            holder: if effect.cast_target_id.is_some() {
                source
            } else {
                target
            },
            target,
            is_mine: local_player_id == Some(effect.source_entity_id),
            color: effect.color,
            icon_ability_id: effect.icon_ability_id,
            stacks: effect.stacks,
            state: if ends_at.is_some_and(|at| at <= now) {
                EffectState::Ready
            } else {
                EffectState::Active
            },
            started_at: effect.applied_at,
            ends_at,
            ready_until: effect.expires_at,
            total_secs: effect
                .duration
                .map(|d| (d.as_secs_f32() - effect.cooldown_ready_secs).max(0.0)),
            max_ends_at: effect.max_expires_at,
            display_targets: &effect.display_targets,
            show_at_secs: effect.show_at_secs,
            show_icon: effect.show_icon,
            show_source: effect.display_source,
            show_target: effect.shows_target(),
            show_countdown: def.show_countdown,
            show_single_stack: def.show_single_stack,
            stack_priority: def.stack_priority,
            stack_in_text: effect.stack_in_text(),
        }
    }

    /// 0 in the ready state, `None` without an end
    pub fn remaining(&self, now: NaiveDateTime) -> Option<f32> {
        self.ends_at
            .map(|at| (at - now).num_milliseconds().max(0) as f32 / 1000.0)
    }

    pub fn is_visible(&self, now: NaiveDateTime) -> bool {
        self.show_at_secs <= 0.0 || self.remaining(now).is_none_or(|left| left <= self.show_at_secs)
    }

    /// The count to draw, 0 = none
    pub fn shown_stacks(&self) -> u8 {
        match self.stacks {
            n if self.show_single_stack => n.max(1),
            0 | 1 => 0,
            n => n,
        }
    }
}

impl EffectTracker {
    /// In no particular order; effects past their duration estimate are left out
    pub fn views(&self, now: NaiveDateTime) -> impl Iterator<Item = EffectView<'_>> {
        self.active_effects
            .iter()
            .filter(|(_, effect)| effect.is_displayed())
            .map(move |(key, effect)| EffectView::new(effect, self.definitions.def(key.def), self.local_player_id, now))
    }

    pub fn views_on(&self, target: DisplayTarget, now: NaiveDateTime) -> impl Iterator<Item = EffectView<'_>> {
        self.views(now)
            .filter(move |view| view.display_targets.contains(&target))
    }
}
