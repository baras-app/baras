use crate::name::Name;

#[derive(Debug, Clone, Copy)]
pub struct TriggerContext {
    pub source_name: Name,
    pub target_name: Name,
    pub caster_number: Option<usize>,
}

impl TriggerContext {
    pub fn format(&self, text: &str) -> String {
        let n = self.caster_number.map(|n| n.to_string());
        crate::dsl::Placeholders {
            source: Some(self.source_name.as_str()),
            target: Some(self.target_name.as_str()),
            n: Some(n.as_deref().unwrap_or("")),
            ..Default::default()
        }
        .format(text)
    }
}
