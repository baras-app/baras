use crate::serde_defaults::is_false;
use serde::{Deserialize, Serialize};

// ─────────────────────────────────────────────────────────────────────────────
// Selectors (unified ID-or-Name matching)
// ─────────────────────────────────────────────────────────────────────────────

/// Untagged: numbers are IDs, strings names
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(untagged)]
pub enum EffectSelector {
    Id(u64),
    Name(String),
}

impl EffectSelector {
    pub fn from_input(input: &str) -> Self {
        match input.trim().parse::<u64>() {
            Ok(id) => Self::Id(id),
            Err(_) => Self::Name(input.trim().to_string()),
        }
    }

    pub fn display(&self) -> String {
        match self {
            Self::Id(id) => id.to_string(),
            Self::Name(name) => name.clone(),
        }
    }

    pub fn matches(&self, id: u64, name: Option<&str>) -> bool {
        match self {
            Self::Id(expected) => *expected == id,
            Self::Name(expected) => name.map(|n| n.eq_ignore_ascii_case(expected)).unwrap_or(false),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(untagged)]
pub enum AbilitySelector {
    Id(u64),
    Name(String),
}

impl AbilitySelector {
    pub fn from_input(input: &str) -> Self {
        match input.trim().parse::<u64>() {
            Ok(id) => Self::Id(id),
            Err(_) => Self::Name(input.trim().to_string()),
        }
    }

    pub fn display(&self) -> String {
        match self {
            Self::Id(id) => id.to_string(),
            Self::Name(name) => name.clone(),
        }
    }

    pub fn matches(&self, id: u64, name: Option<&str>) -> bool {
        match self {
            Self::Id(expected) => *expected == id,
            Self::Name(expected) => name.map(|n| n.eq_ignore_ascii_case(expected)).unwrap_or(false),
        }
    }
}

/// Warzones and arenas are PvP, everything else is PvE
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum EffectContent {
    #[default]
    All,
    Pve,
    Pvp,
}

impl EffectContent {
    pub const ALL: [Self; 3] = [Self::All, Self::Pve, Self::Pvp];

    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Pve => "PvE",
            Self::Pvp => "PvP",
        }
    }

    pub fn includes(self, is_pvp: bool) -> bool {
        match self {
            Self::All => true,
            Self::Pve => !is_pvp,
            Self::Pvp => is_pvp,
        }
    }

    pub fn is_all(&self) -> bool {
        *self == Self::All
    }
}

/// Which (source, target) axis identifies "the same effect instance" for refresh and `ignore_refreshes`
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum RefreshScope {
    #[default]
    Both,
    /// E.g. HealingTaken triggers landing on different raid members
    Source,
    /// For debuffs overwritten when any caster reapplies them
    Target,
}

impl RefreshScope {
    pub fn all() -> &'static [RefreshScope] {
        &[Self::Both, Self::Source, Self::Target]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum RefreshTrigger {
    #[default]
    Activation,
    /// For abilities with a cast time
    Heal,
    Damage,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(untagged)]
pub enum RefreshAbility {
    Simple(AbilitySelector),
    Conditional {
        ability: AbilitySelector,
        /// None = any stack count
        #[serde(default, skip_serializing_if = "Option::is_none")]
        min_stacks: Option<u8>,
        #[serde(default)]
        trigger: RefreshTrigger,
        /// `Damage` only: immune/resist hits don't refresh
        #[serde(default, skip_serializing_if = "is_false")]
        ignore_immune_resist: bool,
        /// `Activation` only: refresh on the first damage after the cast. `None` = per-effect default (DoT tracker
        /// defers, others refresh on cast)
        #[serde(default, skip_serializing_if = "Option::is_none")]
        on_first_damage: Option<bool>,
    },
}

impl RefreshAbility {
    pub fn ability(&self) -> &AbilitySelector {
        match self {
            Self::Simple(selector) => selector,
            Self::Conditional { ability, .. } => ability,
        }
    }

    pub fn min_stacks(&self) -> Option<u8> {
        match self {
            Self::Simple(_) => None,
            Self::Conditional { min_stacks, .. } => *min_stacks,
        }
    }

    pub fn trigger(&self) -> RefreshTrigger {
        match self {
            Self::Simple(_) => RefreshTrigger::Activation,
            Self::Conditional { trigger, .. } => *trigger,
        }
    }

    pub fn ignore_immune_resist(&self) -> bool {
        match self {
            Self::Simple(_) => false,
            Self::Conditional {
                ignore_immune_resist, ..
            } => *ignore_immune_resist,
        }
    }

    pub fn on_first_damage(&self) -> Option<bool> {
        match self {
            Self::Simple(_) => None,
            Self::Conditional { on_first_damage, .. } => *on_first_damage,
        }
    }

    pub fn refresh_on_first_damage(&self, is_dot_tracker: bool) -> bool {
        self.on_first_damage().unwrap_or(is_dot_tracker)
    }

    pub fn matches(&self, id: u64, name: Option<&str>) -> bool {
        self.ability().matches(id, name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_refresh_ability_simple_parsing() {
        let toml = r#"value = 814832605462528"#;

        #[derive(Deserialize, Debug)]
        struct Test {
            value: RefreshAbility,
        }

        let parsed: Test = toml::from_str(toml).unwrap();
        println!("Parsed simple: {:?}", parsed.value);

        assert!(matches!(
            parsed.value,
            RefreshAbility::Simple(AbilitySelector::Id(814832605462528))
        ));
        assert_eq!(parsed.value.min_stacks(), None);
        assert_eq!(parsed.value.trigger(), RefreshTrigger::Activation);
    }

    #[test]
    fn test_refresh_ability_conditional_parsing() {
        let toml = r#"
            [value]
            ability = 1014376786034688
            min_stacks = 2
            trigger = "heal"
        "#;

        #[derive(Deserialize, Debug)]
        struct Test {
            value: RefreshAbility,
        }

        let parsed: Test = toml::from_str(toml).unwrap();
        println!("Parsed conditional: {:?}", parsed.value);

        assert!(matches!(parsed.value, RefreshAbility::Conditional { .. }));
        assert_eq!(parsed.value.min_stacks(), Some(2));
        assert_eq!(parsed.value.trigger(), RefreshTrigger::Heal);
    }

    #[test]
    fn test_refresh_ability_array_parsing() {
        let toml = r#"
            refresh_abilities = [
                814832605462528,
                { ability = 1014376786034688, min_stacks = 2, trigger = "heal" },
                { ability = 815240627355648, min_stacks = 2, trigger = "heal" },
            ]
        "#;

        #[derive(Deserialize, Debug)]
        struct Test {
            refresh_abilities: Vec<RefreshAbility>,
        }

        let parsed: Test = toml::from_str(toml).unwrap();
        println!("Parsed array: {:?}", parsed.refresh_abilities);

        assert!(matches!(parsed.refresh_abilities[0], RefreshAbility::Simple(_)));
        assert_eq!(parsed.refresh_abilities[0].min_stacks(), None);
        assert_eq!(parsed.refresh_abilities[0].trigger(), RefreshTrigger::Activation);

        assert!(matches!(
            parsed.refresh_abilities[1],
            RefreshAbility::Conditional { .. }
        ));
        assert_eq!(parsed.refresh_abilities[1].min_stacks(), Some(2));
        assert_eq!(parsed.refresh_abilities[1].trigger(), RefreshTrigger::Heal);

        assert!(matches!(
            parsed.refresh_abilities[2],
            RefreshAbility::Conditional { .. }
        ));
        assert_eq!(parsed.refresh_abilities[2].min_stacks(), Some(2));
        assert_eq!(parsed.refresh_abilities[2].trigger(), RefreshTrigger::Heal);
    }

    #[test]
    fn test_refresh_on_first_damage_resolution() {
        let simple = RefreshAbility::Simple(AbilitySelector::from_input("123"));
        assert_eq!(simple.on_first_damage(), None);
        assert!(simple.refresh_on_first_damage(true));
        assert!(!simple.refresh_on_first_damage(false));

        let toml = r#"
            refresh_abilities = [
                { ability = 1, on_first_damage = true },
                { ability = 2, on_first_damage = false },
                { ability = 3 },
            ]
        "#;
        #[derive(Deserialize, Debug)]
        struct Test {
            refresh_abilities: Vec<RefreshAbility>,
        }
        let parsed: Test = toml::from_str(toml).unwrap();

        assert_eq!(parsed.refresh_abilities[0].on_first_damage(), Some(true));
        assert!(parsed.refresh_abilities[0].refresh_on_first_damage(false));

        assert_eq!(parsed.refresh_abilities[1].on_first_damage(), Some(false));
        assert!(!parsed.refresh_abilities[1].refresh_on_first_damage(true));

        assert_eq!(parsed.refresh_abilities[2].on_first_damage(), None);
        assert!(parsed.refresh_abilities[2].refresh_on_first_damage(true));
    }

    #[test]
    fn test_refresh_ability_round_trip_omits_default_first_damage() {
        // A conditional that only sets on_first_damage should serialize that field
        // and nothing else; an unset override must not appear (backward compat).
        let ability = RefreshAbility::Conditional {
            ability: AbilitySelector::from_input("123"),
            min_stacks: None,
            trigger: RefreshTrigger::Activation,
            ignore_immune_resist: false,
            on_first_damage: None,
        };
        let serialized = toml::to_string(&Wrap { value: ability }).unwrap();
        assert!(!serialized.contains("on_first_damage"));

        #[derive(Serialize, Deserialize)]
        struct Wrap {
            value: RefreshAbility,
        }
    }
}
