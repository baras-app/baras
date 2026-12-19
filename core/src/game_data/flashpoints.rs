//! Flashpoint area ids (Orbs SWTOR Combat Parser data). Use `instance_context`, which reads the
//! logged difficulty, to tell a 4-player instance; this list only serves history lineage for now.

static FLASHPOINT_AREA_IDS: &[i64] = &[
    833571547775679, // The Black Talon
    833571547775678, // The Esseles
    833571547775680, // Boarding Party
    833571547775682, // Hammer Station
    833571547775683, // Athiss
    833571547775687, // Mandalorian Raiders
    833571547775684, // Cademimu
    833571547775686, // The Red Reaper
    833571547775681, // The Foundry
    833571547775677, // Taral V
    833571547775671, // Directive 7
    833571547775672, // The Battle of Ilum
    833571547775673, // The False Emperor
    833571547775674, // Kaon Under Siege
    833571547775675, // Lost Island
    137438993332,    // Czerka Corporate Labs
    137438993342,    // Czerka Core Meltdown
    833571547775709, // Assault on Tython
    833571547775710, // Korriban Incursion
    833571547775707, // Depths of Manaan
    137438993543,    // Legacy of the Rakata
    833571547775719, // Blood Hunt
    833571547775720, // Battle of Rishi
    833571547775775, // Crisis on Umbara
    833571547775777, // A Traitor Among The Chiss
    833571547775764, // The Nathema Conspiracy
    833571547775793, // Objective Meridian
    833571547775795, // Spirit of Vengeance
    833571547775786, // Secrets of the Enclave
    833571547775798, // Ruins of Nul
    833571547775676, // Maelstrom Prison
    137438987149,    // Shrine of Silence
];

/// Check if an area ID is a flashpoint
pub fn is_flashpoint(area_id: i64) -> bool {
    FLASHPOINT_AREA_IDS.contains(&area_id)
}
