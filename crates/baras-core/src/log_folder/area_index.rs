use baras_engine::game_data::{Difficulty, PvpAreaKind, pvp_area_kind};

#[derive(Debug, Clone)]
pub struct FileAreaEntry {
    pub area_id: i64,
    pub area_name: String,
    pub difficulty_id: i64,
    pub difficulty_name: String,
}

impl FileAreaEntry {
    /// Shorthand for 8/16 player content: "8 Player Master" -> "Dread Palace NiM 8"; 4-player kept as-is.
    pub fn display_name(&self) -> String {
        if let Some(diff) = Difficulty::from_difficulty_id(self.difficulty_id) {
            let size = diff.group_size();
            if size == 8 || size == 16 {
                let short = match diff.config_key() {
                    "master" => "NiM",
                    "veteran" => "HM",
                    _ => "SM",
                };
                return format!("{} {} {}", self.area_name, short, size);
            }
        }

        if self.difficulty_name.is_empty() {
            return self.area_name.clone();
        }

        let parts: Vec<&str> = self.difficulty_name.split_whitespace().collect();

        if parts.len() >= 3
            && parts[1].eq_ignore_ascii_case("Player")
            && let Ok(player_count) = parts[0].parse::<u8>()
        {
            let difficulty_word = parts[2..].join(" ");

            if player_count == 8 || player_count == 16 {
                let short = match difficulty_word.to_lowercase().as_str() {
                    "master" => "NiM",
                    "veteran" => "HM",
                    "story" => "SM",
                    _ => return format!("{} {}", self.area_name, self.difficulty_name),
                };
                return format!("{} {} {}", self.area_name, short, player_count);
            }
        }

        format!("{} {}", self.area_name, self.difficulty_name)
    }

    /// Language-independent: "arena"/"warzone" for PvP maps, "fp" for 4-player, "nim"/"hm"/"sm" for 8/16.
    pub fn difficulty_tier(&self) -> Option<&'static str> {
        match pvp_area_kind(self.area_id) {
            Some(PvpAreaKind::Arena) => return Some("arena"),
            Some(PvpAreaKind::Warzone) => return Some("warzone"),
            None => {}
        }
        let diff = Difficulty::from_difficulty_id(self.difficulty_id)?;
        Some(if diff.group_size() == 4 {
            "fp"
        } else {
            match diff.config_key() {
                "master" => "nim",
                "veteran" => "hm",
                _ => "sm",
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_difficulty_tier() {
        let mut entry = FileAreaEntry {
            area_id: 1,
            area_name: "Dxun".to_string(),
            difficulty_id: baras_engine::game_data::difficulty_id::VETERAN_16,
            difficulty_name: String::new(),
        };
        assert_eq!(entry.difficulty_tier(), Some("hm"));

        entry.difficulty_id = baras_engine::game_data::difficulty_id::STORY_8;
        assert_eq!(entry.difficulty_tier(), Some("sm"));

        entry.difficulty_id = baras_engine::game_data::difficulty_id::MASTER_4;
        assert_eq!(entry.difficulty_tier(), Some("fp"));

        entry.difficulty_id = 0;
        assert_eq!(entry.difficulty_tier(), None);
    }

    #[test]
    fn test_display_name() {
        let nim_16 = FileAreaEntry {
            area_id: 1,
            area_name: "Dxun".to_string(),
            difficulty_id: 2,
            difficulty_name: "16 Player Master".to_string(),
        };
        assert_eq!(nim_16.display_name(), "Dxun NiM 16");

        let hm_8 = FileAreaEntry {
            area_id: 1,
            area_name: "The Ravagers".to_string(),
            difficulty_id: 2,
            difficulty_name: "8 Player Veteran".to_string(),
        };
        assert_eq!(hm_8.display_name(), "The Ravagers HM 8");

        let sm_16 = FileAreaEntry {
            area_id: 1,
            area_name: "Eternity Vault".to_string(),
            difficulty_id: 2,
            difficulty_name: "16 Player Story".to_string(),
        };
        assert_eq!(sm_16.display_name(), "Eternity Vault SM 16");

        let fp_4 = FileAreaEntry {
            area_id: 1,
            area_name: "Hammer Station".to_string(),
            difficulty_id: 2,
            difficulty_name: "4 Player Veteran".to_string(),
        };
        assert_eq!(fp_4.display_name(), "Hammer Station 4 Player Veteran");

        let without_diff = FileAreaEntry {
            area_id: 1,
            area_name: "Imperial Fleet".to_string(),
            difficulty_id: 0,
            difficulty_name: String::new(),
        };
        assert_eq!(without_diff.display_name(), "Imperial Fleet");
    }
}
