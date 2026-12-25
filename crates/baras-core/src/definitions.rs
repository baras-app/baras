//! The definitions of encounters, as the app and the parse worker read logs with them

use std::path::Path;

use baras_engine::Encounters;

use crate::paths;

/// The bundled ones with the player's own on top. A folder that cannot be read is left out
pub fn encounters(bundled: Option<&Path>) -> Encounters {
    let bundled = bundled.and_then(|dir| {
        Encounters::from_folder(dir)
            .inspect_err(|e| tracing::warn!(error = %e, "Failed to read the bundled encounter definitions"))
            .ok()
    });
    let encounters = bundled.unwrap_or_else(|| Encounters::from_loader(|_| None));
    let Some(own) = paths::user_encounters_dir().filter(|dir| dir.is_dir()) else {
        return encounters;
    };
    encounters.clone().and_folder(own).unwrap_or_else(|e| {
        tracing::warn!(error = %e, "Failed to read the player's encounter definitions");
        encounters
    })
}
