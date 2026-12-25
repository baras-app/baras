mod index;
mod load;
mod save;
#[cfg(test)]
mod tests;

#[cfg(feature = "bundled")]
pub(super) use index::index_file;
pub(super) use index::is_custom_file;
pub(crate) use index::{ANY_AREA_ID, toml_files};
pub use index::{AreaIndex, AreaIndexEntry, build_area_index, index_areas};
pub use load::{
    BossWithPath, find_custom_file, load_area_config, load_bosses_from_file, load_bosses_with_custom,
    load_bosses_with_paths, load_merged, merge_boss_definition,
};
pub(super) use load::{bosses_in_area, definition_exists, parse_bosses_file, refuse_dynamic_state};
pub(crate) use load::{load_area_bosses, model_path_for, read_boss_config, read_definition};
pub use save::{save_bosses_to_file, save_bosses_to_file_with_area};
