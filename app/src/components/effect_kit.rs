use std::collections::HashSet;
use std::rc::Rc;

use baras_types::{Build, BuildPicks, Condition, Discipline, Gear, GearSlot, Talent, TalentTree};
use dioxus::prelude::*;

use super::ability_naming::{ICON_EMPIRE, ICON_REPUBLIC};
use super::class_icons::get_class_icon;
use super::discipline_selector::ALL_DISCIPLINES;
use super::talent_picker::TalentIcon;
use crate::types::EffectListItem;

/// The discipline the lists are shown for, with its talents and gear
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct KitBuild {
    pub discipline: Option<Discipline>,
    /// Which names and icons are shown
    pub is_republic: bool,
    /// None also until the first one is loaded: no effect is locked then
    pub tree: Option<Rc<TalentTree>>,
    picked: HashSet<String>,
}

/// One line of the length list in the editor
pub(crate) struct KitLength {
    pub label: String,
    pub secs: f32,
    pub is_current: bool,
}

pub(crate) fn secs_text(secs: f32) -> String {
    format!("{}s", (secs * 10.0).round() / 10.0)
}

impl KitBuild {
    pub fn new(discipline: Option<Discipline>, talents: Option<(&Rc<TalentTree>, &BuildPicks)>) -> Self {
        let talents = talents.filter(|(tree, _)| Some(tree.discipline) == discipline.map(Discipline::imperial));
        Self {
            discipline,
            is_republic: discipline.is_some_and(Discipline::is_republic),
            picked: talents.map(|(tree, picks)| tree.resolve(picks)).unwrap_or_default(),
            tree: talents.map(|(tree, _)| tree.clone()),
        }
    }

    /// For effects of others: their build is not known
    pub fn without_build(&self) -> Self {
        Self {
            is_republic: self.is_republic,
            ..Self::default()
        }
    }

    fn build(&self) -> Build<'_> {
        Build {
            discipline: self.discipline,
            picks: self.tree.is_some().then_some(&self.picked),
            running: None,
        }
    }

    pub fn is_picked(&self, id: &str) -> bool {
        self.picked.contains(id)
    }

    fn picked_talents(&self) -> impl Iterator<Item = &Talent> {
        (self.tree.iter().flat_map(|t| &t.talents)).filter(move |t| self.is_picked(&t.id))
    }

    /// Of the header
    pub fn icons(&self) -> Vec<String> {
        let talents = self.picked_talents().map(|t| t.face(self.is_republic).icon.clone());
        let tactical = self.worn(GearSlot::Tactical).into_iter().filter_map(|g| g.icon.clone());
        talents.chain(tactical).collect()
    }

    fn gear(&self, slot: GearSlot) -> impl Iterator<Item = &Gear> {
        (self.tree.iter().flat_map(|t| &t.gear)).filter(move |g| g.slot == slot)
    }

    fn worn(&self, slot: GearSlot) -> Vec<&Gear> {
        self.gear(slot).filter(|g| self.is_picked(&g.id)).collect()
    }

    /// The picks to save once `talent` replaces the one on its level
    pub fn picks_with(&self, talent: &Talent) -> BuildPicks {
        self.picks(
            |t| match t.level == talent.level {
                true => t.id == talent.id,
                false => self.is_picked(&t.id),
            },
            |g| self.is_picked(&g.id),
        )
    }

    /// The picks to save once `id` replaces `worn`. Empty = nothing worn there
    fn picks_with_gear(&self, worn: Option<&str>, id: &str) -> BuildPicks {
        self.picks(
            |t| self.is_picked(&t.id),
            |g| g.id == id || (self.is_picked(&g.id) && worn != Some(g.id.as_str())),
        )
    }

    /// Whatever equals the default build is left out, so a later default still reaches it
    fn picks(&self, has_talent: impl Fn(&Talent) -> bool, has_gear: impl Fn(&Gear) -> bool) -> BuildPicks {
        let Some(tree) = &self.tree else {
            return BuildPicks::default();
        };
        let is_default_build = tree.talents.iter().all(|t| has_talent(t) == t.is_default);
        let has_default_gear = tree.gear.iter().all(|g| has_gear(g) == g.is_default);
        let talents = tree.talents.iter().filter(|t| !is_default_build && has_talent(t));
        let gear = tree.gear.iter().filter(|g| has_gear(g));
        BuildPicks {
            talents: talents.map(|t| t.id.clone()).collect(),
            gear: (!has_default_gear).then(|| gear.map(|g| g.id.clone()).collect()),
        }
    }

    pub fn has_effect(&self, effect: &EffectListItem) -> bool {
        let Some(discipline) = self.discipline else { return true };
        effect.disciplines.is_empty() || effect.disciplines.iter().any(|d| d == discipline.name())
    }

    /// Its talent or gear is not picked. It still shows if the log has it, unless it is blocked
    pub fn is_locked(&self, effect: &EffectListItem) -> bool {
        self.is_blocked(effect) || !self.build().has_one_of(&effect.comes_from)
    }

    /// Cannot start with these picks
    pub fn is_blocked(&self, effect: &EffectListItem) -> bool {
        self.tree.is_some() && !self.build().may_meet_all(&effect.conditions)
    }

    pub fn length_secs(&self, effect: &EffectListItem) -> Option<f32> {
        let secs = effect.duration_secs?;
        Some(if effect.is_duration_from_player {
            secs
        } else {
            self.build().length_secs(secs, &effect.modifiers)
        })
    }

    /// Names of those of `ids` that are in the tree, in its order
    fn names(&self, ids: &[&str]) -> Vec<&str> {
        let talents = self
            .tree
            .iter()
            .flat_map(|t| &t.talents)
            .map(|t| (&t.id, &t.face(self.is_republic).name));
        let gear = self.tree.iter().flat_map(|t| &t.gear).map(|g| (&g.id, &g.name));
        (talents.chain(gear))
            .filter(|(id, _)| ids.contains(&id.as_str()))
            .map(|(_, name)| name.as_str())
            .collect()
    }

    /// Everything the discipline can pick, as a condition with its name
    pub fn pick_options(&self) -> Vec<(Condition, String)> {
        let Some(tree) = &self.tree else { return Vec::new() };
        let talents = (tree.talents.iter()).map(|t| {
            (
                Condition::Talent { id: t.id.clone() },
                t.face(self.is_republic).name.clone(),
            )
        });
        let gear = (tree.gear.iter()).map(|g| (Condition::Gear { id: g.id.clone() }, g.name.clone()));
        gear.chain(talents).collect()
    }

    pub fn meets(&self, conditions: &[Condition]) -> bool {
        self.build().meets_all(conditions)
    }

    /// Text of the build column
    pub fn because(&self, effect: &EffectListItem) -> String {
        if self.is_locked(effect) {
            let ids = start_picks(effect);
            let missing: Vec<&str> = ids.iter().copied().filter(|id| !self.is_picked(id)).collect();
            return match self.names(&missing).as_slice() {
                [] => match self.names(&ids).as_slice() {
                    [] => "Not in your build".to_string(),
                    picked => format!("Not with {}", picked.join(", ")),
                },
                [name] if effect.name_for(self.is_republic).starts_with(name) => "Not picked".to_string(),
                names => format!("Needs {}", names.join(", ")),
            };
        }
        let build = self.build();
        let ids: Vec<&str> = (effect.modifiers.iter())
            .filter(|m| m.trigger.is_some() || !effect.is_duration_from_player)
            .filter(|m| build.may_meet_all(&m.conditions))
            .flat_map(|m| pick_ids(&m.conditions))
            .filter(|id| self.is_picked(id))
            .collect();
        self.names(&ids).join(", ")
    }

    /// Every length the modifiers without a trigger can give, disciplines with the same ones on one line
    pub fn lengths(&self, effect: &EffectListItem) -> Vec<KitLength> {
        let Some(base) = effect.duration_secs else {
            return Vec::new();
        };
        let flat: Vec<_> = (effect.modifiers.iter())
            .filter(|m| m.trigger.is_none() && m.adjust_duration_secs != 0.0 && !m.reads_effects())
            .collect();
        if flat.is_empty() {
            return Vec::new();
        }
        let mut ids: Vec<&str> = Vec::new();
        for id in flat.iter().flat_map(|m| pick_ids(&m.conditions)) {
            // Only what the shown discipline can pick has a name here
            if !ids.contains(&id) && !self.names(&[id]).is_empty() {
                ids.push(id);
            }
        }
        // Without a pick, then with each one alone
        let picks: Vec<HashSet<String>> = std::iter::once(HashSet::new())
            .chain(ids.iter().map(|id| HashSet::from([id.to_string()])))
            .collect();
        let lengths_of = |discipline: Option<Discipline>| -> Vec<f32> {
            (picks.iter())
                .map(|picks| {
                    let build = Build {
                        discipline,
                        picks: Some(picks),
                        running: None,
                    };
                    build.length_secs(base, &effect.modifiers)
                })
                .collect()
        };

        let disciplines: Vec<Discipline> = if effect.disciplines.is_empty() {
            Discipline::all().to_vec()
        } else {
            effect
                .disciplines
                .iter()
                .filter_map(|d| Discipline::from_name(d))
                .collect()
        };
        // Mirrors have the same lengths: one side is enough where the effect has the shown one
        let has_side = disciplines.iter().any(|d| d.is_republic() == self.is_republic);
        let mut groups: Vec<(Vec<Discipline>, Vec<f32>)> = Vec::new();
        for d in (disciplines.into_iter()).filter(|d| !has_side || d.is_republic() == self.is_republic) {
            let lengths = lengths_of(Some(d));
            match groups.iter_mut().find(|(_, l)| *l == lengths) {
                Some((group, _)) => group.push(d),
                None => groups.push((vec![d], lengths)),
            }
        }

        let is_split = groups.len() > 1;
        let unnamed = effect.disciplines.is_empty().then(|| lengths_of(None));
        let current: Vec<&str> = ids.iter().copied().filter(|id| self.is_picked(id)).collect();
        let mut lines = Vec::new();
        for (group, lengths) in groups {
            let is_shown = self.discipline.is_some_and(|d| group.contains(&d));
            let who = if unnamed.as_ref() == Some(&lengths) {
                "Other Disciplines".to_string()
            } else {
                group.iter().map(|d| d.name()).collect::<Vec<_>>().join(", ")
            };
            for (i, secs) in lengths.iter().copied().enumerate() {
                let talent = i.checked_sub(1).map(|i| ids[i]);
                if talent.is_some() && secs == lengths[0] {
                    continue;
                }
                let label = match (talent.map(|id| self.names(&[id]).concat()), is_split) {
                    (None, true) => who.clone(),
                    (None, false) => "Base".to_string(),
                    (Some(name), true) => format!("{who} with {name}"),
                    (Some(name), false) => format!("With {name}"),
                };
                lines.push(KitLength {
                    label,
                    secs,
                    is_current: is_shown && current == talent.as_slice(),
                });
            }
        }
        lines
    }
}

fn pick_ids(conditions: &[Condition]) -> Vec<&str> {
    conditions.iter().flat_map(|c| c.pick_ids()).collect()
}

/// What it comes from and what its start asks for
fn start_picks(effect: &EffectListItem) -> Vec<&str> {
    let comes_from = effect.comes_from.iter().map(String::as_str);
    comes_from.chain(pick_ids(&effect.conditions)).collect()
}

/// The talent or gear decides whether the effect is there, or what it does
pub(crate) fn is_changed_by(effect: &EffectListItem, pick_id: &str) -> bool {
    start_picks(effect).contains(&pick_id)
        || (effect.modifiers.iter()).any(|m| pick_ids(&m.conditions).contains(&pick_id))
}

#[component]
pub(crate) fn KitField(label: &'static str, children: Element) -> Element {
    rsx! {
        div { class: "kit-field",
            span { class: "form-label", "{label}" }
            div { class: "kit-field-controls", {children} }
        }
    }
}

/// `effects` are the ones in the list: gear that changes none is dimmed
#[component]
pub(crate) fn KitHeader(
    kit: KitBuild,
    effects: Vec<EffectListItem>,
    on_discipline: EventHandler<Discipline>,
    on_change_talents: EventHandler<()>,
    on_pick: EventHandler<BuildPicks>,
    /// After the discipline
    children: Element,
) -> Element {
    let is_republic = kit.is_republic;
    let current = kit.discipline.map(Discipline::imperial);
    let on_side = move |d: Discipline| if is_republic { d.mirror() } else { d };
    let pairs = move |names: &[&str]| -> Vec<Discipline> {
        (names.iter().filter_map(|n| Discipline::from_name(n)))
            .filter(|d| !d.is_republic())
            .collect()
    };
    rsx! {
        div { class: "kit-build",
            div { class: "kit-top",
                div { class: "kit-field-controls",
                    if let Some(src) = kit.discipline.and_then(|d| get_class_icon(d.icon_name())) {
                        img { class: "discipline-icon", src: *src, alt: "" }
                    }
                    div { class: "kit-discipline",
                        select {
                            title: "Discipline",
                            onchange: move |e| if let Some(d) = Discipline::from_name(&e.value()) { on_discipline.call(on_side(d)) },
                            if current.is_none() {
                                option { value: "", selected: true, "Select a Discipline" }
                            }
                            for (class, names) in ALL_DISCIPLINES {
                                optgroup { label: "{class}",
                                    for d in pairs(names) {
                                        option { value: "{d.name()}", selected: current == Some(d),
                                            "{on_side(d).name()}"
                                        }
                                    }
                                }
                            }
                        }
                        // Hidden: keeps the box as wide as the longest name of either faction
                        select { class: "kit-discipline-sizer", disabled: true,
                            for d in Discipline::all() {
                                option { "{d.name()}" }
                            }
                        }
                    }
                    if let Some(d) = current {
                        div { class: "filter-pills",
                            for (side, emblem) in [(d.mirror(), &ICON_REPUBLIC), (d, &ICON_EMPIRE)] {
                                button {
                                    class: if side.is_republic() == is_republic { "seg active" } else { "seg" },
                                    title: "{side.name()}",
                                    onclick: move |_| on_discipline.call(side),
                                    img { class: "naming-emblem", src: *emblem, alt: "{side.name()}" }
                                }
                            }
                        }
                    }
                }
                {children}
            }
            if kit.tree.is_some() {
                div { class: "kit-contents",
                    KitField { label: "Talents",
                        div { class: "kit-picks",
                            for (id, face) in kit.picked_talents().map(|t| (&t.id, t.face(is_republic))) {
                                span { key: "{id}", title: "{face.name}",
                                    TalentIcon { icon: face.icon.clone(), size: 28 }
                                }
                            }
                        }
                        button { class: "btn btn-sm", onclick: move |_| on_change_talents.call(()), "Change" }
                    }
                    div { class: "kit-gear-slots",
                        for slot in GearSlot::ALL {
                            KitField { key: "{slot.label()}", label: slot.label(),
                                for i in 0..slot.limit() {
                                    {gear_select(&kit, &effects, slot, i, on_pick)}
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

fn gear_select(
    kit: &KitBuild,
    effects: &[EffectListItem],
    slot: GearSlot,
    index: usize,
    on_pick: EventHandler<BuildPicks>,
) -> Element {
    let worn = kit.worn(slot);
    let current = worn.get(index).map(|g| g.id.clone());
    let (tracked, others): (Vec<&Gear>, Vec<&Gear>) = (kit.gear(slot))
        .filter(|g| current.as_ref() == Some(&g.id) || !kit.is_picked(&g.id))
        .partition(|g| effects.iter().any(|e| is_changed_by(e, &g.id)));
    let option = |g: &Gear, class: &str| {
        rsx! {
            option { key: "{g.id}", class, value: "{g.id}", selected: current.as_ref() == Some(&g.id), "{g.name}" }
        }
    };
    let icon = worn.get(index).and_then(|g| g.icon.clone()).unwrap_or_default();
    let none = match slot {
        GearSlot::Tactical => "No Tactical",
        GearSlot::Implant => "No Implant",
    };
    let (label, kit, replaced) = (slot.label(), kit.clone(), current.clone());
    rsx! {
        div { key: "{label}-{index}", class: "kit-gear",
            if slot == GearSlot::Tactical {
                TalentIcon { icon, size: 28 }
            }
            select {
                title: label,
                onchange: move |e| on_pick.call(kit.picks_with_gear(replaced.as_deref(), &e.value())),
                option { value: "", selected: current.is_none(), {none} }
                {tracked.iter().map(|g| option(g, ""))}
                optgroup { label: "Nothing to Track",
                    {others.iter().map(|g| option(g, "text-muted"))}
                }
            }
        }
    }
}
