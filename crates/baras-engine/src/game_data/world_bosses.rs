//! Open-world bosses and the training dummy (Orbs SWTOR Combat Parser data): the only boss
//! data for content without encounter definitions

use super::bosses::{BossInfo, ContentType};

const fn boss(content_type: ContentType, boss: &'static str) -> BossInfo {
    BossInfo { content_type, boss }
}

pub static WORLD_BOSS_DATA: &[(i64, BossInfo)] = &[
    // Coruscant
    (1476433662705664, boss(ContentType::OpenWorld, "SD-0")),
    // Dromund Kaas
    (1467216662888448, boss(ContentType::OpenWorld, "The First")),
    // Taris
    (1514096230924288, boss(ContentType::OpenWorld, "Subject Alpha")),
    // Balmorra
    (1486561195589632, boss(ContentType::OpenWorld, "Grandfather")),
    // Nar Shaddaa
    (1512537157795840, boss(ContentType::OpenWorld, "R4-GL")),
    // Tatooine
    (1491212645171200, boss(ContentType::OpenWorld, "Trapjaw")),
    // Alderaan
    (1506708887175168, boss(ContentType::OpenWorld, "Siegebreaker")),
    // Taris
    (2455746335735808, boss(ContentType::OpenWorld, "Ancient One")),
    // Quesh
    (1781380635688960, boss(ContentType::OpenWorld, "Cartel Warbot")),
    // Hoth
    (1514109115826176, boss(ContentType::OpenWorld, "Gargath")),
    (1780723505692672, boss(ContentType::OpenWorld, "Snowblind")),
    // Belsavis
    (2276465810866176, boss(ContentType::OpenWorld, "Primal Destroyer")),
    // Corellia
    (3207528821293056, boss(ContentType::OpenWorld, "Lucky")),
    // Voss
    (2821282412363776, boss(ContentType::OpenWorld, "Nightmare Pilgrim")),
    // Section X
    (2963995585675264, boss(ContentType::OpenWorld, "Dreadtooth")),
    // Yavin 4
    (3427461211619328, boss(ContentType::OpenWorld, "Lance Command Unit")),
    (3511870203887616, boss(ContentType::OpenWorld, "Ancient Threat")),
    // Ossus
    (4208651338252288, boss(ContentType::OpenWorld, "Kil'Cik")),
    (4208664223154176, boss(ContentType::OpenWorld, "R8-X8")),
    // Mek-Sha
    (4351227072610304, boss(ContentType::OpenWorld, "Karvoy")),
    // Ruhnuk
    (4641141660057600, boss(ContentType::OpenWorld, "Kithrawl")),
    // Gree Event
    (3213232537862144, boss(ContentType::OpenWorld, "Surgok'k")),
    (3211450126434304, boss(ContentType::OpenWorld, "Gravak'k")),
    // Rakghoul Event
    (3339998497603584, boss(ContentType::OpenWorld, "Shellshock")),
    (3340011382505472, boss(ContentType::OpenWorld, "Toxxun")),
    (3339968432832512, boss(ContentType::OpenWorld, "Plaguehorn")),
    // Dark vs Light
    (4046713891323904, boss(ContentType::OpenWorld, "Night Stalker Raxine")),
    (4048023856349184, boss(ContentType::OpenWorld, "Keeper Anais")),
    (4048268669485056, boss(ContentType::OpenWorld, "Erdi the Relentless")),
    (
        4046718186291200,
        boss(ContentType::OpenWorld, "Gorso the Nightmare King"),
    ),
    (4048187065106432, boss(ContentType::OpenWorld, "Justice Orzmod")),
    (4048199950008320, boss(ContentType::OpenWorld, "Tulo the Fearless")),
    (4046344524136448, boss(ContentType::OpenWorld, "Cortella the Righteous")),
    (4038355884965888, boss(ContentType::OpenWorld, "Guardian Silaraz")),
    (4048251489615872, boss(ContentType::OpenWorld, "Preeda the Butcher")),
    (4046709596356608, boss(ContentType::OpenWorld, "Jaadel the Vindicator")),
    (4048212834910208, boss(ContentType::OpenWorld, "Thundering Bozwed")),
    (
        4037965042941952,
        boss(ContentType::OpenWorld, "Yezzil the Raging Storm"),
    ),
    (4048242899681280, boss(ContentType::OpenWorld, "Aloeek the Voracious")),
    (4048255784583168, boss(ContentType::OpenWorld, "Chanta the Unforgiving")),
    (4048247194648576, boss(ContentType::OpenWorld, "Overseer Qezzed")),
    (4048230014779392, boss(ContentType::OpenWorld, "Warden Nymessa")),
    (4038360179933184, boss(ContentType::OpenWorld, "Tormentor Urdig")),
    (
        4048221424844800,
        boss(ContentType::OpenWorld, "Malussa the Gleaming Star"),
    ),
    (4038020877516800, boss(ContentType::OpenWorld, "Defender Gilada")),
    // Parsing
    (2857785339412480, boss(ContentType::TrainingDummy, "Training Dummy")),
];
