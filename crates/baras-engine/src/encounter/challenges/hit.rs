use chrono::NaiveDateTime;

use crate::dsl::{ChallengeCondition, ChallengeDefinition, EntityDefinition, EntityFilter};
use crate::encounter::matching::{ChallengeContext, ChallengeDefinitionExt, EntityInfo};

/// Damage, a heal, a cast or an effect, as a challenge looks at it
#[derive(Clone, Copy)]
pub(crate) struct Hit<'a> {
    pub source: &'a EntityInfo,
    /// None for an interrupt: a challenge that asks for its target never counts it
    pub target: Option<&'a EntityInfo>,
    pub ability_id: Option<u64>,
    pub effect_id: Option<u64>,
    pub at: NaiveDateTime,
}

/// Who gets the credit
#[derive(Clone, Copy)]
pub(super) enum Side {
    Source,
    Target,
    /// The target if the challenge asks for a player as its target (received), else the source (used)
    AsAsked,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum StackChange {
    Applied(i32),
    Changed(i32),
    Removed,
}

impl Hit<'_> {
    pub(super) fn matches(
        &self,
        def: &ChallengeDefinition,
        ctx: &ChallengeContext,
        entities: &[EntityDefinition],
    ) -> bool {
        def.matches(
            ctx,
            entities,
            Some(self.source),
            self.target,
            self.ability_id,
            self.effect_id,
        )
    }

    /// None for a companion or NPC, which get no credit
    pub(super) fn player(&self, side: Side, def: &ChallengeDefinition) -> Option<i64> {
        let entity = match side {
            Side::Source => self.source,
            Side::Target => self.target?,
            Side::AsAsked => self
                .target
                .filter(|target| target.is_player && asks_for_player_target(def))
                .unwrap_or(self.source),
        };
        entity.is_player.then_some(entity.entity_id)
    }
}

fn asks_for_player_target(def: &ChallengeDefinition) -> bool {
    def.conditions.iter().any(|condition| {
        matches!(
            condition,
            ChallengeCondition::Target {
                matcher: EntityFilter::AnyPlayer
                    | EntityFilter::LocalPlayer
                    | EntityFilter::OtherPlayers
                    | EntityFilter::AnyPlayerOrCompanion
            }
        )
    })
}
