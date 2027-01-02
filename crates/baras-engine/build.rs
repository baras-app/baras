use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;
use std::io::{BufWriter, Write};
use std::path::Path;

const IMPERIAL: [&str; 4] = ["agent", "bounty_hunter", "sith_warrior", "sith_inquisitor"];
const REPUBLIC: [&str; 4] = ["trooper", "smuggler", "jedi_knight", "jedi_consular"];

fn main() {
    let out_dir = env::var("OUT_DIR").unwrap();

    generate_off_gcd_set(&out_dir);
    generate_attack_types_map(&out_dir);
    generate_periodic_damage_set(&out_dir);
    generate_alacrity_buffs_map(&out_dir);
    generate_channel_times_map(&out_dir);
    generate_internal_names_map(&out_dir);
    generate_model_ability_names(&out_dir);
    generate_discipline_abilities_map(&out_dir);
    generate_interrupt_abilities_set(&out_dir);
    generate_long_cooldown_set(&out_dir);
    generate_battle_rez_set(&out_dir);
    generate_cleanse_abilities_set(&out_dir);
    let mirrors = mirror_entries();
    generate_mirror_abilities_map(&out_dir, &mirrors);
    generate_defensive_cooldown_sets(&out_dir, &mirrors);
    generate_raid_debuffs_map(&out_dir);
    generate_taunt_effects_map(&out_dir);
    generate_buff_ends(&out_dir);
    generate_pvp_areas(&out_dir);
    generate_npc_radii(&out_dir);
    generate_shields(&out_dir);

    emit_version();

    println!("cargo:rerun-if-changed={GAME_DATA}");

    if env::var_os("CARGO_FEATURE_BUNDLED").is_some() {
        generate_bundled_definitions(&out_dir);
        println!("cargo:rerun-if-changed={DEFINITIONS}");
    }
}

const APP_CONFIG: &str = "../../app/src-tauri/tauri.conf.json";

/// The engine goes by the version of the app it is released with
fn emit_version() {
    println!("cargo:rerun-if-changed={APP_CONFIG}");
    let config = fs::read_to_string(APP_CONFIG).unwrap_or_else(|e| panic!("{APP_CONFIG}: {e}"));
    let config: serde_json::Value = serde_json::from_str(&config).unwrap_or_else(|e| panic!("{APP_CONFIG}: {e}"));
    let version = config["version"].as_str().expect("a version in tauri.conf.json");
    println!("cargo:rustc-env=BARAS_VERSION={version}");
}

const DEFINITIONS: &str = "../../definitions";

/// Encounter files with their boss models, then effect files, each in name order
fn generate_bundled_definitions(out_dir: &str) {
    let root = Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap()).join(DEFINITIONS);
    let mut names = Vec::new();
    collect_definitions(&root, "encounters", &mut names);
    collect_definitions(&root, "effects", &mut names);

    let path = Path::new(out_dir).join("bundled_definitions.rs");
    let mut file = BufWriter::new(fs::File::create(path).unwrap());
    writeln!(file, "static BUNDLED_DEFINITIONS: &[(&str, &str)] = &[").unwrap();
    for name in names {
        let path = root.join(&name);
        writeln!(file, "    ({name:?}, include_str!({:?})),", path.to_str().unwrap()).unwrap();
    }
    writeln!(file, "];").unwrap();
}

fn collect_definitions(root: &Path, folder: &str, names: &mut Vec<String>) {
    let mut entries: Vec<_> = fs::read_dir(root.join(folder)).unwrap().map(|e| e.unwrap()).collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let name = entry.file_name().into_string().unwrap();
        let below = format!("{folder}/{name}");
        if entry.path().is_dir() {
            collect_definitions(root, &below, names);
        } else if name.ends_with(".model.json")
            // Neither the pre-rework copies nor the template players fill in
            || (name.ends_with(".toml") && name != "custom.toml")
        {
            names.push(below);
        }
    }
}

const GAME_DATA: &str = "../../assets/game-data";

fn read_game_data(file: &str) -> String {
    fs::read_to_string(Path::new(GAME_DATA).join(file)).unwrap_or_else(|e| panic!("{GAME_DATA}/{file}: {e}"))
}

/// Off-GCD abilities: no `ablGlobalCooldownTime` in the game data, plus the IDs in
/// off_gcd_extra.txt for what the extractor does not reach (adrenals, medpacs, mounts).
fn generate_off_gcd_set(out_dir: &str) {
    let extra = read_game_data("off_gcd_extra.txt");
    let ids = ability_rows()
        .iter()
        .filter(|f| f[5].is_empty())
        .filter_map(|f| f[1].parse().ok())
        .chain(extra.lines().filter_map(|l| l.trim().parse().ok()))
        .collect();
    write_id_set(out_dir, "off_gcd_abilities.rs", "OFF_GCD_ABILITIES", ids);
    let conditional = read_game_data("conditional_off_gcd.txt");
    let ids = conditional.lines().filter_map(|l| l.trim().parse().ok()).collect();
    write_id_set(out_dir, "conditional_off_gcd.rs", "CONDITIONAL_OFF_GCD", ids);
}

/// Class abilities with cooldown >= `LONG_COOLDOWN_SECS`, plus off_gcd_extra.txt consumables
/// (adrenals, medpacs): the presses Compare lines up as cooldowns.
fn generate_long_cooldown_set(out_dir: &str) {
    const LONG_COOLDOWN_SECS: f32 = 30.0;
    let extra = read_game_data("off_gcd_extra.txt");
    let ids = ability_rows()
        .iter()
        .filter(|f| is_player_class(&f[0]))
        .filter(|f| {
            f.get(18)
                .and_then(|c| c.parse::<f32>().ok())
                .is_some_and(|c| c >= LONG_COOLDOWN_SECS)
        })
        .filter_map(|f| f[1].parse().ok())
        .chain(extra.lines().filter_map(|l| l.trim().parse().ok()))
        .collect();
    write_id_set(out_dir, "long_cooldown_abilities.rs", "LONG_COOLDOWN_ABILITIES", ids);
}

/// Columns: fqn(0), global_combat_id(1), name(2), ablGlobalCooldownTime(5), mirror_fqn(6),
/// is_interrupt(8), its_revive(10), channel_time(17), cooldown(18), disciplines(20), channel_ticks(21).
fn ability_rows() -> Vec<Vec<String>> {
    let csv = read_game_data("ability_data.csv");
    csv.trim_start_matches('\u{feff}')
        .lines()
        .skip(1)
        .map(split_csv_line)
        .filter(|f| f.len() > 10)
        .collect()
}

/// Before the name of an effect the game never shows
const HIDDEN: &str = "[HIDDEN]";

fn effect_rows() -> Vec<Vec<String>> {
    let csv = read_game_data("effect_data.csv");
    csv.trim_start_matches('\u{feff}')
        .lines()
        .skip(1)
        .map(split_csv_line)
        .filter(|f| f.len() > 4)
        .collect()
}

fn is_player_class(fqn: &str) -> bool {
    matches!(fqn.split('.').nth(1), Some(c) if IMPERIAL.contains(&c) || REPUBLIC.contains(&c))
}

fn write_id_set(out_dir: &str, file_name: &str, static_name: &str, mut ids: Vec<i64>) {
    ids.sort_unstable();
    ids.dedup();
    let mut file = BufWriter::new(fs::File::create(Path::new(out_dir).join(file_name)).unwrap());
    let mut builder = phf_codegen::Set::new();
    for id in &ids {
        builder.entry(*id);
    }
    writeln!(file, "pub static {static_name}: phf::Set<i64> = {};", builder.build()).unwrap();
}

/// PvP instance area ids by kind, from `game-data/pvp_areas.csv` (`id,kind,slug,name`).
fn generate_pvp_areas(out_dir: &str) {
    let csv = read_game_data("pvp_areas.csv");
    let rows: Vec<(i64, &str)> = csv
        .lines()
        .skip(1)
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            let mut fields = line.split(',');
            let id = fields.next().and_then(|id| id.parse().ok());
            match (id, fields.next()) {
                (Some(id), Some(kind @ ("warzone" | "arena"))) => (id, kind),
                _ => panic!("pvp_areas.csv: bad row (id,kind,slug,name; kind warzone|arena): {line}"),
            }
        })
        .collect();
    let mut file = BufWriter::new(fs::File::create(Path::new(out_dir).join("pvp_areas.rs")).unwrap());
    for (kind, name, doc) in [
        ("warzone", "WARZONE_AREA_IDS", "8-player warzones"),
        ("arena", "ARENA_AREA_IDS", "4-player arenas"),
    ] {
        let ids: Vec<i64> = rows.iter().filter(|(_, k)| *k == kind).map(|(id, _)| *id).collect();
        writeln!(file, "/// {doc}\npub const {name}: [i64; {}] = {ids:?};", ids.len()).unwrap();
    }
}

/// NPC id → hit radius in meters, from `game-data/npc_radius.csv` (`npc_id,radius_m,spec`).
/// The file only lists NPCs that differ from the 1 m default.
fn generate_npc_radii(out_dir: &str) {
    let csv = read_game_data("npc_radius.csv");
    let mut builder = phf_codegen::Map::new();
    for line in csv.lines().skip(1) {
        let mut cols = line.split(',');
        let (Some(Ok(id)), Some(Ok(radius))) = (cols.next().map(str::parse::<i64>), cols.next().map(str::parse::<f32>))
        else {
            panic!("npc_radius.csv: bad row (npc_id,radius_m,spec): {line}");
        };
        builder.entry(id, format!("{radius}f32"));
    }
    let mut file = BufWriter::new(fs::File::create(Path::new(out_dir).join("npc_radius.rs")).unwrap());
    writeln!(file, "static NPC_RADII: phf::Map<i64, f32> = {};", builder.build()).unwrap();
}

/// Dedicated interrupts: abilities that interrupt and are off the GCD. Abilities that
/// interrupt as a side effect (Force Leap, Backstab) are on the GCD and stay out.
fn generate_interrupt_abilities_set(out_dir: &str) {
    let ids = ability_rows()
        .iter()
        .filter(|f| f[8] == "True" && f[5].is_empty())
        .filter_map(|f| f[1].parse().ok())
        .collect();
    write_id_set(out_dir, "interrupt_abilities.rs", "INTERRUPT_ABILITIES", ids);
}

/// `CAST_TIMES`, `CHANNEL_TIMES` (base seconds) and `CHANNEL_TICKS` (full channel tick counts).
fn generate_channel_times_map(out_dir: &str) {
    let rows = ability_rows();
    let mut file = BufWriter::new(fs::File::create(Path::new(out_dir).join("channel_abilities.rs")).unwrap());
    for (static_name, column) in [("CAST_TIMES", 16), ("CHANNEL_TIMES", 17)] {
        let mut entries = BTreeMap::new();
        for f in &rows {
            let (Ok(id), Some(Ok(secs))) = (f[1].parse::<i64>(), f.get(column).map(|s| s.parse::<f32>())) else {
                continue;
            };
            entries.insert(id, format!("{secs}f32"));
        }
        let mut builder = phf_codegen::Map::new();
        for (id, secs) in &entries {
            builder.entry(*id, secs);
        }
        writeln!(file, "static {static_name}: phf::Map<i64, f32> = {};", builder.build()).unwrap();
    }
    // Ticks of a full channel (`channel_ticks` column); fewer than 2 is no channel
    let mut ticks = BTreeMap::new();
    for f in &rows {
        if let (Ok(id), Some(Ok(n))) = (f[1].parse::<i64>(), f.get(21).map(|s| s.parse::<u8>()))
            && n >= 2
        {
            ticks.insert(id, n.to_string());
        }
    }
    let mut builder = phf_codegen::Map::new();
    for (id, n) in &ticks {
        builder.entry(*id, n);
    }
    writeln!(file, "static CHANNEL_TICKS: phf::Map<i64, u8> = {};", builder.build()).unwrap();

    // Channels a consumed proc shortens: ability → (proc effect id, ticks),
    // each line also entered for the mirror class's ability and proc
    let procs = read_game_data("channel_procs.csv");
    let mirrors = mirror_entries();
    let mirror = |id: i64| mirrors.get(&id).map_or(id, |m| m.0);
    let mut entries = BTreeMap::new();
    for line in procs.lines().skip(1) {
        let f: Vec<&str> = line.split(',').collect();
        if let (Some(Ok(id)), Some(Ok(proc_id)), Some(Ok(n))) = (
            f.first().map(|s| s.parse::<i64>()),
            f.get(1).map(|s| s.parse::<i64>()),
            f.get(2).map(|s| s.parse::<u8>()),
        ) && n >= 2
        {
            entries.insert(id, format!("({proc_id}i64, {n}u8)"));
            entries.insert(mirror(id), format!("({}i64, {n}u8)", mirror(proc_id)));
        }
    }
    let mut builder = phf_codegen::Map::new();
    for (id, value) in &entries {
        builder.entry(*id, value);
    }
    writeln!(
        file,
        "static CHANNEL_PROCS: phf::Map<i64, (i64, u8)> = {};",
        builder.build()
    )
    .unwrap();
}

/// Last dotted part in title case (`...ip_cpt.sticky_grenade` → "Sticky Grenade"); a one-word
/// last part takes its owner along (`...raptus.passive` → "Raptus Passive").
fn readable_name(fqn: &str) -> String {
    // Folders that group abilities rather than name what owns them
    const GROUPING: [&str; 8] = [
        "logic", "zlogic", "utility", "combat", "shared", "general", "passive", "passives",
    ];
    let is_grouping = |part: &str| {
        GROUPING.contains(&part)
            || part
                .strip_prefix("difficulty_")
                .is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit()))
    };
    let mut parts = fqn.rsplit('.');
    let tail = parts.next().unwrap_or("");
    let owner = match tail.contains('_') {
        true => None,
        false => parts.find(|part| !is_grouping(part)),
    };
    owner
        .into_iter()
        .chain([tail])
        .flat_map(|part| part.split('_'))
        .filter(|word| !word.is_empty())
        .map(|word| {
            let mut chars = word.chars();
            let first = chars.next().map(|c| c.to_ascii_uppercase());
            first.into_iter().chain(chars).collect::<String>()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Ability/effect ID → bracketed name for ones the game shows none for (boss mechanics, hidden
/// helpers), as `INTERNAL_NAMES`. Columns: fqn(0), global_combat_id(1), name(2); in effect_data.csv
/// effect_id(0), ability_fqn(2), name(4).
fn generate_internal_names_map(out_dir: &str) {
    let mut entries: BTreeMap<i64, String> = BTreeMap::new();
    for f in ability_rows() {
        if let Ok(id) = f[1].trim().parse::<i64>()
            && f[2].trim().is_empty()
        {
            entries.insert(id, readable_name(&f[0]));
        }
    }
    for f in effect_rows() {
        let Ok(id) = f[0].parse::<i64>() else { continue };
        let name = f[4].trim();
        if !name.is_empty() && !name.starts_with(HIDDEN) {
            continue;
        }
        let own = name.trim_start_matches(HIDDEN).trim();
        match own.is_empty() {
            true => entries.entry(id).or_insert_with(|| readable_name(&f[2])),
            false => entries.entry(id).or_insert_with(|| own.to_string()),
        };
    }
    entries.retain(|_, name| !name.is_empty());

    let mut file = BufWriter::new(fs::File::create(Path::new(out_dir).join("internal_names.rs")).unwrap());
    let mut builder = phf_codegen::Map::new();
    let quoted: Vec<(i64, String)> = entries
        .iter()
        .map(|(id, name)| (*id, format!("{:?}", format!("[{name}]"))))
        .collect();
    for (id, name) in &quoted {
        builder.entry(*id, name);
    }
    writeln!(
        file,
        "static INTERNAL_NAMES: phf::Map<i64, &str> = {};",
        builder.build()
    )
    .unwrap();
}

/// Display names of what the bundled encounters mention, for the boss priority board's rows and the editors, only
/// those: the full ability list would add every NPC in the game to the binary
fn generate_model_ability_names(out_dir: &str) {
    let mut ids = BTreeSet::new();
    let mut in_definitions = BTreeSet::new();
    let mut dirs = vec![Path::new("../../definitions/encounters").to_path_buf()];
    while let Some(dir) = dirs.pop() {
        println!("cargo:rerun-if-changed={}", dir.display());
        for entry in fs::read_dir(&dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                dirs.push(path);
            } else if path.to_string_lossy().ends_with(".model.json") {
                let text = fs::read_to_string(&path).unwrap_or_default();
                for part in text.split("\"id\":").skip(1) {
                    let digits: String = part.trim_start().chars().take_while(char::is_ascii_digit).collect();
                    if let Ok(id) = digits.parse::<i64>() {
                        ids.insert(id);
                    }
                }
            } else if path.extension().is_some_and(|e| e == "toml") {
                let text = fs::read_to_string(&path).unwrap_or_default();
                let numbers = text.split(|c: char| !c.is_ascii_digit()).filter(|n| n.len() > 12);
                in_definitions.extend(numbers.filter_map(|n| n.parse::<i64>().ok()));
            }
        }
    }
    let mut builder = phf_codegen::Map::new();
    let mut seen = BTreeSet::new();
    for f in ability_rows() {
        if let Ok(id) = f[1].trim().parse::<i64>()
            && (ids.contains(&id) || in_definitions.contains(&id))
            && !f[2].trim().is_empty()
            && seen.insert(id)
        {
            builder.entry(id, format!("{:?}", f[2].trim()));
        }
    }
    for f in effect_rows() {
        let name = f[4].trim();
        if let Ok(id) = f[0].parse::<i64>()
            && in_definitions.contains(&id)
            && !ids.contains(&id)
            && !name.is_empty()
            && !name.starts_with(HIDDEN)
            && seen.insert(id)
        {
            builder.entry(id, format!("{name:?}"));
        }
    }
    let mut file = BufWriter::new(fs::File::create(Path::new(out_dir).join("model_ability_names.rs")).unwrap());
    writeln!(
        file,
        "static MODEL_ABILITY_NAMES: phf::Map<i64, &str> = {};",
        builder.build()
    )
    .unwrap();
}

fn generate_cleanse_abilities_set(out_dir: &str) {
    const CLEANSES: [&str; 6] = [
        "abl.agent.toxin_scan",
        "abl.smuggler.triage",
        "abl.bounty_hunter.cure",
        "abl.trooper.field_aid",
        "abl.sith_inquisitor.expunge",
        "abl.jedi_consular.restoration",
    ];
    let ids = ability_rows()
        .iter()
        .filter(|f| CLEANSES.contains(&f[0].as_str()))
        .filter_map(|f| f[1].parse().ok())
        .collect();
    write_id_set(out_dir, "cleanse_abilities.rs", "CLEANSE_ABILITIES", ids);
}

fn generate_battle_rez_set(out_dir: &str) {
    let ids = ability_rows()
        .iter()
        .filter(|f| f[10] == "True" && is_player_class(&f[0]))
        .filter_map(|f| f[1].parse().ok())
        .collect();
    write_id_set(out_dir, "battle_rez_abilities.rs", "BATTLE_REZ_ABILITY_IDS", ids);
}

fn generate_attack_types_map(out_dir: &str) {
    let csv = read_game_data("attack_types.csv");

    let mut entries = BTreeMap::new();
    for line in csv.lines().skip(1) {
        let fields: Vec<&str> = line.split(',').collect();
        if fields.len() < 2 {
            continue;
        }
        let id: i64 = match fields[0].trim().parse() {
            Ok(v) => v,
            Err(_) => continue,
        };
        let attack_type = fields[1].trim();
        if matches!(attack_type, "" | "None" | "God") {
            continue;
        }
        entries.entry(id).or_insert(attack_type.to_string());
    }
    // What the list lacks, mostly newer abilities
    for f in ability_rows() {
        if let Ok(id) = f[1].parse::<i64>()
            && matches!(f[4].as_str(), "Melee" | "Ranged" | "Force" | "Tech")
        {
            entries.entry(id).or_insert(f[4].clone());
        }
    }

    let path = Path::new(out_dir).join("attack_types.rs");
    let mut file = BufWriter::new(fs::File::create(&path).unwrap());

    let mut builder = phf_codegen::Map::new();
    let quoted: Vec<_> = entries.iter().map(|(id, at)| (*id, format!("\"{}\"", at))).collect();
    for (id, at) in &quoted {
        builder.entry(*id, at);
    }

    writeln!(
        file,
        "pub static ATTACK_TYPES: phf::Map<i64, &'static str> = {};",
        builder.build()
    )
    .unwrap();
}

/// Damage lines of a DoT carry the id of its effect when that has a name of its own, else the id of its ability. In
/// effect_data.csv: effect_id(0), has_own_name(5), kind(8), tags(9), tick_interval_secs(13).
fn generate_periodic_damage_set(out_dir: &str) {
    const ABILITY_BITS: i64 = !0xFFFF_FFFF;
    let csv = read_game_data("effect_data.csv");
    let (mut named, mut unnamed) = (Vec::new(), Vec::new());
    for line in csv.trim_start_matches('\u{feff}').lines().skip(1) {
        let f = split_csv_line(line);
        if f.len() < 14 {
            continue;
        }
        let Ok(id) = f[0].trim().parse::<i64>() else { continue };
        let is_tagged = f[9].split(';').any(|t| t == "debuff.damage_over_time");
        let ticks = !f[13].is_empty();
        if f[5] == "True" {
            if is_tagged || (f[8] == "dot" && ticks) {
                named.push(id);
            }
        } else if is_tagged && ticks {
            unnamed.push(id);
        }
    }
    let abilities: std::collections::BTreeSet<i64> = named.iter().map(|id| id & ABILITY_BITS).collect();
    // Beside a named DoT the ability's own id is its direct part
    unnamed.retain(|id| !abilities.contains(&(id & ABILITY_BITS)));
    named.append(&mut unnamed);
    assert!(!named.is_empty(), "no damage over time in effect_data.csv");
    write_id_set(out_dir, "periodic_damage.rs", "PERIODIC_DAMAGE", named);
}

fn generate_alacrity_buffs_map(out_dir: &str) {
    let csv = read_game_data("alacrity_abilities.csv");

    let mut entries = BTreeMap::new();
    for line in csv.lines().skip(1) {
        let fields: Vec<&str> = line.split(',').collect();
        if fields.len() < 5 {
            continue;
        }
        let id: i64 = match fields[0].trim().parse() {
            Ok(v) => v,
            Err(_) => continue,
        };
        let amount: f32 = match fields[2].trim().parse() {
            Ok(v) => v,
            Err(_) => continue,
        };
        let is_stack = fields[3].trim().eq_ignore_ascii_case("true");
        let duration_secs: f32 = match fields[4].trim().parse() {
            Ok(v) => v,
            Err(_) => continue,
        };
        entries.insert(
            id,
            format!("AlacrityBuff {{ amount: {amount}f32, is_stack: {is_stack}, duration_secs: {duration_secs}f32 }}"),
        );
    }

    let path = Path::new(out_dir).join("alacrity_buffs.rs");
    let mut file = BufWriter::new(fs::File::create(&path).unwrap());

    let mut builder = phf_codegen::Map::new();
    for (id, buff) in &entries {
        builder.entry(*id, buff);
    }

    writeln!(
        file,
        "pub static ALACRITY_BUFFS: phf::Map<i64, AlacrityBuff> = {};",
        builder.build()
    )
    .unwrap();
}

/// Ability ID → bitmask of the disciplines that have it (`disciplines` column), with
/// bit i standing for row i of game-data/discipline_ids.csv.
fn generate_discipline_abilities_map(out_dir: &str) {
    let ids = read_game_data("discipline_ids.csv");
    let disciplines: Vec<(&str, i64)> = ids
        .lines()
        .skip(1)
        .filter_map(|l| {
            let mut f = l.split(',');
            Some((f.next()?, f.next()?.trim().parse().ok()?))
        })
        .collect();
    assert!(disciplines.len() <= 64, "discipline mask is a u64");

    let mut entries = BTreeMap::new();
    for f in ability_rows() {
        let (Ok(id), Some(keys)) = (f[1].parse::<i64>(), f.get(20)) else {
            continue;
        };
        let mask = keys
            .split(';')
            .filter_map(|k| disciplines.iter().position(|(d, _)| *d == k))
            .fold(0u64, |m, bit| m | 1 << bit);
        if mask != 0 {
            entries.insert(id, format!("{mask}u64"));
        }
    }

    let path = Path::new(out_dir).join("discipline_abilities.rs");
    let mut file = BufWriter::new(fs::File::create(&path).unwrap());
    let guids: Vec<String> = disciplines.iter().map(|(_, guid)| guid.to_string()).collect();
    writeln!(
        file,
        "static DISCIPLINE_GUIDS: [i64; {}] = [{}];",
        guids.len(),
        guids.join(", ")
    )
    .unwrap();

    let mut builder = phf_codegen::Map::new();
    for (id, mask) in &entries {
        builder.entry(*id, mask);
    }
    writeln!(
        file,
        "static ABILITY_DISCIPLINES: phf::Map<i64, u64> = {};",
        builder.build()
    )
    .unwrap();
}

fn split_csv_line(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    for c in line.chars() {
        match c {
            '"' => in_quotes = !in_quotes,
            ',' if !in_quotes => fields.push(std::mem::take(&mut cur)),
            _ => cur.push(c),
        }
    }
    fields.push(cur);
    fields
}

/// Republic/Imperial mirror pairs, plus the named effects of those abilities: an effect's mirror is the
/// effect with the same number on the mirror ability. Returns id → (mirror id, mirror name, keyed side is Imperial).
/// Columns: fqn(0), global_combat_id(1), name(2), mirror_fqn(6); in effect_data.csv effect_id(0),
/// ability_fqn(2), effect_number(3), name(4), has_own_name(5).
fn mirror_entries() -> BTreeMap<i64, (i64, String, bool)> {
    let mut by_fqn: BTreeMap<String, (i64, String, bool)> = BTreeMap::new();
    let mut pairs: Vec<(String, String)> = Vec::new();
    for f in ability_rows() {
        if f[6].is_empty() {
            continue;
        }
        let Ok(id) = f[1].trim().parse::<i64>() else { continue };
        let class = f[0].split('.').nth(1).unwrap_or("");
        by_fqn.insert(f[0].clone(), (id, f[2].clone(), IMPERIAL.contains(&class)));
        pairs.push((f[0].clone(), f[6].clone()));
    }

    let mut entries = BTreeMap::new();
    for (fqn, mirror_fqn) in &pairs {
        let (Some((id, _, is_imperial)), Some((mid, mname, _))) = (by_fqn.get(fqn), by_fqn.get(mirror_fqn)) else {
            continue;
        };
        entries.insert(*id, (*mid, mname.clone(), *is_imperial));
    }

    // Named effects log under their own ID. One the mirror ability has no
    // counterpart for maps to itself, so it is not renamed after the ability.
    let csv = read_game_data("effect_data.csv");
    let effects: Vec<Vec<String>> = csv
        .trim_start_matches('\u{feff}')
        .lines()
        .skip(1)
        .map(split_csv_line)
        .filter(|f| f.len() > 5)
        .collect();
    let mut by_number: BTreeMap<(&str, &str), (i64, &str)> = BTreeMap::new();
    for f in &effects {
        if let Ok(id) = f[0].parse::<i64>() {
            by_number.entry((&f[2], &f[3])).or_insert((id, &f[4]));
        }
    }
    let mirror_of: BTreeMap<&str, &str> = pairs.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    for f in effects.iter().filter(|f| f[5] == "True") {
        let (Ok(id), Some(mirror_fqn)) = (f[0].parse::<i64>(), mirror_of.get(f[2].as_str())) else {
            continue;
        };
        if !by_fqn.contains_key(*mirror_fqn) {
            continue;
        }
        let Some((_, _, is_imperial)) = by_fqn.get(&f[2]) else {
            continue;
        };
        let (mid, mname) = by_number
            .get(&(*mirror_fqn, f[3].as_str()))
            .copied()
            .unwrap_or((id, &f[4]));
        entries
            .entry(id)
            .or_insert_with(|| (mid, mname.to_string(), *is_imperial));
    }
    entries
}

fn generate_mirror_abilities_map(out_dir: &str, entries: &BTreeMap<i64, (i64, String, bool)>) {
    let path = Path::new(out_dir).join("mirror_abilities.rs");
    let mut file = BufWriter::new(fs::File::create(&path).unwrap());

    let mut builder = phf_codegen::Map::new();
    for (id, (mid, mname, is_imperial)) in entries {
        builder.entry(
            *id,
            format!("MirrorAbility {{ mirror_id: {mid}i64, mirror_name: {mname:?}, is_imperial: {is_imperial} }}"),
        );
    }

    writeln!(
        file,
        "pub static MIRROR_ABILITIES: phf::Map<i64, MirrorAbility> = {};",
        builder.build()
    )
    .unwrap();
}

/// Abilities and effects of game-data/defensive_cooldowns.txt (lines of
/// `<ability or -> : <effects>`, `#` comments) and their Republic mirrors.
fn generate_defensive_cooldown_sets(out_dir: &str, mirrors: &BTreeMap<i64, (i64, String, bool)>) {
    let list = read_game_data("defensive_cooldowns.txt");
    let with_mirrors = |ids: &str| -> Vec<i64> {
        ids.split_whitespace()
            .filter_map(|id| id.parse::<i64>().ok())
            .flat_map(|id| [Some(id), mirrors.get(&id).map(|m| m.0)])
            .flatten()
            .collect()
    };
    let (mut abilities, mut effects) = (Vec::new(), Vec::new());
    for line in list.lines() {
        if let Some((ability, line_effects)) = line.split('#').next().unwrap_or("").split_once(':') {
            abilities.extend(with_mirrors(ability));
            effects.extend(with_mirrors(line_effects));
        }
    }
    let path = Path::new(out_dir).join("defensive_cooldowns.rs");
    let mut file = BufWriter::new(fs::File::create(path).unwrap());
    for (name, mut ids) in [("DEFENSIVE_ABILITIES", abilities), ("DEFENSIVE_EFFECTS", effects)] {
        ids.sort_unstable();
        ids.dedup();
        let mut builder = phf_codegen::Set::new();
        for id in &ids {
            builder.entry(*id);
        }
        writeln!(file, "pub static {name}: phf::Set<i64> = {};", builder.build()).unwrap();
    }
}

/// Effect ID → `RaidDebuff` for every named effect carrying the debuff's game tag. Sundered and Unsteady use
/// their `_stacks_by_tag` tag: the plain one is shared with unrelated effects (Diversion is also
/// `accuracy_reduced`). Columns: effect_id(0), has_own_name(5), tags(9).
fn generate_raid_debuffs_map(out_dir: &str) {
    const TAGS: [(&str, &str); 11] = [
        ("debuff.armor_reduced_stacks_by_tag", "Sundered"),
        ("debuff.ranged_vulnerability", "Marked"),
        ("debuff.melee_vulnerability", "BeatDown"),
        ("debuff.tech_vulnerability", "Susceptible"),
        ("debuff.force_vulnerability", "Vulnerable"),
        ("debuff.elemental_and_internal_vulnerability", "Assailable"),
        ("debuff.aoe_vulnerability", "Overwhelmed"),
        ("debuff.trauma", "Trauma"),
        ("debuff.tech_and_force_damage_reduced", "Impaired"),
        ("debuff.ranged_and_melee_damage_reduced", "Weakened"),
        ("debuff.accuracy_reduced_stacks_by_tag", "Unsteady"),
    ];
    let csv = read_game_data("effect_data.csv");
    let mut entries: BTreeMap<i64, &str> = BTreeMap::new();
    for line in csv.trim_start_matches('\u{feff}').lines().skip(1) {
        let f = split_csv_line(line);
        if f.len() < 10 || f[5] != "True" {
            continue;
        }
        let Some((_, variant)) = TAGS.iter().find(|(tag, _)| f[9].split(';').any(|t| t == *tag)) else {
            continue;
        };
        if let Ok(id) = f[0].trim().parse::<i64>() {
            entries.insert(id, variant);
        }
    }
    // A debuff with no ids would read as "nobody brought it" in every fight
    for (tag, variant) in TAGS {
        assert!(
            entries.values().any(|v| *v == variant),
            "no effects tagged {tag} in effect_data.csv"
        );
    }
    let mut file = BufWriter::new(fs::File::create(Path::new(out_dir).join("raid_debuffs.rs")).unwrap());
    let mut builder = phf_codegen::Map::new();
    for (id, variant) in &entries {
        builder.entry(*id, format!("RaidDebuff::{variant}"));
    }
    writeln!(
        file,
        "pub static RAID_DEBUFFS: phf::Map<i64, RaidDebuff> = {};",
        builder.build()
    )
    .unwrap();

    // Not derived here: which discipline's version applies a debuff depends on talents, so
    // scripts/raid_debuff_disciplines.py keeps pairs the game data allows and real logs confirm.
    let ids = read_game_data("discipline_ids.csv");
    let guids: BTreeMap<&str, &str> = ids
        .lines()
        .skip(1)
        .filter_map(|l| {
            let mut f = l.split(',');
            Some((f.next()?, f.next()?.trim()))
        })
        .collect();
    let pairs = read_game_data("raid_debuff_disciplines.csv");
    // A misspelled debuff would match nothing below and drop its rows silently
    for (debuff, _) in pairs.lines().skip(1).filter_map(|l| l.trim().split_once(',')) {
        assert!(
            TAGS.iter().any(|(_, v)| *v == debuff),
            "unknown debuff {debuff} in raid_debuff_disciplines.csv"
        );
    }
    writeln!(
        file,
        "pub static RAID_DEBUFF_DISCIPLINES: [(RaidDebuff, &[i64]); {}] = [",
        TAGS.len()
    )
    .unwrap();
    for (_, variant) in TAGS {
        let able: Vec<&str> = pairs
            .lines()
            .skip(1)
            .filter_map(|l| l.trim().split_once(','))
            .filter(|(debuff, _)| *debuff == variant)
            .map(|(_, key)| *guids.get(key).unwrap_or_else(|| panic!("unknown discipline {key}")))
            .collect();
        writeln!(file, "    (RaidDebuff::{variant}, &[{}]),", able.join(", ")).unwrap();
    }
    writeln!(file, "];").unwrap();
}

/// `SHARED_BUFFS`: player buffs with one name, duration and class tag that stack by tag, each id → the one standing
/// for all, preferably one whose end is logged. `UNLOGGED_ENDS`: ids of unlogged_ends.txt → duration in seconds.
/// effect_data.csv: effect_id(0), ability_fqn(2), name(4), has_own_name(5), kind(8), other_tags(11), duration_secs(12), is_hidden(14),
/// stack_by_tag(19).
fn generate_buff_ends(out_dir: &str) {
    const CLASSES: [&str; 8] = [
        "sith_warrior",
        "sith_inquisitor",
        "bounty_hunter",
        "agent",
        "jedi_knight",
        "jedi_consular",
        "trooper",
        "smuggler",
    ];
    let list = read_game_data("unlogged_ends.txt");
    let unlogged: BTreeMap<i64, Option<f32>> = list
        .lines()
        .filter_map(|l| {
            let mut words = l.split_whitespace();
            Some((
                words.next()?.parse().ok()?,
                words.next().and_then(|secs| secs.parse().ok()),
            ))
        })
        .collect();
    let csv = read_game_data("effect_data.csv");
    let mut durations: BTreeMap<i64, f32> = BTreeMap::new();
    let mut buffs: BTreeMap<(String, String, String), BTreeMap<i64, Vec<String>>> = BTreeMap::new();
    for line in csv.trim_start_matches('\u{feff}').lines().skip(1) {
        let f = split_csv_line(line);
        if f.len() < 20 {
            continue;
        }
        let Ok(id) = f[0].trim().parse::<i64>() else { continue };
        if let Some(listed) = unlogged.get(&id)
            && let Some(secs) = listed.or(f[12].parse().ok())
        {
            durations.insert(id, secs);
        }
        let class = f[2].split('.').nth(1).filter(|class| CLASSES.contains(class));
        if let Some(class) = class
            && f[8] == "buff"
            && f[5] == "True"
            && f[14] == "False"
            && f[19] == "True"
        {
            let tags = f[11].split(';').filter(|tag| tag.starts_with(&format!("{class}.")));
            buffs
                .entry((class.to_string(), f[4].clone(), f[12].clone()))
                .or_default()
                .insert(id, tags.map(str::to_string).collect());
        }
    }
    for id in unlogged.keys() {
        assert!(
            durations.contains_key(id),
            "no duration in effect_data.csv for {id} of unlogged_ends.txt"
        );
    }
    let mut shared = phf_codegen::Map::new();
    for by_id in buffs.values().filter(|by_id| by_id.len() > 1) {
        let mut tags = by_id.values();
        let first = tags.next().unwrap();
        if !first.iter().any(|tag| tags.clone().all(|other| other.contains(tag))) {
            continue;
        }
        let ids: Vec<i64> = by_id.keys().copied().collect();
        let main = ids
            .iter()
            .find(|id| !unlogged.contains_key(id))
            .or(ids.first())
            .unwrap();
        for id in &ids {
            shared.entry(*id, main.to_string());
        }
    }
    let mut ends = phf_codegen::Map::new();
    for (id, secs) in &durations {
        ends.entry(*id, format!("{secs}f32"));
    }
    let mut file = BufWriter::new(fs::File::create(Path::new(out_dir).join("buff_ends.rs")).unwrap());
    writeln!(file, "static SHARED_BUFFS: phf::Map<i64, i64> = {};", shared.build()).unwrap();
    writeln!(file, "static UNLOGGED_ENDS: phf::Map<i64, f32> = {};", ends.build()).unwrap();
}

/// Taunt effects (`debuff.taunt` tag) → whether the ability taunts an area.
/// The exported data has no area flag, so the area taunts are listed by game key.
fn generate_taunt_effects_map(out_dir: &str) {
    const AREA_TAUNTS: [&str; 5] = [
        "mass_mind_control",
        "threatening_scream",
        "challenging_call",
        "sonic_missile",
        "sonic_round",
    ];
    let csv = read_game_data("effect_data.csv");
    let mut entries: BTreeMap<i64, bool> = BTreeMap::new();
    for line in csv.trim_start_matches('\u{feff}').lines().skip(1) {
        let f = split_csv_line(line);
        if f.len() < 10 || !f[9].split(';').any(|t| t == "debuff.taunt") {
            continue;
        }
        if let Ok(id) = f[0].trim().parse::<i64>() {
            let area = f[2].rsplit('.').next().is_some_and(|key| AREA_TAUNTS.contains(&key));
            *entries.entry(id).or_default() |= area;
        }
    }
    // Queries match these ids with `IN (...)`, which is a syntax error empty
    assert!(!entries.is_empty(), "no debuff.taunt effects in effect_data.csv");
    let mut file = BufWriter::new(fs::File::create(Path::new(out_dir).join("taunt_effects.rs")).unwrap());
    let mut builder = phf_codegen::Map::new();
    for (id, area) in &entries {
        builder.entry(*id, area.to_string());
    }
    writeln!(
        file,
        "pub static TAUNT_EFFECTS: phf::Map<i64, bool> = {};",
        builder.build()
    )
    .unwrap();
}

/// Shield absorb tables from effect_data.csv:
/// - `SHIELDS`: exact effect IDs, plus game-data/shield_static.csv for shields the datamined
///   data misses (current data wins on a shared ID)
/// - `SHIELD_BASES`: base ability IDs of unnamed absorb effects
/// - `SHIELD_ABILITY_NAMED_EFFECTS`: other named effects of those abilities, excluded from the base lookup
/// - `STANDARD_RATING`: game-data/standard_rating.csv as `(item_rating, value)` sorted by rating
fn generate_shields(out_dir: &str) {
    let base = |id: i64| id & !0xFFFF_FFFF;
    let csv = read_game_data("effect_data.csv");
    let mut lines = csv.trim_start_matches('\u{feff}').lines();
    let header = split_csv_line(lines.next().expect("effect_data.csv is empty"));
    let col = |name: &str| {
        header
            .iter()
            .position(|h| h == name)
            .unwrap_or_else(|| panic!("no {name} column"))
    };
    let (eid, fqn, own_name, absorbs) = (
        col("effect_id"),
        col("ability_fqn"),
        col("has_own_name"),
        col("absorbs_damage"),
    );
    let terms = [
        "absorb_std_health_pct",
        "absorb_healing_coeff",
        "absorb_std_rating_pct",
        "absorb_flat",
    ]
    .map(col);
    let num = |s: &str| s.parse::<f32>().unwrap_or(0.0);
    let info = |t: [&str; 4]| {
        format!(
            "ShieldInfo {{ std_health_pct: {:?}f32, healing_coeff: {:?}f32, std_rating_pct: {:?}f32, flat: {:?}f32 }}",
            num(t[0]),
            num(t[1]),
            num(t[2]),
            num(t[3])
        )
    };

    let rows: Vec<Vec<String>> = lines
        .map(split_csv_line)
        .filter(|f| f.len() > terms.iter().fold(absorbs, |m, &c| m.max(c)))
        .collect();
    let mut exact: BTreeMap<i64, String> = BTreeMap::new();
    let mut bases: BTreeMap<i64, String> = BTreeMap::new();
    for f in &rows {
        let player = is_player_class(&f[fqn]) || f[fqn].starts_with("abl.itm.");
        let Ok(id) = f[eid].parse::<i64>() else { continue };
        if !player || f[absorbs] != "True" {
            continue;
        }
        let value = info(terms.map(|c| f[c].as_str()));
        if f[own_name] == "True" {
            exact.entry(id).or_insert(value);
        } else {
            bases.entry(base(id)).or_insert(value);
        }
    }
    let extra = read_game_data("shield_static.csv");
    for line in extra.lines().skip(1) {
        let f: Vec<&str> = line.split(',').collect();
        let Some(Ok(id)) = f.first().map(|s| s.parse::<i64>()) else {
            continue;
        };
        let term = |i: usize| f.get(i).copied().unwrap_or("");
        exact
            .entry(id)
            .or_insert_with(|| info([term(2), term(3), term(4), term(5)]));
    }
    let named: BTreeSet<i64> = rows
        .iter()
        .filter(|f| f[own_name] == "True" && f[absorbs] != "True")
        .filter_map(|f| f[eid].parse::<i64>().ok())
        .filter(|id| bases.contains_key(&base(*id)))
        .collect();

    let mut file = BufWriter::new(fs::File::create(Path::new(out_dir).join("shields.rs")).unwrap());
    for (name, map) in [("SHIELDS", &exact), ("SHIELD_BASES", &bases)] {
        let mut builder = phf_codegen::Map::new();
        for (id, value) in map {
            builder.entry(*id, value.clone());
        }
        writeln!(
            file,
            "pub static {name}: phf::Map<i64, ShieldInfo> = {};",
            builder.build()
        )
        .unwrap();
    }
    let mut set = phf_codegen::Set::new();
    for id in &named {
        set.entry(*id);
    }
    writeln!(
        file,
        "pub static SHIELD_ABILITY_NAMED_EFFECTS: phf::Set<i64> = {};",
        set.build()
    )
    .unwrap();

    let csv = read_game_data("standard_rating.csv");
    let mut ratings: Vec<(u16, f32)> = csv
        .lines()
        .skip(1)
        .filter_map(|line| {
            let (rating, value) = line.split_once(',')?;
            Some((rating.trim().parse().ok()?, value.trim().parse().ok()?))
        })
        .collect();
    ratings.sort_by_key(|&(rating, _)| rating);
    let rows: String = ratings.iter().map(|(r, v)| format!("({r}, {v:?}f32), ")).collect();
    writeln!(file, "pub static STANDARD_RATING: &[(u16, f32)] = &[{rows}];").unwrap();
}
