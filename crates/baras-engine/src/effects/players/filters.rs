use crate::effects::{EffectDefinition, EffectTracker};
use crate::fight::matching::trigger_eval::FilterContext;
use crate::fight::matching::{EntityFilterMatching, in_position};
use crate::fight::{Fight, PvpFaction};
use crate::game_data::DisciplineFilter;
use crate::log::EntityKind;
use crate::signal::Party;

impl EffectTracker {
    /// Beneficial effects only land on teammates, so a cast from the local player (or in PvP a classified
    /// friendly) proves the target. In PvP an unknown pair must not register: an enemy healer's Kolto Shell
    /// would pull enemies onto the raid frames.
    pub(in crate::effects) fn can_register_target(
        local_player_id: Option<i64>,
        source_id: i64,
        target_id: i64,
        encounter: &Fight,
    ) -> bool {
        if local_player_id == Some(source_id) {
            return true;
        }
        let enc = encounter;
        if !enc.is_pvp() {
            return true;
        }
        let local = local_player_id.unwrap_or(0);
        enc.pvp.factions.faction_of(source_id, local) == Some(PvpFaction::Friendly)
            || enc.pvp.factions.faction_of(target_id, local) == Some(PvpFaction::Friendly)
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
                .player_disciplines
                .get(&entity_id)
                .is_some_and(|d| filters.iter().any(|f| f.matches(*d)))
    }

    pub(in crate::effects) fn local_target_id(&self) -> Option<i64> {
        self.local_player_id
            .and_then(|id| self.current_targets.get(&id).map(|target| target.id))
    }

    pub(in crate::effects) fn filter_ctx<'a>(&self, encounter: &'a Fight) -> FilterContext<'a> {
        FilterContext {
            current_target_id: self.local_target_id(),
            ..FilterContext::of(encounter, self.local_player_id)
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

    pub(in crate::effects) fn matches_filters(
        &self,
        ctx: &FilterContext,
        def: &EffectDefinition,
        source: Party,
        target: Party,
    ) -> bool {
        def.matches_discipline(self.local_player_discipline.as_ref())
            && self.source_ok(ctx, def, source)
            && self.target_ok(ctx, def, target)
            && in_position(&def.trigger, ctx, source.id, target.id)
    }
}
