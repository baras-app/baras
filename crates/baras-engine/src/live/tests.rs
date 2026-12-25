use std::time::{Duration, Instant};

use super::Live;
use crate::engine::{Encounters, Settings, Status};

const DXUN: i64 = 833571547775792;

const DEFINITIONS: &str = r#"
[area]
name = "Dxun"
area_id = 833571547775792

[[boss]]
id = "b"
name = "B"

[[boss.entities]]
name = "B"
ids = [111]
is_boss = true
"#;

const PLAYER: &str = "@Tester#689000000000001|(1.00,2.00,3.00,4.00)|(1000/1000)";

fn hit(time: &str) -> String {
    format!(
        "[{time}] [{PLAYER}] [B {{111}}:222000000001|(1.00,2.00,3.00,4.00)|(500/1000)] [Slash {{812105301229568}}] \
         [ApplyEffect {{836045448945477}}: Damage {{836045448945501}}] (100 energy {{836045448940874}}) <100>\r\n"
    )
}

#[test]
fn it_waits_for_the_folder_and_a_log_after_a_disconnect_goes_on_where_the_one_before_ended() {
    let game = tempfile::tempdir().unwrap();
    let folder = game.path().join("CombatLogs");
    let opened = Instant::now();
    let mut live = Live::follow(&folder)
        .with_encounters(Encounters::from_toml(DEFINITIONS).unwrap())
        .start_with(opened, |_, _| {})
        .unwrap();
    assert!(live.log().is_none());

    let mut passed = 0;
    let mut play = |live: &mut Live| {
        for _ in 0..6 {
            passed += 1;
            live.update_with(opened + Duration::from_secs(passed), |_, _| {})
                .unwrap();
        }
    };
    std::fs::create_dir(&folder).unwrap();
    let entry = format!(
        "[20:00:00.000] [{PLAYER}] [] [] [AreaEntered {{836045448953664}}: Dxun {{833571547775792}}] (he3000) \
         <v7.0.0b>\r\n[20:00:00.000] [{PLAYER}] [] [] [DisciplineChanged {{836045448953665}}: Assassin \
         {{16141163438392504574}}/Darkness {{2031339142381582}}]\r\n"
    );
    let first = folder.join("combat_2026-12-18_20_00_00_000000.txt");
    std::fs::write(first, entry + &hit("20:00:01.000")).unwrap();
    play(&mut live);
    assert_eq!(live.log_number(), 1);
    assert_eq!(live.engine().status(), Status::Ready { area_id: DXUN });

    let settings = Settings {
        alacrity_percent: 12.5,
        ..Settings::default()
    };
    live.set_settings(settings.clone());
    let second = folder.join("combat_2026-12-18_20_05_00_000000.txt");
    std::fs::write(second, hit("20:05:00.000")).unwrap();
    play(&mut live);
    assert_eq!(live.log_number(), 2);
    assert!(!live.is_catching_up());
    assert_eq!(live.engine().status(), Status::Ready { area_id: DXUN });
    assert!(live.engine().player().is_some_and(|player| player.discipline_id != 0));
    assert_eq!(live.engine().settings(), &settings);
}
