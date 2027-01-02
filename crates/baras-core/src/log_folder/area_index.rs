use baras_engine::game_data::{Difficulty, PvpAreaKind, Tier, pvp_area_kind};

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
        match Difficulty::of_log(self.difficulty_id, &self.difficulty_name) {
            Some(d) if d.group_size() != 4 => format!("{} {} {}", self.area_name, d.tier().short(), d.group_size()),
            _ if self.difficulty_name.is_empty() => self.area_name.clone(),
            _ => format!("{} {}", self.area_name, self.difficulty_name),
        }
    }

    /// Language-independent: "arena"/"warzone" for PvP maps, "fp" for 4-player, "nim"/"hm"/"sm" for 8/16.
    pub fn difficulty_tier(&self) -> Option<&'static str> {
        match pvp_area_kind(self.area_id) {
            Some(PvpAreaKind::Arena) => return Some("arena"),
            Some(PvpAreaKind::Warzone) => return Some("warzone"),
            None => {}
        }
        let difficulty = Difficulty::of_log(self.difficulty_id, &self.difficulty_name)?;
        Some(match difficulty.tier() {
            _ if difficulty.group_size() == 4 => "fp",
            Tier::Master => "nim",
            Tier::Veteran => "hm",
            Tier::Story => "sm",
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
