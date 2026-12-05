use crate::context::IStr;

/// Context from the triggering event, used for `{source}` / `{target}` template substitution.
#[derive(Debug, Clone, Copy)]
pub struct TriggerContext {
    pub source_name: IStr,
    pub target_name: IStr,
}

impl TriggerContext {
    pub fn format(&self, text: &str) -> String {
        crate::dsl::Placeholders {
            source: Some(crate::context::resolve(self.source_name)),
            target: Some(crate::context::resolve(self.target_name)),
            ..Default::default()
        }
        .format(text)
    }
}
