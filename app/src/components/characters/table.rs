use dioxus::prelude::*;

use baras_types::ClassColorConfig;
use baras_types::characters::{CharacterRow, Faction, IconLabel};
use baras_types::history::iso_to_ms;

use crate::components::class_icons::{get_class_icon, get_crew_skill_icon, get_role_icon};
use crate::components::sort::{SortState, SortTh};

use super::lockouts::ago;

static ICON_EMPIRE: Asset = asset!("/assets/icons/faction/empire.png");
static ICON_REPUBLIC: Asset = asset!("/assets/icons/faction/republic.png");

#[component]
pub fn FactionIcon(faction: Faction) -> Element {
    match faction {
        Faction::Empire => rsx! {
            img { class: "char-faction empire", src: ICON_EMPIRE, alt: "Empire", title: "Empire" }
        },
        Faction::Republic => rsx! {
            img { class: "char-faction republic", src: ICON_REPUBLIC, alt: "Republic", title: "Republic" }
        },
        // Blank slot the icon's width, so names stay aligned
        Faction::Unknown => rsx! { span { class: "char-faction unknown", title: "Faction not set" } },
    }
}

/// An SVG filter, not a CSS mask: WebKit downsamples masks without smoothing, breaking thin glyphs at 24px
#[component]
fn ClassGlyph(name: String, icon: String) -> Element {
    let Some(src) = get_class_icon(&icon) else {
        return rsx! {};
    };
    let color = ClassColorConfig::default()
        .for_class_name(&name)
        .map(|[r, g, b, _]| format!("rgb({r}, {g}, {b})"))
        .unwrap_or_else(|| "currentColor".into());
    let id = format!("class-tint-{icon}");
    rsx! {
        svg { class: "char-class-glyph", view_box: "0 0 24 24",
            defs {
                filter { id: "{id}", color_interpolation_filters: "sRGB",
                    feFlood { flood_color: "{color}" }
                    feComposite { in2: "SourceAlpha", operator: "in" }
                }
            }
            image { href: "{src}", width: "24", height: "24", filter: "url(#{id})" }
        }
    }
}

fn gear_button(
    row: &CharacterRow,
    item: &IconLabel,
    icon: Option<&'static Asset>,
    on_toggle: EventHandler<(String, String)>,
) -> Element {
    let on = row.geared.contains(&item.name);
    let (key, name) = (row.key.clone(), item.name.clone());
    rsx! {
        button {
            class: if on { "char-gear active" } else { "char-gear" },
            title: "{item.name}",
            "aria-pressed": "{on}",
            onclick: move |_| on_toggle.call((key.clone(), name.clone())),
            if let Some(src) = icon { img { src: *src, alt: "{item.name}" } }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SortKey {
    Name,
    Server,
    LastSeen,
}

pub fn sort_rows(rows: &mut [CharacterRow], sort: SortState<SortKey>) {
    let key = sort.key();
    rows.sort_by(|a, b| {
        let ord = match key {
            SortKey::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
            SortKey::Server => a.server.cmp(&b.server).then_with(|| a.name.cmp(&b.name)),
            SortKey::LastSeen => iso_to_ms(&a.last_seen).cmp(&iso_to_ms(&b.last_seen)),
        };
        sort.apply(ord)
    });
}

#[component]
pub fn CharacterTable(
    rows: Vec<CharacterRow>,
    sort: SortState<SortKey>,
    on_edit: EventHandler<CharacterRow>,
    on_delete: EventHandler<CharacterRow>,
    on_restore: EventHandler<CharacterRow>,
    /// (character key, discipline name)
    on_toggle: EventHandler<(String, String)>,
    on_history: EventHandler<CharacterRow>,
) -> Element {
    rsx! {
        div { class: "pull-history-table-wrap characters-table-wrap",
            table { class: "pull-history-table characters-table",
                thead {
                    tr {
                        SortTh { sort, col: SortKey::Name, asc_first: true, "Character" }
                        SortTh { sort, col: SortKey::Server, asc_first: true, "Server" }
                        th { title: "Click the disciplines this character is geared for", "Classes & Disciplines" }
                        th { title: "From the highlighted disciplines", "Roles Geared" }
                        th { title: "Highest logged", "Item Rating" }
                        th { title: "Lowest level the highest logged item rating allows", "Level" }
                        th { "Guild" }
                        th { "Crew Skills" }
                        SortTh { sort, col: SortKey::LastSeen, "Last Seen" }
                        th { "Note" }
                        th { }
                    }
                }
                tbody {
                    if rows.is_empty() {
                        tr { td { colspan: "11", class: "library-empty", "No characters match. Characters appear here once a log names them, or add one by hand." } }
                    }
                    for row in rows.iter() {
                        {
                            let (r1, r2, r3, r4) = (row.clone(), row.clone(), row.clone(), row.clone());
                            rsx! {
                                tr { key: "{row.key}", class: if row.hidden { "hidden-row" } else { "" },
                                    td { class: "char-name",
                                        FactionIcon { faction: row.faction }
                                        span { "{row.name}" }
                                        if row.conquest_done { i { class: "fa-solid fa-flag-checkered char-conquest", title: "Conquest done this week" } }
                                        if !row.saved { i { class: "fa-regular fa-circle char-auto", title: "Found in your logs; not saved yet. Edit to add details." } }
                                    }
                                    td { if row.server.is_empty() { span { class: "text-muted", "Unknown" } } else { "{row.server}" } }
                                    td {
                                        div { class: "char-icons",
                                            for (c, disciplines) in row.classes.iter().zip(row.disciplines.iter()) {
                                                span { class: "char-class",
                                                    span {
                                                        class: "char-class-name",
                                                        title: if row.classes_auto { "{c.name} (from your logs)" } else { "{c.name}" },
                                                        ClassGlyph { name: c.name.clone(), icon: c.icon.clone() }
                                                    }
                                                    for d in disciplines.iter() {
                                                        {gear_button(row, d, get_class_icon(&d.icon), on_toggle)}
                                                    }
                                                }
                                            }
                                            if row.classes.is_empty() { span { class: "text-muted", "—" } }
                                        }
                                    }
                                    td {
                                        div { class: "char-icons",
                                            // One slot per role, empty when the classes can't fill it, so icons line up
                                            span { class: "char-gear-group",
                                                for name in ["Dps", "Tank", "Healer"] {
                                                    if let Some(r) = row.roles.iter().find(|r| r.name == name) {
                                                        span {
                                                            class: if row.geared_roles.contains(&r.name) { "char-gear active" } else { "char-gear" },
                                                            title: "{r.name}",
                                                            if let Some(icon) = get_role_icon(&r.icon) { img { src: *icon, alt: "{r.name}" } }
                                                        }
                                                    } else {
                                                        span { class: "char-gear" }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                    td {
                                        if let Some(r) = &row.item_rating {
                                            span { title: "{r.discipline} · {crate::display::date_short(&r.date)}", "{r.item_rating}" }
                                        } else {
                                            span { class: "text-muted", "—" }
                                        }
                                    }
                                    td {
                                        match row.min_level {
                                            Some(85) => rsx! { "85" },
                                            Some(l) => rsx! { "{l}+" },
                                            None => rsx! { span { class: "text-muted", "—" } },
                                        }
                                    }
                                    td { "{row.guild}" }
                                    td {
                                        div { class: "char-icons char-crew",
                                            for s in row.crew_skills.iter() {
                                                if let Some(icon) = get_crew_skill_icon(s) {
                                                    img { src: *icon, title: "{s}", alt: "{s}" }
                                                } else {
                                                    span { class: "run-tag small", "{s}" }
                                                }
                                            }
                                        }
                                    }
                                    td { title: "{row.last_seen}", {ago(&row.last_seen)} }
                                    td { class: "char-note", title: "{row.note}", "{row.note}" }
                                    td { class: "char-actions",
                                        button { class: "btn btn-sm btn-ghost", title: "Show in Boss Statistics", onclick: move |_| on_history.call(r4.clone()), i { class: "fa-solid fa-chart-column" } }
                                        button { class: "btn btn-sm btn-ghost", title: "Edit", onclick: move |_| on_edit.call(r1.clone()), i { class: "fa-solid fa-pen" } }
                                        if row.hidden {
                                            button { class: "btn btn-sm btn-ghost", title: "Show this character again", onclick: move |_| on_restore.call(r3.clone()), i { class: "fa-solid fa-rotate-left" } }
                                        } else {
                                            button { class: "btn btn-sm btn-ghost", title: "Remove (can be restored from hidden characters)", onclick: move |_| on_delete.call(r2.clone()), i { class: "fa-solid fa-trash" } }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
