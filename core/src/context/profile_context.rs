//! The player's context for profile auto-switching, built from signals

use super::profile_resolve::instance_context;
use baras_types::{InstanceKind, ProfileContext, Role};

/// Collects character, role and area as their signals arrive. Hands out a context only once
/// character, role and area are known, and only when it differs from the last one handed out, so a
/// zone-in (AreaEntered → PlayerInitialized → DisciplineChanged) asks for at most one switch, and
/// the discipline batch the game writes on every EnterCombat repeats the context instead of switching.
#[derive(Debug, Default)]
pub struct ProfileContextTracker {
    character: Option<String>,
    role: Option<Role>,
    /// Instance kind and group size, once an AreaEntered (or a restore) told us
    area: Option<(InstanceKind, Option<u8>)>,
    last: Option<ProfileContext>,
}

impl ProfileContextTracker {
    /// Only records the name: PlayerInitialized is always followed by the local DisciplineChanged
    pub fn set_character(&mut self, name: &str) {
        if self.character.as_deref() != Some(name) {
            self.character = Some(name.to_string());
        }
    }

    /// The context, when it differs from the last one handed out
    pub fn set_role(&mut self, role: Role) -> Option<ProfileContext> {
        self.role = Some(role);
        self.changed()
    }

    /// Only records the area: the log follows every AreaEntered with the local player's
    /// discipline (and, on another character, its name), and `set_role` sends the context then.
    pub fn set_area(&mut self, area_id: i64, difficulty_id: i64) {
        self.area = Some(instance_context(area_id, difficulty_id));
    }

    /// Kind of the area last entered (or restored)
    pub fn instance(&self) -> Option<InstanceKind> {
        self.area.map(|(kind, _)| kind)
    }

    /// Start from a context restored from the parse worker, which already asked for its switch
    pub fn seed(&mut self, ctx: ProfileContext) {
        self.character = Some(ctx.character.clone());
        self.role = Some(ctx.role);
        self.area = Some((ctx.instance, ctx.group_size));
        self.last = Some(ctx);
    }

    /// The last context never reached the service: send the next one even if it is the same
    pub fn forget_sent(&mut self) {
        self.last = None;
    }

    fn changed(&mut self) -> Option<ProfileContext> {
        let (instance, group_size) = self.area?;
        let ctx = ProfileContext {
            character: self.character.clone()?,
            instance,
            group_size,
            role: self.role?,
        };
        if self.last.as_ref() == Some(&ctx) {
            return None;
        }
        self.last = Some(ctx.clone());
        Some(ctx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game_data::{difficulty_id, pvp_area_ids};

    #[test]
    fn nothing_until_character_and_role() {
        let mut t = ProfileContextTracker::default();
        t.set_area(1, difficulty_id::VETERAN_8);
        t.set_character("Kira");
        let ctx = t.set_role(Role::Healer).unwrap();
        assert_eq!(ctx.character, "Kira");
        assert_eq!(ctx.instance, InstanceKind::Operation);
        assert_eq!(ctx.group_size, Some(8));
    }

    /// The log writes AreaEntered, then the local DisciplineChanged (PlayerInitialized first) at
    /// the same timestamp: one context per zone-in, sent from the discipline.
    #[test]
    fn login_burst_yields_one_context() {
        let mut t = ProfileContextTracker::default();
        t.set_area(1, 0);
        t.set_character("Kira");
        assert!(t.set_role(Role::Dps).is_some());
        assert_eq!(t.set_role(Role::Dps), None);

        let warzone = pvp_area_ids().next().unwrap();
        t.set_area(warzone, 0);
        t.set_character("Kira");
        assert_eq!(t.set_role(Role::Dps).unwrap().instance, InstanceKind::Pvp);
    }

    #[test]
    fn same_area_again_is_none() {
        let mut t = ProfileContextTracker::default();
        t.set_character("Kira");
        t.set_area(1, difficulty_id::MASTER_4);
        assert!(t.set_role(Role::Tank).is_some());
        t.set_area(2, difficulty_id::MASTER_4);
        assert_eq!(t.set_role(Role::Tank), None);
    }

    /// Zoning in on another character: the area arrives before the new name, and must not
    /// switch to the old character's profile for it
    #[test]
    fn character_switch_switches_once() {
        let mut t = ProfileContextTracker::default();
        t.set_character("Kira");
        t.set_area(1, 0);
        assert!(t.set_role(Role::Tank).is_some());
        t.set_area(1, difficulty_id::VETERAN_16);
        t.set_character("Other");
        let ctx = t.set_role(Role::Healer).unwrap();
        assert_eq!((ctx.character.as_str(), ctx.group_size), ("Other", Some(16)));
    }

    /// A log that starts without AreaEntered (disconnect, app attached late) writes the local
    /// discipline on EnterCombat: guessing open world there switches mid-pull
    #[test]
    fn nothing_until_area_known() {
        let mut t = ProfileContextTracker::default();
        t.set_character("Kira");
        assert_eq!(t.set_role(Role::Healer), None);
        t.set_area(1, difficulty_id::VETERAN_8);
        assert_eq!(t.set_role(Role::Healer).unwrap().group_size, Some(8));
    }

    /// After a parse-worker restore the tracker starts from the restored context, so the next
    /// pull's discipline batch repeats it instead of switching
    #[test]
    fn seeded_context_is_not_sent_again() {
        let mut t = ProfileContextTracker::default();
        let ctx = ProfileContext {
            character: "Kira".into(),
            instance: InstanceKind::Operation,
            group_size: Some(8),
            role: Role::Healer,
        };
        t.seed(ctx);
        t.set_character("Kira");
        assert_eq!(t.set_role(Role::Healer), None);
        assert!(t.set_role(Role::Dps).is_some());
    }

    /// A context the service never received goes out again next time
    #[test]
    fn unsent_context_is_sent_again() {
        let mut t = ProfileContextTracker::default();
        t.set_character("Kira");
        t.set_area(1, 0);
        assert!(t.set_role(Role::Tank).is_some());
        t.forget_sent();
        assert!(t.set_role(Role::Tank).is_some());
    }
}
