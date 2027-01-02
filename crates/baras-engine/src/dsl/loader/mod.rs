mod index;
mod load;
#[cfg(test)]
mod tests;

pub(crate) use index::{
    ANY_AREA_ID, add_to_index, definition_files, is_custom, is_retired_copy, read_area, toml_files,
};
pub use index::{AreaIndex, AreaIndexEntry, build_area_index};
pub use load::{FileError, FileProblem, load_area_config, load_bosses_from_file};
pub(super) use load::{bosses_in_area, definition_exists};
pub(crate) use load::{model_path_for, read_definition};
