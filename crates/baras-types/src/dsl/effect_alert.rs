use serde::{Deserialize, Serialize};

use crate::Condition;

/// An `EffectAlert::sound` that reads the text out
pub const SPEAK_TEXT: &str = "speak";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum AlertMoment {
    /// The trigger fired. Also while it runs, unless the effect has an alert for `Refreshed`
    #[default]
    Start,
    /// For whatever reason
    End,
    /// The last `secs` seconds
    Countdown,
    /// Its time ran out, or a modifier reset it
    Ready,
    Refreshed,
    /// Consumed, cleansed or broken
    EndedEarly,
    StacksReach,
    StacksBelow,
}

impl AlertMoment {
    pub const ALL: [Self; 8] = [
        Self::Start,
        Self::End,
        Self::Countdown,
        Self::Ready,
        Self::Refreshed,
        Self::EndedEarly,
        Self::StacksReach,
        Self::StacksBelow,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Start => "Start",
            Self::End => "End",
            Self::Countdown => "Countdown",
            Self::Ready => "Ready",
            Self::Refreshed => "Refreshed",
            Self::EndedEarly => "Ended Early",
            Self::StacksReach => "Stacks Reached",
            Self::StacksBelow => "Stacks Below",
        }
    }

    pub fn is_end(self) -> bool {
        matches!(self, Self::End | Self::Ready | Self::EndedEarly)
    }

    pub fn counts_stacks(self) -> bool {
        matches!(self, Self::StacksReach | Self::StacksBelow)
    }
}

/// One thing an effect says, at one moment
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct EffectAlert {
    pub on: AlertMoment,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,

    /// For the two stack moments
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stacks: Option<u8>,

    /// For `Countdown`: how long before the end
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secs: Option<f32>,

    /// A file as in `AudioConfig`, or `SPEAK_TEXT`. With `Countdown` it plays once, `secs` before the end
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sound: Option<String>,

    /// For `Countdown`: the voice that says the seconds
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub countdown_voice: Option<String>,

    /// All must be true at that moment
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub conditions: Vec<Condition>,

    /// Seconds to stay quiet after it last fired, also on the next instance
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retrigger_lockout_secs: Option<f32>,
}

impl EffectAlert {
    pub fn new(on: AlertMoment) -> Self {
        Self { on, ..Self::default() }
    }

    pub fn is_audible(&self) -> bool {
        self.sound.is_some() || (self.on == AlertMoment::Countdown && self.countdown_voice.is_some())
    }

    /// One with nothing to show or play shows the effect's name
    pub fn shown_text<'a>(&'a self, name: &'a str) -> Option<&'a str> {
        self.text.as_deref().or((!self.is_audible()).then_some(name))
    }
}
