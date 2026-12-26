use toml::Spanned;
use toml::de::{DeTable, DeValue};

use super::finding::Step;

/// A parsed file that still knows where everything is
pub(crate) struct Source<'a> {
    content: &'a str,
    root: Spanned<DeTable<'a>>,
}

impl<'a> Source<'a> {
    pub(crate) fn parse(content: &'a str) -> Result<Self, toml::de::Error> {
        let root = DeTable::parse(content)?;
        Ok(Self { content, root })
    }

    pub(crate) fn root(&self) -> &DeTable<'a> {
        self.root.get_ref()
    }

    pub(crate) fn line(&self, offset: usize) -> usize {
        line_of(self.content, offset)
    }

    /// Goes as far along `steps` as the file does
    pub(crate) fn find(&self, steps: &[Step]) -> Option<usize> {
        let mut offset = None;
        let mut value: Option<&DeValue> = None;
        for step in steps {
            let next = match step {
                Step::Key(name) => value
                    .map_or(Some(self.root()), |v| v.as_table())
                    .and_then(|table| entry(table, name)),
                Step::At(index) => value
                    .and_then(|v| v.as_array())
                    .and_then(|array| array.get(*index))
                    .map(|v| (v.span().start, v.get_ref())),
            };
            let Some((at, found)) = next else { break };
            offset = Some(at);
            value = Some(found);
        }
        offset
    }
}

pub(crate) fn line_of(content: &str, offset: usize) -> usize {
    let end = offset.min(content.len());
    content.as_bytes()[..end].iter().filter(|b| **b == b'\n').count() + 1
}

fn entry<'t, 'a>(table: &'t DeTable<'a>, name: &str) -> Option<(usize, &'t DeValue<'a>)> {
    [name, other_name(name)]
        .into_iter()
        .find_map(|n| table.get_key_value(n))
        .map(|(key, value)| (key.span().start, value.get_ref()))
}

/// The second name serde accepts for a field
pub(crate) fn other_name(name: &str) -> &str {
    match name {
        "entities" => "entity",
        "maps" => "map",
        "phases" => "phase",
        "counters" => "counter",
        "challenges" => "challenge",
        "start_trigger" => "trigger",
        "display_targets" => "display_target",
        "hold_combat_until_victory" => "has_victory_trigger",
        "ignore_effect_removed" => "fixed_duration",
        "default_stacks" => "default_charges",
        name => name,
    }
}
