use baras_types::{Condition, Discipline};
use dioxus::prelude::*;

use super::discipline_selector::DisciplineSelector;
use super::effect_kit::KitBuild;
use crate::components::form_fields::{Field, PickField};

/// The talents, gear and disciplines an effect or a modifier depends on. Conditions built by hand from `any_of` and the
/// like are only mentioned, and stay as they are
#[component]
pub(super) fn NeedsFields(
    conditions: Vec<Condition>,
    kit: KitBuild,
    /// An effect has its own field for them
    #[props(default)]
    with_disciplines: bool,
    on_change: EventHandler<Vec<Condition>>,
) -> Element {
    let is_pick = |c: &Condition| matches!(c, Condition::Talent { .. } | Condition::Gear { .. });
    let (picks, others): (Vec<_>, Vec<_>) = conditions.iter().cloned().partition(is_pick);
    let (disciplines, complex): (Vec<_>, Vec<_>) =
        (others.iter().cloned()).partition(|c| with_disciplines && matches!(c, Condition::Discipline { .. }));

    let mut options = kit.pick_options();
    for pick in &picks {
        if !options.iter().any(|(option, _)| option == pick) {
            options.push((pick.clone(), pick.pick_ids().into_iter().map(name_from_id).collect()));
        }
    }
    let picked: Vec<String> = (options.iter())
        .filter(|(option, _)| picks.contains(option))
        .map(|(_, name)| name.clone())
        .collect();
    let mark = (!picks.is_empty() && kit.tree.is_some()).then(|| {
        if kit.meets(&picks) {
            rsx! { span { class: "tag tag-success", "Picked" } }
        } else {
            rsx! { span { class: "tag", "Not Picked" } }
        }
    });
    let names: Vec<String> = options.iter().map(|(_, name)| name.clone()).collect();
    let shown: Vec<String> = (disciplines.iter())
        .flat_map(|c| match c {
            Condition::Discipline { disciplines } => disciplines.as_slice(),
            _ => &[],
        })
        .map(|d| d.name().to_string())
        .collect();
    let picks_and_complex: Vec<Condition> = picks.iter().chain(&complex).cloned().collect();

    rsx! {
        if !names.is_empty() {
            PickField {
                label: "Needs",
                help: "Only works while these are picked in My Kit",
                none_label: "Any Build",
                noun: "picks",
                options: names,
                picked,
                mark,
                on_change: move |names: Vec<String>| {
                    let new = (options.iter()).filter(|(_, name)| names.contains(name)).map(|(option, _)| option.clone());
                    on_change.call(new.chain(others.iter().cloned()).collect());
                },
            }
        }
        if with_disciplines {
            Field { label: "Disciplines", help: "Only works for these disciplines. Empty = all.",
                DisciplineSelector {
                    selected: shown,
                    on_change: move |names: Vec<String>| {
                        let disciplines: Vec<Discipline> = names.iter().filter_map(|n| Discipline::from_name(n)).collect();
                        let mut new = picks_and_complex.clone();
                        if !disciplines.is_empty() {
                            new.push(Condition::Discipline { disciplines });
                        }
                        on_change.call(new);
                    },
                }
            }
        }
        if !complex.is_empty() {
            div { class: "text-muted text-sm", "Has more conditions, set in the definition file" }
        }
    }
}

/// Another discipline's pick: its tree is not loaded
fn name_from_id(id: &str) -> String {
    id.split('_')
        .map(|word| {
            let (first, rest) = word.split_at(word.chars().next().map_or(0, char::len_utf8));
            first.to_uppercase() + rest
        })
        .collect::<Vec<_>>()
        .join(" ")
}
