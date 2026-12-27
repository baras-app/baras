use super::Players;
use crate::dsl::Trigger;
use crate::effects::EffectDefinition;
use crate::fight::matching::trigger_eval::FilterContext;
use crate::fight::matching::{EntityFilterMatching, matches_source_target_filters};
use crate::fight::{Fight, PvpFaction};
use crate::game_data::DisciplineFilter;
use crate::log::EntityKind;
use crate::signal::Party;

impl Players {
    /// Beneficial effects only land on teammates, so a cast from the local player (or in PvP a classified
    /// friendly) proves the target. In PvP an unknown pair must not register: an enemy healer's Kolto Shell
    /// would pull enemies onto the raid frames.
    pub(in crate::effects) fn may_need_frame(&self, source_id: i64, target_id: i64, encounter: &Fight) -> bool {
        if self.local_id == Some(source_id) || !encounter.is_pvp() {
            return true;
        }
        let local = self.local_id.unwrap_or(0);
        let factions = &encounter.pvp.factions;
        factions.faction_of(source_id, local) == Some(PvpFaction::Friendly)
            || factions.faction_of(target_id, local) == Some(PvpFaction::Friendly)
    }

    /// Empty = no constraint; NPCs, companions and players of unseen discipline never match.
    pub(in crate::effects) fn matches_entity_disciplines(
        &self,
        filters: &[DisciplineFilter],
        entity_id: i64,
        entity_type: EntityKind,
    ) -> bool {
        if filters.is_empty() {
            return true;
        }
        entity_type == EntityKind::Player
            && self
                .disciplines
                .get(&entity_id)
                .is_some_and(|d| filters.iter().any(|f| f.matches(*d)))
    }

    pub(in crate::effects) fn local_target_id(&self) -> Option<i64> {
        self.local_id
            .and_then(|id| self.targets.get(&id).map(|target| target.id))
    }

    pub(in crate::effects) fn filter_ctx<'a>(&self, encounter: &'a Fight) -> FilterContext<'a> {
        FilterContext {
            current_target_id: self.local_target_id(),
            ..FilterContext::of(encounter, self.local_id)
        }
    }

    pub(in crate::effects) fn source_ok(&self, ctx: &FilterContext, def: &EffectDefinition, party: Party) -> bool {
        def.source_filter().matches(ctx, party)
            && self.matches_entity_disciplines(&def.source_disciplines, party.id, party.kind)
    }

    pub(in crate::effects) fn target_ok(&self, ctx: &FilterContext, def: &EffectDefinition, party: Party) -> bool {
        def.target_filter().matches(ctx, party)
            && self.matches_entity_disciplines(&def.target_disciplines, party.id, party.kind)
    }

    /// Whether this line starts it: `fires` is asked about each branch of its trigger
    pub(in crate::effects) fn is_started_by(
        &self,
        ctx: &FilterContext,
        def: &EffectDefinition,
        source: Party,
        target: Party,
        fires: impl Fn(&Trigger) -> bool,
    ) -> bool {
        let starts = |trigger: &Trigger| fires(trigger) && matches_source_target_filters(trigger, ctx, source, target);
        def.trigger.any_branch(&starts)
            && def.content.includes(self.is_pvp)
            && def.matches_discipline(self.local_discipline.as_ref())
            && self.local_build().meets_all(&def.conditions)
            && self.matches_entity_disciplines(&def.source_disciplines, source.id, source.kind)
            && self.matches_entity_disciplines(&def.target_disciplines, target.id, target.kind)
    }
}
