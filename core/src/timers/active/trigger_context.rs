use crate::context::IStr;

/// Context from the triggering event, used for `{source}` / `{target}` / `{n}` template substitution.
#[derive(Debug, Clone, Copy)]
pub struct TriggerContext {
    pub source_name: IStr,
    pub target_name: IStr,
    /// Set for `per_source` timers
    pub caster_number: Option<usize>,
}

impl TriggerContext {
    pub fn format(&self, text: &str) -> String {
        let n = self.caster_number.map(|n| n.to_string());
        crate::dsl::Placeholders {
            source: Some(crate::context::resolve(self.source_name)),
            target: Some(crate::context::resolve(self.target_name)),
            n: Some(n.as_deref().unwrap_or("")),
            ..Default::default()
        }
        .format(text)
    }
}
