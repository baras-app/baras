use std::path::Path;
use std::sync::Arc;

use hashbrown::HashMap;
use serde::Deserialize;

use crate::game_data::Difficulty;
use crate::shown;
use crate::timers::TimerError;

pub(crate) type AreaModels = HashMap<i64, Arc<NpcData>>;

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub(crate) struct NpcData {
    pub abilities: Vec<AbilityData>,
    pub rules: Vec<Rule>,
    pub tag_effects: Vec<TagEffect>,
    /// Play the turns forward in priority order where that order is certain
    pub forward: ForwardPlay,
    /// Equal-priority abilities ready together are a random pick (XR-53): forward play goes through
    /// the tie as if the predicted ability wins it, and reports how many rivals share the slot
    pub ties: bool,
    /// Seconds a turn starts late when the NPC was idle (swinging its filler) before it; measured
    pub idle_delay: f64,
    /// With `ties`: an equal-priority ability ready within this many seconds after a turn starts is
    /// in that turn's pick (the turn's time is known only to within the filler swing in progress)
    pub tie_window: f64,
    /// Forward play also covers an ability with a below-X% health test once it passes (Raptus' Nightmare
    /// Spin after the second challenge). Per NPC: Grob'thok's script-paced Lava loses its casts with it
    pub hp_forward: bool,
    /// Shown on the boss priority board (its AI's pick order); needs `forward`
    pub board: bool,
    /// NPC class ids whose deaths start this NPC's combat (a script sets it on them when they are all
    /// dead: Ruugar after the bridge crew); its opening delays run from the last of these deaths
    pub start_after: Vec<i64>,
}

/// `"forward"` in the model file: `true`, `false` or `"master"` (master mode only)
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(from = "ForwardSetting")]
pub(crate) enum ForwardPlay {
    #[default]
    Off,
    Always,
    MasterOnly,
}

impl ForwardPlay {
    pub(crate) fn applies(self, master: bool) -> bool {
        self == Self::Always || (self == Self::MasterOnly && master)
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum ForwardSetting {
    Flag(bool),
    Only(MasterWord),
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum MasterWord {
    Master,
}

impl From<ForwardSetting> for ForwardPlay {
    fn from(setting: ForwardSetting) -> Self {
        match setting {
            ForwardSetting::Flag(true) => Self::Always,
            ForwardSetting::Flag(false) => Self::Off,
            ForwardSetting::Only(MasterWord::Master) => Self::MasterOnly,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub(crate) struct AbilityData {
    pub id: i64,
    pub prio: Option<i32>,
    pub cd: f64,
    /// The ability's own GCD; 1.5 when the data has none (`gcd_missing`)
    pub lockout: f64,
    pub cast: f64,
    pub channel: f64,
    /// Attack waves the AI may use it in; empty = any
    pub stages: Vec<u8>,
    /// The cooldown timer it runs on (first of its timer specs); same timer = shared cooldown
    #[serde(deserialize_with = "first_timer")]
    pub shared: Option<String>,
    /// Cooldown group whose own cooldown (`group_cd`, from the end of a member's cast) spaces its members
    pub group: Option<String>,
    pub group_cd: f64,
    /// Usable only while the NPC's health passes this test
    pub hp: Option<HpTest>,
    pub chance: u8,
    pub master_only: bool,
    pub not_master: bool,
    pub passive: bool,
    pub hidden: bool,
    /// HP-triggered cast (`"hp"`): fired by a threshold, not picked by priority
    pub gate: Option<String>,
    /// Seconds from the cast line a GlobalCooldown action of its effects keeps the caster busy
    pub gcd_set: f64,
    pub gcd_missing: bool,
    /// No GCD field at all in the data: no GCD longer than the default holds it, only casts and channels
    pub off_gcd: bool,
    /// Busy this long after its channel effect is ended early
    pub end_gcd: f64,
    /// Logged effects whose removal on the caster also ends the channel early, when the channel's own
    /// effect is not removed in the log (Monolith's rift: Taunt Immunity is dispelled at the channel's
    /// end; Apex Vanguard's Voltinator barrier, one id per tier). One id or a list
    #[serde(deserialize_with = "one_or_many")]
    pub end_effect: Vec<i64>,
    /// A logged cast inside its channel means the channel failed: its cooldown never starts and it is
    /// ready again this many seconds after its start (Huntmaster's Powershot Volley: 6.5)
    pub retry: Option<f64>,
    /// Its cooldown is granted from an effect on its target: the target dying before the channel
    /// lands fails it like a logged failure (Huntmaster's Penetrating Shot). Needs `retry`
    pub fails_on_target_death: bool,
    pub min_range: f64,
    /// Aimed at an object or ally the script provides: predicted, never pushes
    pub needs_target: bool,
    pub requires: Option<Requires>,
    pub tags: Option<TagGates>,
    /// Cooldown on each difficulty where the boss's passive tunes it (Kell Dragon's Vomit Pool:
    /// 10 on master 8, 15 on master 16); `cd` holds on the rest
    pub cd_tiers: Option<CdTiers>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub(crate) struct CdTiers {
    pub story_8: Option<f64>,
    pub story_16: Option<f64>,
    pub veteran_8: Option<f64>,
    pub veteran_16: Option<f64>,
    pub master_8: Option<f64>,
    pub master_16: Option<f64>,
}

impl CdTiers {
    fn get(&self, difficulty: Difficulty) -> Option<f64> {
        match difficulty {
            Difficulty::Story8 => self.story_8,
            Difficulty::Story16 => self.story_16,
            Difficulty::Veteran8 => self.veteran_8,
            Difficulty::Veteran16 => self.veteran_16,
            Difficulty::Master8 => self.master_8,
            Difficulty::Master16 => self.master_16,
            Difficulty::Story4 | Difficulty::Veteran4 | Difficulty::Master4 => None,
        }
    }
}

impl NpcData {
    /// This model with its cooldowns for `difficulty`; the same model when none is tuned
    pub fn for_difficulty(self: &Arc<Self>, difficulty: Option<Difficulty>) -> Arc<Self> {
        let tuned = |a: &AbilityData| {
            a.cd_tiers
                .as_ref()
                .zip(difficulty)
                .and_then(|(t, d)| t.get(d))
                .filter(|&cd| cd != a.cd)
        };
        if !self.abilities.iter().any(|a| tuned(a).is_some()) {
            return Arc::clone(self);
        }
        let mut data = (**self).clone();
        for a in &mut data.abilities {
            if let Some(cd) = tuned(a) {
                a.cd = cd;
            }
        }
        Arc::new(data)
    }
}

impl Default for AbilityData {
    fn default() -> Self {
        Self {
            id: 0,
            prio: None,
            cd: 0.0,
            lockout: 1.5,
            cast: 0.0,
            channel: 0.0,
            stages: Vec::new(),
            shared: None,
            hp: None,
            group: None,
            group_cd: 0.0,
            chance: 100,
            master_only: false,
            not_master: false,
            passive: false,
            hidden: false,
            gate: None,
            gcd_set: 0.0,
            gcd_missing: false,
            off_gcd: false,
            end_gcd: 0.0,
            end_effect: Vec::new(),
            retry: None,
            fails_on_target_death: false,
            min_range: 0.0,
            needs_target: false,
            requires: None,
            tags: None,
            cd_tiers: None,
        }
    }
}

/// Usable only while another ability's effect is up
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct Requires {
    pub ability: i64,
    pub window: f64,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub(crate) struct TagGates {
    pub requires: Vec<TagGate>,
    pub blocked: Vec<TagGate>,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct TagGate {
    pub tag: String,
    pub on: String,
    #[serde(default = "one")]
    pub count: u32,
}

fn one() -> u32 {
    1
}

fn one_or_many<'de, D: serde::Deserializer<'de>>(de: D) -> Result<Vec<i64>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Ids {
        One(i64),
        Many(Vec<i64>),
    }
    Ok(match Option::<Ids>::deserialize(de)? {
        Some(Ids::One(id)) => vec![id],
        Some(Ids::Many(ids)) => ids,
        None => Vec::new(),
    })
}

/// `shared` is null, one timer name, or the list of the ability's timer specs
fn first_timer<'de, D: serde::Deserializer<'de>>(de: D) -> Result<Option<String>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Timers {
        One(String),
        Many(Vec<String>),
    }
    Ok(match Option::<Timers>::deserialize(de)? {
        Some(Timers::One(timer)) => Some(timer),
        Some(Timers::Many(timers)) => timers.into_iter().next(),
        None => None,
    })
}

/// A tagged effect on the NPC (mode, delay). Started by its logged apply line, at combat start
/// (+ `offset`), by a logged cast (`cast` + `offset`) or by a logged effect ending (`after` + `offset`).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub(crate) struct TagEffect {
    pub effect: i64,
    pub tags: Vec<String>,
    pub duration: f64,
    pub at_start: bool,
    pub then: Option<i64>,
    /// Seconds the NPC is busy from the moment this effect expires into `then` (a mode switch)
    pub expire_gcd: f64,
    pub cast: Option<i64>,
    pub after: Option<i64>,
    pub offset: f64,
    /// While up, the next cast of `ability` runs its cooldown `secs` longer (negative: shorter); that
    /// cast ends the effect (Master's strafe cuts Blaster's next Probes cooldown by 10s)
    pub cd_mod: Option<CdMod>,
    /// A logged apply of this effect ends it, or cancels its pending start (Grob'thok drops the pipe
    /// when the Magnet lifts him). Open-ended and still up: what it blocks is unknown, not never
    pub ended_by: Option<i64>,
    /// That effect's logged end ends this one (Raptus' challenge spin removes itself once Phase 3 is gone)
    pub ended_after: Option<i64>,
    /// The NPC takes no turn while it is up, and a cast in progress is interrupted with its cooldown
    /// unused (the Magnet's Lifted: Stun + AbilityInterrupt)
    pub stuns: bool,
    /// Charges it can hold (0 = none): each start while up adds one, and a gate with `count` n reads
    /// the tag only at n charges or more (Raptus' health_50, one per challenge spin)
    pub stacks: u8,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct CdMod {
    pub ability: i64,
    pub secs: f64,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct Rule {
    pub on: RuleOn,
    #[serde(default)]
    pub steps: Vec<Step>,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct RuleOn {
    pub kind: RuleKind,
    #[serde(default)]
    pub ability: Option<i64>,
    /// `NpcDeath`: the adds whose death fires the rule
    #[serde(default)]
    pub npcs: Vec<i64>,
    #[serde(default)]
    pub delay: f64,
    #[serde(default)]
    pub hp: Option<HpTest>,
    /// `true`: master mode only; `false`: every mode but master (Huntmaster's Holdout exit values)
    #[serde(default)]
    pub master: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum RuleKind {
    Spawn,
    CombatStart,
    Cast,
    NpcDeath,
}

#[derive(Debug, Clone, Copy, Deserialize)]
pub(crate) struct HpTest {
    pub op: HpOp,
    pub value: f64,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum HpOp {
    Gt,
    Gte,
    Lt,
    Lte,
}

impl HpTest {
    pub(crate) fn passes(&self, hp: f64) -> bool {
        match self.op {
            HpOp::Gt => hp > self.value,
            HpOp::Gte => hp >= self.value,
            HpOp::Lt => hp < self.value,
            HpOp::Lte => hp <= self.value,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub(crate) enum Step {
    Wait {
        wait: f64,
    },
    Stage {
        stage: u8,
    },
    /// Cooldown actions: each ability (by id) is ready this many seconds from now, replacing any
    /// running cooldown; null = locked until a later step frees it
    Cooldowns {
        cooldowns: std::collections::HashMap<String, Option<f64>>,
    },
    /// Cooldown actions that only lengthen: each ability is ready no sooner than this many seconds
    /// from now, keeping a running cooldown that ends later (Huntmaster's Shot Roll and stage scripts)
    AtLeast {
        at_least: std::collections::HashMap<String, f64>,
    },
    /// One of these abilities, unknown which, is ready no sooner than this many seconds from now
    /// (Huntmaster's Shot Roll locks Volley or Scatterblast at random). A cast of one settles it on the
    /// others; the NPC passing over a ready one for a lower-priority pick settles it on that one.
    /// Live only: forward play keeps each at its own cooldown
    OneOf {
        one_of: std::collections::HashMap<String, f64>,
    },
    /// ModifyCooldown -100%: ready now
    Reset {
        reset: Vec<i64>,
    },
}

#[derive(Deserialize)]
struct ModelFile {
    npcs: std::collections::HashMap<String, NpcData>,
}

pub(crate) fn load_area_models(path: &Path) -> Result<AreaModels, TimerError> {
    let text = crate::dsl::read_definition(path).map_err(|source| TimerError::ReadModel {
        path: path.to_path_buf(),
        source,
    })?;
    let file: ModelFile = serde_json::from_str(&text).map_err(|source| TimerError::ParseModel {
        path: path.to_path_buf(),
        source,
    })?;
    let listed = file.npcs.len();
    let models: AreaModels = file
        .npcs
        .into_iter()
        .filter_map(|(id, npc)| Some((id.parse().ok()?, Arc::new(npc))))
        .collect();
    if models.len() < listed {
        let left_out = listed - models.len();
        tracing::warn!(path = %shown(path), left_out, "NPCs of the boss model left out: their id is not a number");
    }
    Ok(models)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsl::model_path_for;

    #[test]
    fn shipped_xrr3_model_loads() {
        let toml =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../definitions/encounters/operations/eternity_vault.toml");
        let models = load_area_models(&model_path_for(&toml)).unwrap();
        assert!(models.len() >= 4);
        let npc = &models[&2034573252755456];
        assert_eq!(npc.rules.len(), 9);
        let trigger = npc.abilities.iter().find(|a| a.id == 2138743389552640).unwrap();
        assert_eq!(trigger.gate.as_deref(), Some("hp"));
    }

    #[test]
    fn missing_model_file_is_an_error_not_a_panic() {
        let err = load_area_models(Path::new("/nonexistent/x.model.json")).unwrap_err();
        assert!(matches!(err, TimerError::ReadModel { .. }));
    }
}
