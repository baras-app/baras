use dioxus::prelude::*;

use super::ctx::ExplorerCtx;

pub(super) fn use_state_sync(ctx: ExplorerCtx) {
    let ExplorerCtx {
        mut state,
        selected_encounter,
        mut auto_live,
        mut auto_follow,
        view_mode,
        selected_source,
        selected_source_id,
        breakdown_mode,
        show_players_only,
        mut show_only_bosses,
        sort_column,
        sort_direction,
        collapsed_sections,
        selected_rotation_anchor,
        usage_sort_column,
        usage_sort_direction,
        enemy_views,
        mut combat_log_state,
        time_range,
        ..
    } = ctx;

    // show_only_bosses syncs in its onchange handler instead: syncing it here too loops
    use_effect(move || {
        let enc = *selected_encounter.read();
        let vm = *view_mode.read();
        let src = selected_source.read().clone();
        let src_id = *selected_source_id.read();
        let bm = *breakdown_mode.read();
        let players = *show_players_only.read();
        let col = *sort_column.read();
        let dir = *sort_direction.read();
        let sections = collapsed_sections.read().clone();
        let tr = *time_range.read();
        let anchor = *selected_rotation_anchor.read();
        let u_col = *usage_sort_column.read();
        let u_dir = *usage_sort_direction.read();
        let combat = combat_log_state.read().clone();
        let enemy = enemy_views.read().clone();

        if let Ok(mut state) = state.try_write() {
            state.data_explorer.selected_encounter = enc;
            state.data_explorer.view_mode = vm;
            state.data_explorer.selected_source = src;
            state.data_explorer.selected_source_id = src_id;
            state.data_explorer.breakdown_mode = bm;
            state.data_explorer.show_players_only = players;
            state.data_explorer.sort_column = col;
            state.data_explorer.sort_direction = dir;
            state.data_explorer.collapsed_sections = sections;
            state.data_explorer.time_range = tr;
            state.data_explorer.selected_rotation_anchor = anchor;
            state.data_explorer.usage_sort_column = u_col;
            state.data_explorer.usage_sort_direction = u_dir;
            state.data_explorer.enemy_views = enemy;
            state.combat_log = combat;
        }
    });

    // Parent→local only: config loads after mount; local→parent is the onchange handler (both ways made the toggle sticky)
    use_effect(move || {
        let parent_bosses = state.read().data_explorer.show_only_bosses;
        if *show_only_bosses.read() != parent_bosses {
            show_only_bosses.set(parent_bosses);
        }
    });

    // auto_follow follows auto_live as the config loads
    use_effect(move || {
        let parent_auto_live = state.read().data_explorer.auto_live;
        if *auto_live.read() != parent_auto_live {
            auto_live.set(parent_auto_live);
            if parent_auto_live && selected_encounter.read().is_none() {
                auto_follow.set(true);
            }
            if !parent_auto_live {
                auto_follow.set(false);
            }
        }
    });

    // No continuous parent→local selected_encounter sync: with the local→parent one it ignored sidebar clicks

    use_effect(move || {
        let parent_show_ids = state.read().combat_log.show_ids;
        if combat_log_state.read().show_ids != parent_show_ids {
            combat_log_state.write().show_ids = parent_show_ids;
        }
    });
}
