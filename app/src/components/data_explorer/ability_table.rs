use dioxus::prelude::*;

use super::ability_rows::table_body;
use super::ctx::{ExplorerCtx, repaint_with};
use super::grouping::AbilityGroups;
use crate::components::sort::{SortState, SortTh};
use crate::types::{DataTab, SortColumn};
use baras_types::formatting;

#[derive(Clone, Copy)]
pub(super) struct TableCols {
    pub show_breakdown_col: bool,
    pub show_ability_col: bool,
    /// Per-ability rows on an outgoing tab: incoming abilities are the enemy's presses
    pub show_activations: bool,
    pub breakdown_col_label: &'static str,
    pub rate_label: &'static str,
    pub is_damage_tab: bool,
    pub is_damage_taken: bool,
    pub is_healing_tab: bool,
    pub is_outgoing_tab: bool,
    pub rows_are_entities: bool,
    pub entities_are_players: bool,
}

impl TableCols {
    /// Fixed table layout: a cell spanning more than this adds columns and squeezes the real ones
    pub(super) fn count(&self) -> usize {
        let on = |b: bool| b as usize;
        8 + on(self.show_activations)
            + 4 * on(self.is_healing_tab)
            + 2 * on(self.is_damage_tab)
            + 4 * on(self.is_damage_taken)
            + on(!self.is_damage_taken)
            + on(self.is_outgoing_tab)
    }
}

pub(super) fn ability_table(ctx: ExplorerCtx, tab: DataTab, european: bool) -> Element {
    repaint_with(ctx.abilities);
    let mode = *ctx.breakdown_mode.read();
    let is_damage_tab = tab == DataTab::Damage || tab == DataTab::DamageTaken;
    let is_healing_tab = tab.is_healing();
    let cols = TableCols {
        show_breakdown_col: mode.by_target_type || mode.by_target_instance,
        show_ability_col: mode.by_ability || mode.by_entity,
        show_activations: mode.by_ability && tab.is_outgoing(),
        breakdown_col_label: if tab.is_outgoing() { "Target" } else { "Source" },
        rate_label: tab.rate_label(),
        is_damage_tab,
        is_damage_taken: tab == DataTab::DamageTaken,
        is_healing_tab,
        is_outgoing_tab: tab.is_outgoing(),
        rows_are_entities: mode.by_entity,
        entities_are_players: (ctx.show_players_only)(),
    };
    let table_class = if is_damage_tab {
        "ability-table damage-tab"
    } else if is_healing_tab {
        "ability-table healing-tab"
    } else {
        "ability-table"
    };

    rsx! {
        // Scrolls on its own under the fixed controls, header pinned, so a
        // longer or shorter list never moves anything above it
        // Keyed in a one-item list so another encounter or tab mounts a new
        // table, which fades in; sorting and filtering keep this one
        for nav in [format!("{:?}-{tab:?}", (ctx.shown_encounter)())] {
            div { key: "{nav}", class: "ability-table-scroll fade-in",
                table { class: table_class,
                    {table_head(ctx.sort, cols)}
                    {table_body(ctx.grouped_abilities, ctx.expanded_abilities, cols, european)}
                    {table_foot(ctx.grouped_abilities, cols, european)}
                }
            }
        }
    }
}

fn table_head(sort: SortState<SortColumn>, cols: TableCols) -> Element {
    let TableCols {
        show_breakdown_col,
        show_activations,
        rows_are_entities,
        entities_are_players,
        breakdown_col_label,
        rate_label,
        is_damage_tab,
        is_damage_taken,
        is_healing_tab,
        is_outgoing_tab,
        ..
    } = cols;
    let first_col = if show_breakdown_col {
        SortColumn::Target
    } else {
        SortColumn::Ability
    };

    rsx! {
        thead {
            tr {
                SortTh { sort, col: first_col, asc_first: true,
                    if show_breakdown_col {
                        "{breakdown_col_label} / Ability"
                    } else if rows_are_entities {
                        if entities_are_players { "Ability / Player" } else { "Ability / Enemy" }
                    } else {
                        "Ability"
                    }
                }
                if show_activations {
                    SortTh {
                        sort,
                        col: SortColumn::Activations,
                        class: "num col-wide",
                        title: "Times the ability was activated",
                        "Activations"
                    }
                }
                SortTh {
                    sort,
                    col: SortColumn::Hits,
                    class: "num",
                    title: "Hits and ticks landed",
                    "Hits"
                }
                SortTh {
                    sort,
                    col: SortColumn::Total,
                    class: "num col-val",
                    "Total"
                }
                SortTh {
                    sort,
                    col: SortColumn::Percent,
                    class: "num col-pct col-pct-bar",
                    title: "Share of the total",
                    "%"
                }
                if is_healing_tab {
                    SortTh {
                        sort,
                        col: SortColumn::Effective,
                        class: "num col-val col-eff col-wide",
                        title: "Healing that was not overheal",
                        "Effective"
                    }
                    SortTh {
                        sort,
                        col: SortColumn::EffectivePct,
                        class: "num col-pct col-eff",
                        title: "Share of the healing that was effective",
                        "Eff%"
                    }
                }
                SortTh {
                    sort,
                    col: SortColumn::Rate,
                    class: "num col-val",
                    "{rate_label}"
                }
                if is_healing_tab {
                    SortTh {
                        sort,
                        col: SortColumn::Effective,
                        class: "num col-val col-eff",
                        title: "Effective healing per second",
                        "EHPS"
                    }
                }
                if is_damage_tab {
                    SortTh {
                        sort,
                        col: SortColumn::MissPct,
                        class: "num col-pct",
                        title: if is_damage_taken { "Share of incoming attacks missed, dodged, parried, deflected or resisted" } else { "Share of attacks that did not land" },
                        if is_damage_taken { "Def%" } else { "Miss%" }
                    }
                }
                if is_damage_taken {
                    SortTh {
                        sort,
                        col: SortColumn::ShldPct,
                        class: "num col-pct",
                        title: "Share of hits that were shielded",
                        "Shld%"
                    }
                    SortTh {
                        sort,
                        col: SortColumn::Absorbed,
                        class: "num col-val",
                        title: "Damage absorbed",
                        "Abs"
                    }
                    SortTh {
                        sort,
                        col: SortColumn::AttackType,
                        class: "num col-dmg-type",
                        asc_first: true,
                        title: "Attack type",
                        "AT"
                    }
                    SortTh {
                        sort,
                        col: SortColumn::DamageType,
                        class: "num col-dmg-type",
                        asc_first: true,
                        title: "Damage type",
                        "DT"
                    }
                }
                if !is_damage_taken {
                    SortTh {
                        sort,
                        col: SortColumn::CritPct,
                        class: "num col-pct",
                        title: "Share of hits that were critical",
                        "Crit%"
                    }
                }
                SortTh {
                    sort,
                    col: SortColumn::Avg,
                    class: "num col-avg col-avg-first",
                    title: "Average per hit",
                    "Avg"
                }
                if is_damage_tab {
                    SortTh {
                        sort,
                        col: SortColumn::AvgHit,
                        class: "num col-avg",
                        title: "Average non-critical hit",
                        "Hit"
                    }
                }
                SortTh {
                    sort,
                    col: SortColumn::AvgCrit,
                    class: "num col-avg",
                    title: "Average critical hit",
                    "Crit"
                }
                SortTh {
                    sort,
                    col: SortColumn::MaxHit,
                    class: "num col-avg",
                    title: "Largest single hit",
                    "Max"
                }
                if is_outgoing_tab {
                    SortTh {
                        sort,
                        col: SortColumn::AvgPerActivation,
                        class: "num col-avg",
                        title: "Average total per activation",
                        "Avg/Act"
                    }
                }
                if is_healing_tab {
                    SortTh {
                        sort,
                        col: SortColumn::AvgPerActivationEff,
                        class: "num col-avg col-eff",
                        title: "Average effective healing per activation",
                        "Avg/Act (eff)"
                    }
                }
            }
        }
    }
}

fn table_foot(grouped_abilities: Memo<AbilityGroups>, cols: TableCols, eu: bool) -> Element {
    let TableCols {
        show_activations,
        is_damage_tab,
        is_damage_taken,
        is_healing_tab,
        is_outgoing_tab,
        ..
    } = cols;
    let format_number = |n: f64| formatting::format_compact_f64(n, eu);
    let format_pct = |n: f64| formatting::format_pct(n, eu);

    rsx! {
        tfoot {
            {
                let groups = grouped_abilities();
                let total_hits: i64 = groups.iter().flat_map(|(_, abilities)| abilities.iter().map(|a| a.hit_count)).sum();
                let total_activations: i64 = groups.iter().flat_map(|(_, abilities)| abilities.iter().map(|a| a.activation_count)).sum();
                let total_val: f64 = groups.iter().flat_map(|(_, abilities)| abilities.iter().map(|a| a.total_value)).sum();
                let total_rate: f64 = groups.iter().flat_map(|(_, abilities)| abilities.iter().map(|a| a.dps)).sum();
                let total_eff: f64 = groups.iter().flat_map(|(_, abilities)| abilities.iter().map(|a| a.effective_total)).sum();
                let total_miss: i64 = groups.iter().flat_map(|(_, abilities)| abilities.iter().map(|a| a.miss_count)).sum();
                let total_crits: i64 = groups.iter().flat_map(|(_, abilities)| abilities.iter().map(|a| a.crit_count)).sum();
                let total_shield_count: i64 = groups.iter().flat_map(|(_, abilities)| abilities.iter().map(|a| a.shield_count)).sum();
                let total_absorbed: f64 = groups.iter().flat_map(|(_, abilities)| abilities.iter().map(|a| a.absorbed_total)).sum();
                let total_max_hit: f64 = groups.iter().flat_map(|(_, abilities)| abilities.iter().map(|a| a.max_hit)).fold(0.0_f64, f64::max);
                let crit_pct = if total_hits > 0 { total_crits as f64 / total_hits as f64 * 100.0 } else { 0.0 };
                let avg = if is_damage_tab {
                    let attempts = total_hits + total_miss;
                    if attempts > 0 { total_val / attempts as f64 } else { 0.0 }
                } else if total_hits > 0 {
                    total_val / total_hits as f64
                } else {
                    0.0
                };
                let miss_pct = {
                    let attempts = total_hits + total_miss;
                    if attempts > 0 { total_miss as f64 / attempts as f64 * 100.0 } else { 0.0 }
                };
                let eff_pct = if total_val > 0.0 { total_eff / total_val * 100.0 } else { 0.0 };
                let ehps = if total_val > 0.0 { total_rate * total_eff / total_val } else { 0.0 };
                let shld_pct = if total_hits > 0 {
                    total_shield_count as f64 / total_hits as f64 * 100.0
                } else { 0.0 };

                rsx! {
                    tr { class: "totals-row",
                        td { "Total" }
                        if show_activations {
                            td { class: "num", "{total_activations}" }
                        }
                        td { class: "num", "{total_hits}" }
                        td { class: "num col-val", "{format_number(total_val)}" }
                        td { class: "num col-pct col-pct-bar" }
                        if is_healing_tab {
                            td { class: "num col-val col-eff", "{format_number(total_eff)}" }
                            td { class: "num col-pct col-eff", "{format_pct(eff_pct)}" }
                        }
                        td { class: "num col-val", "{format_number(total_rate)}" }
                        if is_healing_tab {
                            td { class: "num col-val col-eff", "{format_number(ehps)}" }
                        }
                        if is_damage_tab {
                            td { class: "num col-pct", "{format_pct(miss_pct)}" }
                        }
                        if is_damage_taken {
                            td { class: "num col-pct", "{format_pct(shld_pct)}" }
                            td { class: "num col-val",
                                if total_absorbed > 0.0 { "{format_number(total_absorbed)}" } else { "-" }
                            }
                            td { class: "num col-dmg-type" }
                            td { class: "num col-dmg-type" }
                        }
                        if !is_damage_taken {
                            td { class: "num col-pct", "{format_pct(crit_pct)}" }
                        }
                        td { class: "num col-avg col-avg-first", "{format_number(avg)}" }
                        if is_damage_tab {
                            td { class: "num col-avg" }
                        }
                        td { class: "num col-avg" }
                        td { class: "num col-avg",
                            if total_max_hit > 0.0 { "{format_number(total_max_hit)}" } else { "-" }
                        }
                        if is_outgoing_tab {
                            td { class: "num col-avg",
                                {
                                    if total_activations > 0 {
                                        format_number(total_val / total_activations as f64)
                                    } else {
                                        "-".to_string()
                                    }
                                }
                            }
                        }
                        if is_healing_tab {
                            td { class: "num col-avg col-eff",
                                {
                                    if total_activations > 0 {
                                        format_number(total_eff / total_activations as f64)
                                    } else {
                                        "-".to_string()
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
