//! Pick the overlay profile for the player's current context

use crate::game_data::{Difficulty, difficulty_id, pvp_area_kind};
use baras_types::{InstanceKind, OverlayProfile, ProfileContext};
use std::cmp::Reverse;

/// The most specific matching profile; ties go to the lower `order`. No match → the default profile.
pub fn resolve_profile<'a>(profiles: &'a [OverlayProfile], ctx: &ProfileContext) -> Option<&'a str> {
    profiles
        .iter()
        .filter(|p| !p.match_rule.is_empty() && p.match_rule.matches(ctx))
        .max_by_key(|p| (p.match_rule.score(), Reverse(p.order)))
        .or_else(|| profiles.iter().find(|p| p.is_default))
        .map(|p| p.name.as_str())
}

/// Instance kind and group size from an `AreaEntered` area and difficulty id.
pub fn instance_context(area_id: i64, difficulty_id: i64) -> (InstanceKind, Option<u8>) {
    if pvp_area_kind(area_id).is_some() {
        return (InstanceKind::Pvp, None);
    }
    // Story flashpoints are missing from `Difficulty`; they are still flashpoints
    if difficulty_id == difficulty_id::STORY_4 {
        return (InstanceKind::Flashpoint, Some(4));
    }
    match Difficulty::from_difficulty_id(difficulty_id).map(|d| d.group_size()) {
        Some(4) => (InstanceKind::Flashpoint, Some(4)),
        Some(size) => (InstanceKind::Operation, Some(size)),
        None => (InstanceKind::OpenWorld, None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game_data::{Role, pvp_area_ids};
    use baras_types::{OverlaySettings, ProfileMatch};

    fn profile(name: &str, rule: ProfileMatch) -> OverlayProfile {
        let mut p = OverlayProfile::new(name.to_string(), OverlaySettings::default());
        p.match_rule = rule;
        p
    }

    fn ctx(group_size: Option<u8>, role: Role) -> ProfileContext {
        ProfileContext {
            character: "Kira".into(),
            instance: InstanceKind::Operation,
            group_size,
            role,
        }
    }

    #[test]
    fn character_beats_everything_else() {
        let profiles = [
            profile(
                "A",
                ProfileMatch {
                    characters: vec!["Kira".into()],
                    ..Default::default()
                },
            ),
            profile(
                "B",
                ProfileMatch {
                    instances: vec![InstanceKind::Operation],
                    group_sizes: vec![16],
                    roles: vec![Role::Healer],
                    ..Default::default()
                },
            ),
        ];
        assert_eq!(resolve_profile(&profiles, &ctx(Some(16), Role::Healer)), Some("A"));
    }

    #[test]
    fn size_beats_role() {
        let profiles = [
            profile(
                "B",
                ProfileMatch {
                    roles: vec![Role::Healer],
                    ..Default::default()
                },
            ),
            profile(
                "A",
                ProfileMatch {
                    group_sizes: vec![8],
                    ..Default::default()
                },
            ),
        ];
        assert_eq!(resolve_profile(&profiles, &ctx(Some(8), Role::Healer)), Some("A"));
    }

    #[test]
    fn empty_condition_means_any_and_unknown_size_fails() {
        let mut default = profile("D", ProfileMatch::default());
        default.is_default = true;
        let profiles = [
            profile(
                "A",
                ProfileMatch {
                    group_sizes: vec![8],
                    ..Default::default()
                },
            ),
            default,
        ];
        assert_eq!(resolve_profile(&profiles, &ctx(None, Role::Healer)), Some("D"));
    }

    #[test]
    fn no_match_returns_default() {
        let mut b = profile("B", ProfileMatch::default());
        b.is_default = true;
        let profiles = [
            profile(
                "A",
                ProfileMatch {
                    roles: vec![Role::Tank],
                    ..Default::default()
                },
            ),
            b,
        ];
        assert_eq!(resolve_profile(&profiles, &ctx(Some(8), Role::Healer)), Some("B"));
    }

    #[test]
    fn no_match_and_no_default_returns_none() {
        let profiles = [profile(
            "A",
            ProfileMatch {
                roles: vec![Role::Tank],
                ..Default::default()
            },
        )];
        assert_eq!(resolve_profile(&profiles, &ctx(Some(8), Role::Healer)), None);
    }

    #[test]
    fn tie_goes_to_lower_order() {
        let mut late = profile(
            "Late",
            ProfileMatch {
                roles: vec![Role::Healer],
                ..Default::default()
            },
        );
        late.order = 3;
        let mut early = profile(
            "Early",
            ProfileMatch {
                roles: vec![Role::Healer],
                ..Default::default()
            },
        );
        early.order = 1;
        let profiles = [late, early];
        assert_eq!(resolve_profile(&profiles, &ctx(Some(8), Role::Healer)), Some("Early"));
    }

    #[test]
    fn can_tie_needs_same_fields_and_overlap() {
        let healer = ProfileMatch {
            roles: vec![Role::Healer],
            ..Default::default()
        };
        let healer_tank = ProfileMatch {
            roles: vec![Role::Healer, Role::Tank],
            ..Default::default()
        };
        let tank = ProfileMatch {
            roles: vec![Role::Tank],
            ..Default::default()
        };
        let size = ProfileMatch {
            group_sizes: vec![8],
            ..Default::default()
        };
        assert!(healer.can_tie(&healer_tank));
        assert!(!healer.can_tie(&tank));
        assert!(!healer.can_tie(&size));
    }

    #[test]
    fn instance_context_classifies() {
        let warzone = pvp_area_ids().next().unwrap();
        assert_eq!(instance_context(warzone, 0), (InstanceKind::Pvp, None));
        assert_eq!(
            instance_context(1, difficulty_id::MASTER_4),
            (InstanceKind::Flashpoint, Some(4))
        );
        assert_eq!(
            instance_context(1, difficulty_id::VETERAN_16),
            (InstanceKind::Operation, Some(16))
        );
        assert_eq!(instance_context(1, 0), (InstanceKind::OpenWorld, None));
    }
}
