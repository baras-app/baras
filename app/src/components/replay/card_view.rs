#[derive(Clone, PartialEq)]
pub struct IconView {
    pub effect_id: i64,
    pub ability_id: i64,
    pub name: String,
    pub sources: Vec<String>,
    pub from_highlight: bool,
    /// Applied by the one highlighted in the right column, marked in its color
    pub from_right: bool,
    /// 1 when it does not stack
    pub stacks: u8,
}

#[derive(Clone, PartialEq)]
pub struct CastView {
    pub name: String,
    pub ability_id: i64,
    /// 0–100
    pub pct: u8,
    pub is_channel: bool,
    pub interrupted: bool,
}

#[derive(Clone, PartialEq, Default)]
pub struct CardView {
    pub hp: i32,
    pub max_hp: i32,
    pub dead: bool,
    pub died_at: Option<f32>,
    pub target: Option<usize>,
    /// Rounded to a tenth
    pub target_distance: Option<f32>,
    pub cast: Option<CastView>,
    /// (id, name, whole seconds since), shown while nothing is being cast
    pub last_ability: Option<(i64, String, u32)>,
    pub buffs: Vec<IconView>,
    pub debuffs: Vec<IconView>,
    pub more_buffs: usize,
    pub more_debuffs: usize,
    /// With maps: the entity is not on the one shown, so not on the canvas
    pub off_map: bool,
    /// First map entry covering the entity, to say where it is instead
    pub map: Option<usize>,
}
