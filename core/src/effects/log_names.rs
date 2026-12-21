use crate::context::{IStr, resolve};
use crate::dsl::Placeholders;

/// `{effect}` falls back to the ability's name when no effect was logged
#[derive(Debug, Clone, Copy)]
pub(super) struct LogNames {
    pub source: IStr,
    pub target: IStr,
    pub ability: IStr,
    pub effect: IStr,
}

impl LogNames {
    pub fn format(self, text: &str, stacks: u8) -> String {
        Placeholders {
            n: None,
            source: Some(resolve(self.source)),
            target: Some(resolve(self.target)),
            ability: Some(resolve(self.ability)),
            effect: Some(resolve(self.effect)),
            stacks: Some(stacks),
        }
        .format(text)
    }
}
