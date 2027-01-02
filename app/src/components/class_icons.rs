use dioxus::prelude::*;
use manganis::Asset;

static ICON_LIGHTNING: Asset = asset!("/assets/icons/discipline/lightning.png");
static ICON_MADNESS: Asset = asset!("/assets/icons/discipline/madness.png");
static ICON_CORRUPTION: Asset = asset!("/assets/icons/discipline/corruption.png");
static ICON_HATRED: Asset = asset!("/assets/icons/discipline/hatred.png");
static ICON_DARKNESS: Asset = asset!("/assets/icons/discipline/darkness.png");
static ICON_DECEPTION: Asset = asset!("/assets/icons/discipline/deception.png");
static ICON_VENGEANCE: Asset = asset!("/assets/icons/discipline/vengeance.png");
static ICON_IMMORTAL: Asset = asset!("/assets/icons/discipline/immortal.png");
static ICON_RAGE: Asset = asset!("/assets/icons/discipline/rage.png");
static ICON_ANNIHILATION: Asset = asset!("/assets/icons/discipline/annihilation.png");
static ICON_CARNAGE: Asset = asset!("/assets/icons/discipline/carnage.png");
static ICON_FURY: Asset = asset!("/assets/icons/discipline/fury.png");
static ICON_ARSENAL: Asset = asset!("/assets/icons/discipline/arsenal.png");
static ICON_INNOVATIVE_ORDNANCE: Asset = asset!("/assets/icons/discipline/innovative-ordnance.png");
static ICON_BODYGUARD: Asset = asset!("/assets/icons/discipline/bodyguard.png");
static ICON_SHIELD_TECH: Asset = asset!("/assets/icons/discipline/shield-tech.png");
static ICON_PYROTECH: Asset = asset!("/assets/icons/discipline/pyrotech.png");
static ICON_ADVANCED_PROTOTYPE: Asset = asset!("/assets/icons/discipline/advanced-prototype.png");
static ICON_CONCEALMENT: Asset = asset!("/assets/icons/discipline/concealment.png");
static ICON_LETHALITY: Asset = asset!("/assets/icons/discipline/lethality.png");
static ICON_MEDICINE: Asset = asset!("/assets/icons/discipline/medicine.png");
static ICON_MARKSMANSHIP: Asset = asset!("/assets/icons/discipline/marksmanship.png");
static ICON_ENGINEERING: Asset = asset!("/assets/icons/discipline/engineering.png");
static ICON_VIRULENCE: Asset = asset!("/assets/icons/discipline/virulence.png");
static ICON_TELEKINETICS: Asset = asset!("/assets/icons/discipline/telekinetics.png");
static ICON_SEER: Asset = asset!("/assets/icons/discipline/seer.png");
static ICON_BALANCE: Asset = asset!("/assets/icons/discipline/balance.png");
static ICON_INFILTRATION: Asset = asset!("/assets/icons/discipline/infiltration.png");
static ICON_KINETIC_COMBAT: Asset = asset!("/assets/icons/discipline/kinetic-combat.png");
static ICON_SERENITY: Asset = asset!("/assets/icons/discipline/serenity.png");
static ICON_FOCUS: Asset = asset!("/assets/icons/discipline/focus.png");
static ICON_VIGILANCE: Asset = asset!("/assets/icons/discipline/vigilance.png");
static ICON_DEFENSE: Asset = asset!("/assets/icons/discipline/defense.png");
static ICON_COMBAT: Asset = asset!("/assets/icons/discipline/combat.png");
static ICON_WATCHMAN: Asset = asset!("/assets/icons/discipline/watchman.png");
static ICON_CONCENTRATION: Asset = asset!("/assets/icons/discipline/concentration.png");
static ICON_GUNNERY: Asset = asset!("/assets/icons/discipline/gunnery.png");
static ICON_ASSAULT_SPECIALIST: Asset = asset!("/assets/icons/discipline/assault-specialist.png");
static ICON_COMBAT_MEDIC: Asset = asset!("/assets/icons/discipline/combat-medic.png");
static ICON_PLASMATECH: Asset = asset!("/assets/icons/discipline/plasmatech.png");
static ICON_SHIELD_SPECIALIST: Asset = asset!("/assets/icons/discipline/shield-specialist.png");
static ICON_TACTICS: Asset = asset!("/assets/icons/discipline/tactics.png");
static ICON_SCRAPPER: Asset = asset!("/assets/icons/discipline/scrapper.png");
static ICON_RUFFIAN: Asset = asset!("/assets/icons/discipline/ruffian.png");
static ICON_SAWBONES: Asset = asset!("/assets/icons/discipline/sawbones.png");
static ICON_SHARPSHOOTER: Asset = asset!("/assets/icons/discipline/sharpshooter.png");
static ICON_SABOTEUR: Asset = asset!("/assets/icons/discipline/saboteur.png");
static ICON_DIRTY_FIGHTING: Asset = asset!("/assets/icons/discipline/dirty-fighting.png");
static ICON_COMPANION: Asset = asset!("/assets/icons/discipline/companion.png");

static ICON_CLASS_SORCERER: Asset = asset!("/assets/icons/class/sorcerer.png");
static ICON_CLASS_ASSASSIN: Asset = asset!("/assets/icons/class/assassin.png");
static ICON_CLASS_JUGGERNAUT: Asset = asset!("/assets/icons/class/juggernaut.png");
static ICON_CLASS_MARAUDER: Asset = asset!("/assets/icons/class/marauder.png");
static ICON_CLASS_MERCENARY: Asset = asset!("/assets/icons/class/mercenary.png");
static ICON_CLASS_POWERTECH: Asset = asset!("/assets/icons/class/powertech.png");
static ICON_CLASS_OPERATIVE: Asset = asset!("/assets/icons/class/operative.png");
static ICON_CLASS_SNIPER: Asset = asset!("/assets/icons/class/sniper.png");
static ICON_CLASS_SAGE: Asset = asset!("/assets/icons/class/sage.png");
static ICON_CLASS_SHADOW: Asset = asset!("/assets/icons/class/shadow.png");
static ICON_CLASS_GUARDIAN: Asset = asset!("/assets/icons/class/guardian.png");
static ICON_CLASS_SENTINEL: Asset = asset!("/assets/icons/class/sentinel.png");
static ICON_CLASS_COMMANDO: Asset = asset!("/assets/icons/class/commando.png");
static ICON_CLASS_VANGUARD: Asset = asset!("/assets/icons/class/vanguard.png");
static ICON_CLASS_SCOUNDREL: Asset = asset!("/assets/icons/class/scoundrel.png");
static ICON_CLASS_GUNSLINGER: Asset = asset!("/assets/icons/class/gunslinger.png");

static ICON_ROLE_TANK: Asset = asset!("/assets/icons/role/icon_tank.png");
static ICON_ROLE_HEALER: Asset = asset!("/assets/icons/role/icon_heal.png");
static ICON_ROLE_DPS: Asset = asset!("/assets/icons/role/icon_dps.png");

static ICON_CREW_ARMORMECH: Asset = asset!("/assets/icons/crew/armormech.png");
static ICON_CREW_ARMSTECH: Asset = asset!("/assets/icons/crew/armstech.png");
static ICON_CREW_ARTIFICE: Asset = asset!("/assets/icons/crew/artifice.png");
static ICON_CREW_BIOCHEM: Asset = asset!("/assets/icons/crew/biochem.png");
static ICON_CREW_CYBERTECH: Asset = asset!("/assets/icons/crew/cybertech.png");
static ICON_CREW_SYNTHWEAVING: Asset = asset!("/assets/icons/crew/synthweaving.png");
static ICON_CREW_ARCHAEOLOGY: Asset = asset!("/assets/icons/crew/archaeology.png");
static ICON_CREW_BIOANALYSIS: Asset = asset!("/assets/icons/crew/bioanalysis.png");
static ICON_CREW_SCAVENGING: Asset = asset!("/assets/icons/crew/scavenging.png");
static ICON_CREW_SLICING: Asset = asset!("/assets/icons/crew/slicing.png");
static ICON_CREW_DIPLOMACY: Asset = asset!("/assets/icons/crew/diplomacy.png");
static ICON_CREW_INVESTIGATION: Asset = asset!("/assets/icons/crew/investigation.png");
static ICON_CREW_TREASURE_HUNTING: Asset = asset!("/assets/icons/crew/treasure-hunting.png");
static ICON_CREW_UNDERWORLD_TRADING: Asset = asset!("/assets/icons/crew/underworld-trading.png");

pub fn get_class_icon(icon_name: &str) -> Option<&'static Asset> {
    match icon_name {
        "lightning.png" => Some(&ICON_LIGHTNING),
        "madness.png" => Some(&ICON_MADNESS),
        "corruption.png" => Some(&ICON_CORRUPTION),
        "hatred.png" => Some(&ICON_HATRED),
        "darkness.png" => Some(&ICON_DARKNESS),
        "deception.png" => Some(&ICON_DECEPTION),
        "vengeance.png" => Some(&ICON_VENGEANCE),
        "immortal.png" => Some(&ICON_IMMORTAL),
        "rage.png" => Some(&ICON_RAGE),
        "annihilation.png" => Some(&ICON_ANNIHILATION),
        "carnage.png" => Some(&ICON_CARNAGE),
        "fury.png" => Some(&ICON_FURY),
        "arsenal.png" => Some(&ICON_ARSENAL),
        "innovative-ordnance.png" => Some(&ICON_INNOVATIVE_ORDNANCE),
        "bodyguard.png" => Some(&ICON_BODYGUARD),
        "shield-tech.png" => Some(&ICON_SHIELD_TECH),
        "pyrotech.png" => Some(&ICON_PYROTECH),
        "advanced-prototype.png" => Some(&ICON_ADVANCED_PROTOTYPE),
        "concealment.png" => Some(&ICON_CONCEALMENT),
        "lethality.png" => Some(&ICON_LETHALITY),
        "medicine.png" => Some(&ICON_MEDICINE),
        "marksmanship.png" => Some(&ICON_MARKSMANSHIP),
        "engineering.png" => Some(&ICON_ENGINEERING),
        "virulence.png" => Some(&ICON_VIRULENCE),
        "telekinetics.png" => Some(&ICON_TELEKINETICS),
        "seer.png" => Some(&ICON_SEER),
        "balance.png" => Some(&ICON_BALANCE),
        "infiltration.png" => Some(&ICON_INFILTRATION),
        "kinetic-combat.png" => Some(&ICON_KINETIC_COMBAT),
        "serenity.png" => Some(&ICON_SERENITY),
        "focus.png" => Some(&ICON_FOCUS),
        "vigilance.png" => Some(&ICON_VIGILANCE),
        "defense.png" => Some(&ICON_DEFENSE),
        "combat.png" => Some(&ICON_COMBAT),
        "watchman.png" => Some(&ICON_WATCHMAN),
        "concentration.png" => Some(&ICON_CONCENTRATION),
        "gunnery.png" => Some(&ICON_GUNNERY),
        "assault-specialist.png" => Some(&ICON_ASSAULT_SPECIALIST),
        "combat-medic.png" => Some(&ICON_COMBAT_MEDIC),
        "plasmatech.png" => Some(&ICON_PLASMATECH),
        "shield-specialist.png" => Some(&ICON_SHIELD_SPECIALIST),
        "tactics.png" => Some(&ICON_TACTICS),
        "scrapper.png" => Some(&ICON_SCRAPPER),
        "ruffian.png" => Some(&ICON_RUFFIAN),
        "sawbones.png" => Some(&ICON_SAWBONES),
        "sharpshooter.png" => Some(&ICON_SHARPSHOOTER),
        "saboteur.png" => Some(&ICON_SABOTEUR),
        "dirty-fighting.png" => Some(&ICON_DIRTY_FIGHTING),
        "companion.png" => Some(&ICON_COMPANION),
        "sorcerer.png" => Some(&ICON_CLASS_SORCERER),
        "assassin.png" => Some(&ICON_CLASS_ASSASSIN),
        "juggernaut.png" => Some(&ICON_CLASS_JUGGERNAUT),
        "marauder.png" => Some(&ICON_CLASS_MARAUDER),
        "mercenary.png" => Some(&ICON_CLASS_MERCENARY),
        "powertech.png" => Some(&ICON_CLASS_POWERTECH),
        "operative.png" => Some(&ICON_CLASS_OPERATIVE),
        "sniper.png" => Some(&ICON_CLASS_SNIPER),
        "sage.png" => Some(&ICON_CLASS_SAGE),
        "shadow.png" => Some(&ICON_CLASS_SHADOW),
        "guardian.png" => Some(&ICON_CLASS_GUARDIAN),
        "sentinel.png" => Some(&ICON_CLASS_SENTINEL),
        "commando.png" => Some(&ICON_CLASS_COMMANDO),
        "vanguard.png" => Some(&ICON_CLASS_VANGUARD),
        "scoundrel.png" => Some(&ICON_CLASS_SCOUNDREL),
        "gunslinger.png" => Some(&ICON_CLASS_GUNSLINGER),
        _ => None,
    }
}

pub fn get_role_icon(icon_name: &str) -> Option<&'static Asset> {
    match icon_name {
        "icon_tank.png" => Some(&ICON_ROLE_TANK),
        "icon_heal.png" => Some(&ICON_ROLE_HEALER),
        "icon_dps.png" => Some(&ICON_ROLE_DPS),
        _ => None,
    }
}

/// By the names in `CREW_SKILLS`
pub fn get_crew_skill_icon(name: &str) -> Option<&'static Asset> {
    match name {
        "Armormech" => Some(&ICON_CREW_ARMORMECH),
        "Armstech" => Some(&ICON_CREW_ARMSTECH),
        "Artifice" => Some(&ICON_CREW_ARTIFICE),
        "Biochem" => Some(&ICON_CREW_BIOCHEM),
        "Cybertech" => Some(&ICON_CREW_CYBERTECH),
        "Synthweaving" => Some(&ICON_CREW_SYNTHWEAVING),
        "Archaeology" => Some(&ICON_CREW_ARCHAEOLOGY),
        "Bioanalysis" => Some(&ICON_CREW_BIOANALYSIS),
        "Scavenging" => Some(&ICON_CREW_SCAVENGING),
        "Slicing" => Some(&ICON_CREW_SLICING),
        "Diplomacy" => Some(&ICON_CREW_DIPLOMACY),
        "Investigation" => Some(&ICON_CREW_INVESTIGATION),
        "Treasure Hunting" => Some(&ICON_CREW_TREASURE_HUNTING),
        "Underworld Trading" => Some(&ICON_CREW_UNDERWORLD_TRADING),
        _ => None,
    }
}

/// Role icon then discipline icon, from their icon file names. `class_look` sizes the discipline
/// icon as `class-icon` (explorer cards) instead of `discipline-icon` (history tables)
#[component]
pub fn SpecIcons(
    role: Option<String>,
    icon: Option<String>,
    #[props(default)] class_look: bool,
    #[props(default)] title: Option<String>,
) -> Element {
    let role = role.as_deref().and_then(get_role_icon);
    let icon = icon.as_deref().and_then(get_class_icon);
    rsx! {
        if let Some(src) = role {
            img { class: "role-icon", src: *src, alt: "" }
        }
        if let Some(src) = icon {
            img { class: if class_look { "class-icon" } else { "discipline-icon" }, src: *src, title, alt: "" }
        }
    }
}
