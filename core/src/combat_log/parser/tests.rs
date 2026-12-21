use super::*;
use crate::context::resolve;
use chrono::NaiveDateTime;

fn test_parser() -> LogParser {
    let date = NaiveDateTime::parse_from_str("2024-01-01 00:00:00", "%Y-%m-%d %H:%M:%S").unwrap();
    LogParser::new(date)
}

#[test]
fn test_anchor_date_across_midnight() {
    let at = |file: &str, first: &str| {
        let file = NaiveDateTime::parse_from_str(file, "%Y-%m-%d %H:%M:%S").unwrap();
        let first = NaiveTime::parse_from_str(first, "%H:%M:%S").unwrap();
        LogParser::new(file).anchor_at(first).to_string()
    };
    assert_eq!(at("2026-12-12 18:45:08", "18:45:35"), "2026-12-12 18:45:35");
    // First line written before midnight, file named after it
    assert_eq!(at("2026-12-13 00:00:05", "23:59:58"), "2026-12-12 23:59:58");
    // Filename clock an hour behind the lines, just before midnight
    assert_eq!(at("2026-12-12 23:02:04", "00:02:20"), "2026-12-13 00:02:20");
}

#[test]
fn test_parse_entity_npc() {
    let parser = test_parser();
    let input = "Dread Master Bestia {3273941900591104}:5320000112163|(137.28,-120.98,-8.85,81.28)|(0/19129210)";
    let result = parser.parse_entity(input);
    assert!(result.is_some());

    let entity = result.unwrap();

    assert_eq!(resolve(entity.name), "Dread Master Bestia");
    assert_eq!(entity.class_id, 3273941900591104);
    assert_eq!(entity.log_id, 5320000112163);
    assert_eq!(entity.entity_type, EntityType::Npc);
    assert_eq!(entity.health, (0, 19129210));

    let pos = entity.position.unwrap();
    assert_eq!(pos.x, 137.28);
    assert_eq!(pos.y, -120.98);
    assert_eq!(pos.z, -8.85);
    assert_eq!(pos.facing, 81.28);
}

#[test]
fn test_parse_entity_player() {
    let parser = test_parser();
    let input = "@Galen Ayder#690129185314118|(-4700.43,-4750.48,710.03,-0.71)|(1/414851)";
    let result = parser.parse_entity(input);
    assert!(result.is_some());

    let entity = result.unwrap();

    assert_eq!(resolve(entity.name), "Galen Ayder");
    assert_eq!(entity.class_id, 0);
    assert_eq!(entity.log_id, 690129185314118);
    assert_eq!(entity.entity_type, EntityType::Player);
    assert_eq!(entity.health, (1, 414851));

    let pos = entity.position.unwrap();
    assert_eq!(pos.x, -4700.43);
    assert_eq!(pos.y, -4750.48);
    assert_eq!(pos.z, 710.03);
    assert_eq!(pos.facing, -0.71);
}

#[test]
fn test_parse_entity_companion() {
    let parser = test_parser();
    let input = "@Jerran Zeva#689501114780828/Raina Temple {493328533553152}:87481369009487|(4749.87,4694.53,710.05,0.00)|(288866/288866)";
    let result = parser.parse_entity(input);
    assert!(result.is_some());

    let entity = result.unwrap();
    assert_eq!(resolve(entity.name), "Raina Temple");
    assert_eq!(entity.class_id, 493328533553152);
    assert_eq!(entity.log_id, 87481369009487);
    assert_eq!(entity.entity_type, EntityType::Companion);
    assert_eq!(entity.health, (288866, 288866));
}

#[test]
fn test_parse_entity_self_reference() {
    let parser = test_parser();
    let input = "=";
    let result = parser.parse_entity(input);
    assert!(result.is_some());

    let entity = result.unwrap();
    assert_eq!(entity.entity_type, EntityType::SelfReference);
}

#[test]
fn test_parse_entity_empty() {
    let parser = test_parser();
    let input = "";
    let result = parser.parse_entity(input);
    assert!(result.is_some());

    let entity = result.unwrap();

    assert_eq!(entity.entity_type, EntityType::Empty);
    assert!(entity.position.is_none());
}

#[test]
// The fixture line literally says 3.14; it is a facing value, not pi
#[allow(clippy::approx_constant)]
fn test_parse_position_whole_and_zero() {
    let entity = test_parser()
        .parse_entity("Training Dummy {123}:456|(0.00,4694.53,-8.00,3.14)|(100/100)")
        .unwrap();
    let pos = entity.position.unwrap();
    assert_eq!(pos.x, 0.0);
    assert_eq!(pos.y, 4694.53);
    assert_eq!(pos.z, -8.0);
    assert_eq!(pos.facing, 3.14);
}

#[test]
fn test_parse_position_malformed_is_none() {
    let parser = test_parser();
    let entity = parser
        .parse_entity("Training Dummy {123}:456|(1.00,2.00,3.00)|(100/100)")
        .unwrap();
    assert!(entity.position.is_none());
    let entity = parser
        .parse_entity("Training Dummy {123}:456|(a,b,c,d)|(100/100)")
        .unwrap();
    assert!(entity.position.is_none());
}

#[test]
fn test_parse_charges_one() {
    let input = "(1 charges {836045448953667})";
    let result = LogParser::parse_charges(input);
    assert!(result.is_some());
    let details = result.unwrap();
    assert_eq!(details.charges, 1);
}

#[test]
fn test_parse_charges_ten() {
    let input = "(10 charges {836045448953667})";
    let result = LogParser::parse_charges(input);
    assert!(result.is_some());

    let details = result.unwrap();
    assert_eq!(details.charges, 10);
}

#[test]
fn test_parse_details_damage_basic() {
    let input = " (5765 energy {836045448940874}) <5765.0>";
    let result = LogParser::parse_details(input, effect_id::DAMAGE, effect_type_id::APPLYEFFECT);
    assert!(result.is_some());

    let details = result.unwrap();
    assert_eq!(details.dmg_amount, 5765);
    assert_eq!(details.dmg_effective, 5765);
    assert_eq!(resolve(details.dmg_type), "energy");
    assert_eq!(details.dmg_type_id, 836045448940874);
    assert_eq!(details.threat, 5765.0);
    assert!(!details.is_crit);
    assert!(!details.is_reflect);
}

#[test]
fn test_parse_details_damage_crit() {
    let input = " (7500* energy {836045448940874}) <7500.0>";
    let result = LogParser::parse_details(input, effect_id::DAMAGE, effect_type_id::APPLYEFFECT);
    assert!(result.is_some());

    let details = result.unwrap();
    assert_eq!(details.dmg_amount, 7500);
    assert_eq!(details.dmg_effective, 7500);
    assert!(details.is_crit);
}

#[test]
fn test_parse_details_damage_with_effective() {
    let input = " (5000 ~3500 kinetic {836045448940873}) <3500.0>";
    let result = LogParser::parse_details(input, effect_id::DAMAGE, effect_type_id::APPLYEFFECT);
    assert!(result.is_some());

    let details = result.unwrap();
    assert_eq!(details.dmg_amount, 5000);
    assert_eq!(details.dmg_effective, 3500);
    assert_eq!(resolve(details.dmg_type), "kinetic");
}

#[test]
fn test_parse_details_damage_with_absorbed() {
    let input = " (5000 ~3000 kinetic {836045448940873} (2000 absorbed {836045448945511})) <5000.0>";
    let result = LogParser::parse_details(input, effect_id::DAMAGE, effect_type_id::APPLYEFFECT);
    assert!(result.is_some());

    let details = result.unwrap();
    assert_eq!(details.dmg_amount, 5000);
    assert_eq!(resolve(details.dmg_type), "kinetic");
    assert_eq!(details.dmg_effective, 3000);
    assert_eq!(details.dmg_absorbed, 2000);
}

#[test]
fn test_parse_details_absorbed_without_damage_type() {
    let input = "(61782 ~46336  (15445 absorbed {836045448945511})) <61782.0>";
    let details = LogParser::parse_details(input, effect_id::DAMAGE, effect_type_id::APPLYEFFECT).unwrap();

    assert_eq!(resolve(details.dmg_type), "");
    assert_eq!(details.dmg_type_id, 0);
    assert_eq!(details.dmg_amount, 61782);
    assert_eq!(details.dmg_effective, 46336);
    assert_eq!(details.dmg_absorbed, 15445);
}

#[test]
fn test_parse_details_damage_miss() {
    let input = " (0 -miss {836045448945502}) <15000.0>";
    let result = LogParser::parse_details(input, effect_id::DAMAGE, effect_type_id::APPLYEFFECT);
    assert!(result.is_some());

    let details = result.unwrap();
    assert_eq!(details.dmg_amount, 0);
    assert_eq!(resolve(details.dmg_type), "");
    assert_eq!(details.defense_type_id, defense_type::MISS);
}

#[test]
fn test_parse_dmage_shielded() {
    let input = "(2583* energy {836045448940874} -shield {836045448945509} (1150 absorbed {836045448945511})) <2583.0>";
    let result = LogParser::parse_details(input, effect_id::DAMAGE, effect_type_id::APPLYEFFECT);
    assert!(result.is_some());

    let details = result.unwrap();
    assert_eq!(resolve(details.dmg_type), "energy");
    assert_eq!(details.dmg_absorbed, 1150);
    assert_eq!(details.defense_type_id, defense_type::SHIELD);
    assert_eq!(details.dmg_effective, 2583)
}

#[test]
fn test_parse_damage_after_death() {
    let input = "(41422 ~0 energy {836045448940874} -)";
    let result = LogParser::parse_details(input, effect_id::DAMAGE, effect_type_id::APPLYEFFECT);

    assert!(result.is_some());

    let details = result.unwrap();
    assert_eq!(details.defense_type_id, 0);
    assert_eq!(details.dmg_effective, 0);
    assert_eq!(resolve(details.dmg_type), "energy");
}

#[test]
fn test_parse_details_damage_reflect() {
    let input = "(116010 kinetic {836045448940873}(reflected {836045448953649}))";
    let result = LogParser::parse_details(input, effect_id::DAMAGE, effect_type_id::APPLYEFFECT);
    let details = result.unwrap();

    assert!(details.is_reflect);
    assert_eq!(details.dmg_effective, 116010);
    assert_eq!(resolve(details.dmg_type), "kinetic");
}

#[test]
fn test_parse_details_damage_reflect_nullified() {
    let input = " (0 -) <1500.0>";
    let result = LogParser::parse_details(input, effect_id::DAMAGE, effect_type_id::APPLYEFFECT);
    assert!(result.is_some());

    let details = result.unwrap();
    assert_eq!(details.dmg_amount, 0);
    assert!(details.is_reflect);
    assert_eq!(details.threat, 1500.0)
}

#[test]
fn test_parse_details_heal_basic() {
    let input = " (3500) <1750>";
    let result = LogParser::parse_details(input, effect_id::HEAL, effect_type_id::APPLYEFFECT);
    assert!(result.is_some());

    let details = result.unwrap();
    assert_eq!(details.heal_amount, 3500);
    assert_eq!(details.heal_effective, 3500);
    assert_eq!(details.threat, 1750.0);
    assert!(!details.is_crit);
}

#[test]
fn test_parse_details_heal_crit() {
    let input = " (5000*) <2500>";
    let result = LogParser::parse_details(input, effect_id::HEAL, effect_type_id::APPLYEFFECT);
    assert!(result.is_some());

    let details = result.unwrap();
    assert_eq!(details.heal_amount, 5000);
    assert!(details.is_crit);
}

#[test]
fn test_parse_details_heal_with_effective() {
    let input = " (4000 ~2000) <1000>";
    let result = LogParser::parse_details(input, effect_id::HEAL, effect_type_id::APPLYEFFECT);
    assert!(result.is_some());

    let details = result.unwrap();
    assert_eq!(details.heal_amount, 4000);
    assert_eq!(details.heal_effective, 2000);
    assert_eq!(details.threat, 1000.0);
}

#[test]
fn test_parse_details_modify_charges() {
    let input = " (3 charges {836045448953667})";
    let result = LogParser::parse_details(input, effect_id::ABILITYACTIVATE, effect_type_id::MODIFYCHARGES);
    assert!(result.is_some());

    let details = result.unwrap();
    assert_eq!(details.charges, 3);
    assert_eq!(details.ability_id, 836045448953667);
}

#[test]
fn test_parse_details_apply_effect_with_charges() {
    let input = " (5 charges {836045448953667})";
    let result = LogParser::parse_details(input, effect_id::ABILITYACTIVATE, effect_type_id::APPLYEFFECT);
    assert!(result.is_some());

    let details = result.unwrap();
    assert_eq!(details.charges, 5);
}

#[test]
fn test_parse_details_default() {
    let input = "";
    let result = LogParser::parse_details(input, effect_id::ABILITYACTIVATE, effect_type_id::DISCIPLINECHANGED);
    assert!(result.is_some());

    let details = result.unwrap();
    assert_eq!(details.dmg_amount, 0);
    assert_eq!(details.heal_amount, 0);
    assert_eq!(details.charges, 0);
}

#[test]
fn test_parse_discipline_item_rating() {
    let parser = test_parser();
    let line = "[12:19:57.944] [@Krysa Zava#689498893368775|(-1719.83,195.10,-179.99,-39.48)|(703476/953411)] [] [] [DisciplineChanged {836045448953665}: Assassin {16141163438392504574}/Darkness {2031339142381582}] (343)";
    let event = parser.parse_line(1, line).expect("discipline line should parse");
    assert_eq!(event.effect.type_id, effect_type_id::DISCIPLINECHANGED);
    assert_eq!(event.effect.discipline_id, 2031339142381582);
    assert_eq!(event.details.resource_amount, 343.0);

    // Pre-8.0 lines carry no item rating
    let old = "[17:30:51.971] [@Krysa Zava#689498893368775|(286.83,788.82,-0.51,14.17)|(465630/465630)] [] [] [DisciplineChanged {836045448953665}: Assassin {16141163438392504574}/Darkness {2031339142381582}]";
    let event = parser.parse_line(1, old).expect("old discipline line should parse");
    assert_eq!(event.effect.discipline_id, 2031339142381582);
    assert_eq!(event.details.resource_amount, 0.0);
}

#[test]
fn test_parse_average_durability() {
    let parser = test_parser();
    let line = "[12:19:57.944] [@Krysa Zava#689498893368775|(-1719.83,195.10,-179.99,-39.48)|(703476/953411)] [] [] [Average durability] (0.788888931274)";
    let event = parser.parse_line(1, line).expect("durability line should parse");
    assert_eq!(event.effect.type_id, effect_type_id::AVERAGE_DURABILITY);
    assert!((event.details.resource_amount - 0.788_888_9).abs() < 1e-6);
}

#[test]
fn test_parse_spend_amount() {
    let parser = test_parser();
    let line = "[14:46:11.444] [@Wolfilla#690062569980503|(472.82,2438.79,301.46,-4.31)|(442134/442134)] [=] [] [Spend {836045448945473}: Force {836045448938502}] (44.0)";
    let event = parser.parse_line(1, line).expect("spend line should parse");
    assert_eq!(event.effect.type_id, effect_type_id::SPEND);
    assert_eq!(event.details.resource_amount, 44.0);
}

#[test]
fn test_parse_restore_amount() {
    let parser = test_parser();
    let line = "[20:28:15.936] [@Sirissca#689959170838727|(247.69,-649.66,34.00,-8.35)|(443782/443782)] [=] [] [Restore {836045448945476}: energy {836045448938503}] (2.0)";
    let event = parser.parse_line(1, line).expect("restore line should parse");
    assert_eq!(event.effect.type_id, effect_type_id::RESTORE);
    assert_eq!(event.details.resource_amount, 2.0);
}

#[test]
fn test_parse_bracketed_effect_name() {
    let parser = test_parser();
    let line = "[23:35:51.353] [Pirate Cannoneer {3429844918468608}:1175000005252|(1361.20,187.92,356.51,30.49)|(0/403023)] [@Pretzel Man#690142277152030|(1356.93,198.26,356.49,-22.32)|(443782/443782)] [Concussive Round {3497868610502656}] [ApplyEffect {836045448945477}: Asleep [Any] {3497868610502926}]";
    let event = parser.parse_line(1, line).expect("bracketed effect name should parse");
    assert_eq!(event.effect.effect_id, 3497868610502926);
    assert_eq!(resolve(event.effect.effect_name), "Asleep [Any]");
    assert_eq!(event.action.action_id, 3497868610502656);
}
