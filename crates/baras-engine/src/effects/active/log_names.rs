use crate::dsl::Placeholders;
use crate::name::Name;

/// `{effect}` falls back to the ability's name when no effect was logged
#[derive(Debug, Clone, Copy)]
pub(in crate::effects) struct LogNames {
    pub source: Name,
    pub target: Name,
    pub ability: Name,
    pub effect: Name,
}

impl LogNames {
    pub fn format(self, text: &str, stacks: u8) -> String {
        Placeholders {
            n: None,
            source: Some(self.source.as_str()),
            target: Some(self.target.as_str()),
            ability: Some(self.ability.as_str()),
            effect: Some(self.effect.as_str()),
            stacks: Some(stacks),
        }
        .format(text)
    }
}
