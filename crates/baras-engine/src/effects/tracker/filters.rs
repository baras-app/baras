use super::*;

impl EffectTracker {
    /// Beneficial effects only land on teammates, so a cast from the local player (or in PvP a classified
    /// friendly) proves the target. In PvP an unknown pair must not register: an enemy healer's Kolto Shell
    /// would pull enemies onto the raid frames.
    pub(super) fn can_register_target(
        local_player_id: Option<i64>,
        source_id: i64,
        target_id: i64,
        encounter: &CombatEncounter,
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
    pub(super) fn matches_entity_disciplines(
        &self,
        filters: &[DisciplineFilter],
        entity_id: i64,
        entity_type: EntityType,
    ) -> bool {
        if filters.is_empty() {
            return true;
        }
        entity_type == EntityType::Player
            && self
                .player_disciplines
                .get(&entity_id)
                .is_some_and(|d| filters.iter().any(|f| f.matches(*d)))
    }

    pub(super) fn local_target_id(&self) -> Option<i64> {
        self.local_player_id
            .and_then(|id| self.current_targets.get(&id).map(|(tid, _, _)| *tid))
    }

    pub(super) fn filter_ctx<'a>(&self, encounter: &'a CombatEncounter) -> FilterCtx<'a> {
        FilterCtx::new(encounter, self.local_player_id, self.local_target_id())
    }

    pub(super) fn source_ok(&self, ctx: &FilterCtx, def: &EffectDefinition, e: EntityInfo) -> bool {
        ctx.matches(def.source_filter(), e)
            && self.matches_entity_disciplines(&def.source_disciplines, e.id, e.entity_type)
    }

    pub(super) fn target_ok(&self, ctx: &FilterCtx, def: &EffectDefinition, e: EntityInfo) -> bool {
        ctx.matches(def.target_filter(), e)
            && self.matches_entity_disciplines(&def.target_disciplines, e.id, e.entity_type)
    }

    pub(super) fn matches_filters(
        &self,
        ctx: &FilterCtx,
        def: &EffectDefinition,
        source: EntityInfo,
        target: EntityInfo,
    ) -> bool {
        def.matches_discipline(self.local_player_discipline.as_ref())
            && self.source_ok(ctx, def, source)
            && self.target_ok(ctx, def, target)
            && ctx.in_position(&def.trigger, source.id, target.id)
    }

    // ═══════════════════════════════════════════════════════════════════════════
    // Modifier Evaluation
    // ═══════════════════════════════════════════════════════════════════════════
}
