use std::collections::HashSet;
use std::rc::Rc;

use baras_types::{Build, Condition, Discipline, Talent, TalentTree};
use dioxus::prelude::*;

use super::class_icons::get_class_icon;
use super::discipline_selector::ALL_DISCIPLINES;
use super::talent_picker::TalentIcon;
use crate::types::EffectListItem;

/// The discipline the lists are shown for, with its talents
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct KitBuild {
    pub discipline: Option<Discipline>,
    /// None also while it loads: no effect is locked then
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
    pub fn new(discipline: Option<Discipline>, talents: Option<&(Rc<TalentTree>, Vec<String>)>) -> Self {
        // The previous discipline's tree stays loaded until the new one arrives
        let talents = talents.filter(|(tree, _)| Some(tree.discipline) == discipline);
        Self {
            discipline,
            picked: talents.map(|(tree, picks)| tree.resolve(picks)).unwrap_or_default(),
            tree: talents.map(|(tree, _)| tree.clone()),
        }
    }

    fn build(&self) -> Build<'_> {
        Build {
            discipline: self.discipline,
            talents: self.tree.is_some().then_some(&self.picked),
        }
    }

    pub fn is_picked(&self, id: &str) -> bool {
        self.picked.contains(id)
    }

    pub fn is_meta(&self) -> bool {
        self.tree.as_ref().is_none_or(|t| t.resolve(&[]) == self.picked)
    }

    fn picked_talents(&self) -> impl Iterator<Item = &Talent> {
        (self.tree.iter().flat_map(|t| &t.talents)).filter(move |t| self.is_picked(&t.id))
    }

    /// The picks to save once `talent` replaces the one on its level. Empty when that is the meta build
    pub fn picks_with(&self, talent: &Talent) -> Vec<String> {
        let Some(tree) = &self.tree else { return Vec::new() };
        let picks: Vec<String> = (tree.talents.iter())
            .filter(|t| match t.level == talent.level {
                true => t.id == talent.id,
                false => self.is_picked(&t.id),
            })
            .map(|t| t.id.clone())
            .collect();
        if tree.resolve(&picks) == tree.resolve(&[]) {
            Vec::new()
        } else {
            picks
        }
    }

    pub fn has_effect(&self, effect: &EffectListItem) -> bool {
        let Some(discipline) = self.discipline else { return true };
        effect.disciplines.is_empty() || effect.disciplines.iter().any(|d| d == discipline.name())
    }

    /// Its talent is not picked
    pub fn is_locked(&self, effect: &EffectListItem) -> bool {
        self.tree.is_some() && !self.build().meets_all(&effect.conditions)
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
        (self.tree.iter().flat_map(|t| &t.talents))
            .filter(|t| ids.contains(&t.id.as_str()))
            .map(|t| t.name.as_str())
            .collect()
    }

    /// Text of the build column
    pub fn because(&self, effect: &EffectListItem) -> String {
        if self.is_locked(effect) {
            let ids = talent_ids(&effect.conditions);
            let missing: Vec<&str> = ids.iter().copied().filter(|id| !self.is_picked(id)).collect();
            return match self.names(&missing).as_slice() {
                [] => match self.names(&ids).as_slice() {
                    [] => "Not in your build".to_string(),
                    picked => format!("Not with {}", picked.join(", ")),
                },
                [name] if *name == effect.name || effect.display_text.as_deref() == Some(*name) => {
                    "Talent not picked".to_string()
                }
                names => format!("Needs {}", names.join(", ")),
            };
        }
        let build = self.build();
        let ids: Vec<&str> = (effect.modifiers.iter())
            .filter(|m| m.trigger.is_some() || !effect.is_duration_from_player)
            .filter(|m| build.meets_all(&m.conditions))
            .flat_map(|m| talent_ids(&m.conditions))
            .filter(|id| self.is_picked(id))
            .collect();
        self.names(&ids).join(", ")
    }

    /// Every length the modifiers without a trigger can give, disciplines with the same ones on one line
    pub fn lengths(&self, effect: &EffectListItem) -> Vec<KitLength> {
        let Some(base) = effect.duration_secs else {
            return Vec::new();
        };
        let flat: Vec<_> = effect.modifiers.iter().filter(|m| m.trigger.is_none()).collect();
        if flat.is_empty() {
            return Vec::new();
        }
        let mut ids: Vec<&str> = Vec::new();
        for id in flat.iter().flat_map(|m| talent_ids(&m.conditions)) {
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        // Without a talent, then with each one alone
        let picks: Vec<HashSet<String>> = std::iter::once(HashSet::new())
            .chain(ids.iter().map(|id| HashSet::from([id.to_string()])))
            .collect();
        let lengths_of = |discipline: Option<Discipline>| -> Vec<f32> {
            (picks.iter())
                .map(|talents| {
                    let talents = Some(talents);
                    Build { discipline, talents }.length_secs(base, &effect.modifiers)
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
        let mut groups: Vec<(Vec<Discipline>, Vec<f32>)> = Vec::new();
        for d in disciplines {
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
                let label = match (talent.map(|id| self.talent_name(id)), is_split) {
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

    /// Other disciplines' trees are not loaded: their talents are named after their id
    fn talent_name(&self, id: &str) -> String {
        if let [name] = self.names(&[id]).as_slice() {
            return name.to_string();
        }
        id.split('_')
            .map(|word| {
                let (first, rest) = word.split_at(word.chars().next().map_or(0, char::len_utf8));
                first.to_uppercase() + rest
            })
            .collect::<Vec<_>>()
            .join(" ")
    }
}

fn talent_ids(conditions: &[Condition]) -> Vec<&str> {
    conditions.iter().flat_map(|c| c.talent_ids()).collect()
}

/// The talent decides whether the effect is there, or what it does
pub(crate) fn is_changed_by(effect: &EffectListItem, talent_id: &str) -> bool {
    talent_ids(&effect.conditions).contains(&talent_id)
        || (effect.modifiers.iter()).any(|m| talent_ids(&m.conditions).contains(&talent_id))
}

#[component]
pub(crate) fn KitHeader(
    kit: KitBuild,
    on_discipline: EventHandler<Discipline>,
    on_change_talents: EventHandler<()>,
    on_use_meta: EventHandler<()>,
) -> Element {
    let name = kit.discipline.map_or("", |d| d.name());
    rsx! {
        div { class: "kit-build",
            if let Some(src) = kit.discipline.and_then(|d| get_class_icon(d.icon_name())) {
                img { class: "discipline-icon", src: *src, alt: "" }
            }
            select {
                title: "Discipline",
                onchange: move |e| if let Some(d) = Discipline::from_name(&e.value()) { on_discipline.call(d) },
                if kit.discipline.is_none() {
                    option { value: "", selected: true, "Select a Discipline" }
                }
                for (class, names) in ALL_DISCIPLINES {
                    optgroup { label: "{class}",
                        for n in names.iter() {
                            option { value: "{n}", selected: *n == name, "{n}" }
                        }
                    }
                }
            }
            if kit.tree.is_some() {
                div { class: "kit-picks",
                    for t in kit.picked_talents() {
                        span { key: "{t.id}", title: "{t.name}",
                            TalentIcon { icon: t.icon.clone(), size: 26 }
                        }
                    }
                }
                if kit.is_meta() {
                    span { class: "tag tag-success", "Meta Build" }
                } else {
                    span { class: "tag", "Your Build" }
                }
                button { class: "btn btn-sm", onclick: move |_| on_change_talents.call(()), "Change Talents" }
                if !kit.is_meta() {
                    button { class: "btn btn-sm", onclick: move |_| on_use_meta.call(()), "Use Meta Build" }
                }
            }
        }
    }
}
