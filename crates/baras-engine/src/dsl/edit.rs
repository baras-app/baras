//! Changes to an area's bosses as the encounter editor saves them: the player's files get only what differs from the
//! files below

use std::path::{Path, PathBuf};

use toml::{Table, Value};

use super::items::{IDENTITY, bad_number, find_item, id_key, item_table, items_of, own_fields};
use super::player_file::{EditError, PlayerFile};
use super::{AreaConfig, AreaIndexEntry, BossEncounterDefinition, EncounterItem, EncounterItemKind, Layers};
use crate::patch;
use crate::timers::reset_cosmetic;

/// One area's files, to change the player's own
pub struct AreaEditor<'a> {
    area: &'a AreaIndexEntry,
    /// Where a new file for the player's changes goes
    own_dir: &'a Path,
}

fn boss<'b>(bosses: &'b [BossEncounterDefinition], id: &str) -> Option<&'b BossEncounterDefinition> {
    bosses.iter().find(|b| b.id == id)
}

/// What the player's preferences hold, not the definition
fn without_preferences(item: &mut EncounterItem, below: Option<&EncounterItem>) {
    match (item, below) {
        (EncounterItem::Timer(t), Some(EncounterItem::Timer(b))) => reset_cosmetic(t, b),
        (EncounterItem::Timer(t), _) => t.roles = Vec::new(),
        (EncounterItem::Phase(p), Some(EncounterItem::Phase(b))) => p.enabled = b.enabled,
        (EncounterItem::Counter(c), Some(EncounterItem::Counter(b))) => c.enabled = b.enabled,
        // The editor fills in an unset one
        (EncounterItem::Entity(e), Some(EncounterItem::Entity(b))) if e.is_kill_target() == b.is_kill_target() => {
            e.is_kill_target = b.is_kill_target;
        }
        _ => {}
    }
}

/// None when nothing differs
fn entry(boss_id: &str, item: &EncounterItem, below: Option<&EncounterItem>) -> Result<Option<Table>, EditError> {
    let mut item = item.clone();
    without_preferences(&mut item, below);
    if let Some(bad) = bad_number(boss_id, &item) {
        return Err(EditError::BadNumber(bad.into()));
    }
    let table = item_table(&item)?;
    let Some(below) = below else { return Ok(Some(table)) };
    let key = id_key(item.kind());
    let changes = patch::diff(&table, &item_table(below)?, key);
    let id = Table::from_iter([(key.to_string(), Value::from(item.id()))]);
    Ok((!changes.is_empty()).then(|| id.into_iter().chain(changes).collect()))
}

/// The boss's own fields that differ, and the names of all it could have
fn fields(
    changed: &BossEncounterDefinition,
    below: Option<&BossEncounterDefinition>,
) -> Result<(Table, Vec<String>), EditError> {
    let table = |boss: &BossEncounterDefinition| -> Result<Table, EditError> {
        let mut table = Table::try_from(own_fields(boss))?;
        table.retain(|key, _| !IDENTITY.contains(&key));
        Ok(table)
    };
    let changed = table(changed)?;
    let below = below.map(table).transpose()?.unwrap_or_default();
    let mut known: Vec<String> = changed.keys().chain(below.keys()).cloned().collect();
    known.extend(BOSS_FIELDS.iter().map(|key| key.to_string()));
    Ok((patch::diff(&changed, &below, "id"), known))
}

/// Those a boss leaves out when they hold nothing, so an old entry of the player's is cleared too
const BOSS_FIELDS: &[&str] = &[
    "enabled",
    "notes",
    "maps",
    "is_final_boss",
    "is_optional_boss",
    patch::RESET_KEY,
];

impl<'a> AreaEditor<'a> {
    pub fn new(area: &'a AreaIndexEntry, own_dir: &'a Path) -> Self {
        Self { area, own_dir }
    }

    /// Those the player's changes in `file` are laid on
    fn below(&self, file: &Path) -> Layers {
        Layers::read(self.area.all_files().take_while(|f| *f != file))
    }

    /// The highest of the player's files that has it, as that one counts
    fn file_with(&self, has: impl Fn(&PlayerFile) -> bool) -> Result<Option<PathBuf>, EditError> {
        for path in self.area.edits.iter().rev() {
            if has(&PlayerFile::open(path)?) {
                return Ok(Some(path.clone()));
            }
        }
        Ok(None)
    }

    /// Where something new goes: on top of everything, or into the file of an area only the player has
    fn new_items_file(&self) -> PathBuf {
        if let ([], Some(own)) = (self.area.files.as_slice(), self.area.edits.first()) {
            return own.clone();
        }
        let stem = |path: &Path| path.file_stem().and_then(|s| s.to_str()).unwrap_or("area").to_string();
        match self.area.edits.last() {
            Some(last) if stem(last).ends_with("_custom") => last.clone(),
            _ => self.own_dir.join(format!("{}_custom.toml", stem(self.area.path()))),
        }
    }

    fn save(&self, mut file: PlayerFile, below: &Layers) -> Result<(), EditError> {
        if file.is_empty() && !self.area.files.is_empty() {
            return file.delete();
        }
        let all;
        let area: Option<&AreaConfig> = match &below.area {
            Some(area) => Some(area),
            None => {
                all = Layers::read(self.area.all_files());
                all.area.as_ref()
            }
        };
        if let Some(area) = area {
            file.set_area(area)?;
        }
        file.save()
    }

    /// `before`: its id until now, for one that was renamed
    pub fn set_item(&self, boss_id: &str, item: &EncounterItem, before: Option<&str>) -> Result<(), EditError> {
        let kind = item.kind();
        let before = before.unwrap_or(item.id());
        let path = self
            .file_with(|f| f.has_item(boss_id, kind, before) || f.has_item(boss_id, kind, item.id()))?
            .unwrap_or_else(|| self.new_items_file());
        let below = self.below(&path);
        let below_item = |id| find_item(boss(&below.bosses, boss_id)?, kind, id);
        let entities = boss(&below.bosses, boss_id).map_or(&[][..], |b| &b.entities);
        if kind == EncounterItemKind::Entity && entities.iter().filter(|e| e.name == item.id()).count() > 1 {
            return Err(EditError::SameName(item.id().to_string()));
        }
        let entry = entry(boss_id, item, below_item(item.id()).as_ref())?;
        let mut file = PlayerFile::open(&path)?;
        // A change of one of ours that gets another name is a new one beside it
        let place = match below_item(before) {
            Some(_) => item.id(),
            None => before,
        };
        file.set_item(boss_id, kind, place, entry);
        if boss(&below.bosses, boss_id).is_some() {
            file.drop_bare(boss_id);
        }
        self.save(file, &below)
    }

    /// Takes the player's out of all their files: one of ours is as it came again. False when they have none
    pub fn remove_item(&self, boss_id: &str, kind: EncounterItemKind, id: &str) -> Result<bool, EditError> {
        let mut is_removed = false;
        for path in &self.area.edits {
            let mut file = PlayerFile::open(path)?;
            if !file.has_item(boss_id, kind, id) {
                continue;
            }
            is_removed = true;
            file.set_item(boss_id, kind, id, None);
            let below = self.below(path);
            if boss(&below.bosses, boss_id).is_some() {
                file.drop_bare(boss_id);
            }
            self.save(file, &below)?;
        }
        Ok(is_removed)
    }

    /// Its own fields, not its items
    pub fn change_boss(
        &self,
        boss_id: &str,
        change: impl FnOnce(&mut BossEncounterDefinition),
    ) -> Result<(), EditError> {
        let all = Layers::read(self.area.all_files());
        let mut changed = boss(&all.bosses, boss_id)
            .cloned()
            .ok_or_else(|| EditError::NoBoss(boss_id.to_string()))?;
        change(&mut changed);
        let path = self
            .file_with(|f| f.has_boss(boss_id))?
            .unwrap_or_else(|| self.new_items_file());
        let below = self.below(&path);
        let below_boss = boss(&below.bosses, boss_id);
        let (fields, known) = fields(&changed, below_boss)?;
        let mut file = PlayerFile::open(&path)?;
        file.set_boss_fields(boss_id, &known, fields);
        if below_boss.is_some() {
            file.drop_bare(boss_id);
        }
        self.save(file, &below)
    }

    pub fn add_boss(&self, new: &BossEncounterDefinition) -> Result<(), EditError> {
        let all = Layers::read(self.area.all_files());
        if boss(&all.bosses, &new.id).is_some() {
            return Err(EditError::BossExists(new.id.clone()));
        }
        self.add(std::slice::from_ref(new))
    }

    pub fn remove_boss(&self, boss_id: &str) -> Result<(), EditError> {
        if boss(&Layers::read(&self.area.files).bosses, boss_id).is_some() {
            return Err(EditError::BuiltInBoss);
        }
        let mut is_removed = false;
        for path in &self.area.edits {
            let mut file = PlayerFile::open(path)?;
            if file.has_boss(boss_id) {
                is_removed = true;
                file.remove_boss(boss_id);
                self.save(file, &self.below(path))?;
            }
        }
        match is_removed {
            true => Ok(()),
            false => Err(EditError::NoBoss(boss_id.to_string())),
        }
    }

    /// Lays bosses on top of all there is: what they hold replaces what has the same id
    pub fn add(&self, bosses: &[BossEncounterDefinition]) -> Result<(), EditError> {
        let path = self.new_items_file();
        let below = self.below(&path);
        let mut file = PlayerFile::open(&path)?;
        for new in bosses {
            let below_boss = boss(&below.bosses, &new.id);
            let (mut own, known) = fields(new, below_boss)?;
            if below_boss.is_none() && !file.has_boss(&new.id) {
                own = Table::from_iter([("name".to_string(), Value::from(new.name.clone()))])
                    .into_iter()
                    .chain(own)
                    .collect();
            }
            file.set_boss_fields(&new.id, &known, own);
            for item in items_of(new) {
                let below_item = below_boss.and_then(|b| find_item(b, item.kind(), item.id()));
                let entry = entry(&new.id, &item, below_item.as_ref())?;
                file.set_item(&new.id, item.kind(), item.id(), entry);
            }
            if below_boss.is_some() {
                file.drop_bare(&new.id);
            }
        }
        self.save(file, &below)
    }

    /// The player's own bosses and items, whole, as they are with all files read
    pub fn own_items(&self) -> Result<Vec<BossEncounterDefinition>, EditError> {
        let files = self
            .area
            .edits
            .iter()
            .map(|path| PlayerFile::open(path))
            .collect::<Result<Vec<_>, _>>()?;
        let mut bosses = Layers::read(self.area.all_files()).bosses;
        for boss in &mut bosses {
            let id = boss.id.clone();
            let is_own = |kind, item: &str| files.iter().any(|f| f.has_item(&id, kind, item));
            boss.entities.retain(|x| is_own(EncounterItemKind::Entity, &x.name));
            boss.phases.retain(|x| is_own(EncounterItemKind::Phase, &x.id));
            boss.counters.retain(|x| is_own(EncounterItemKind::Counter, &x.id));
            boss.timers.retain(|x| is_own(EncounterItemKind::Timer, &x.id));
            boss.challenges.retain(|x| is_own(EncounterItemKind::Challenge, &x.id));
            if !files.iter().any(|f| f.changes_boss(&id)) {
                *boss = BossEncounterDefinition {
                    id,
                    name: std::mem::take(&mut boss.name),
                    area_name: std::mem::take(&mut boss.area_name),
                    area_id: boss.area_id,
                    area_type: boss.area_type,
                    entities: std::mem::take(&mut boss.entities),
                    phases: std::mem::take(&mut boss.phases),
                    counters: std::mem::take(&mut boss.counters),
                    timers: std::mem::take(&mut boss.timers),
                    challenges: std::mem::take(&mut boss.challenges),
                    ..Default::default()
                };
            }
        }
        bosses.retain(|b| files.iter().any(|f| f.has_boss(&b.id)));
        Ok(bosses)
    }

    /// The file [`Self::add`] writes to
    pub fn import_file(&self) -> PathBuf {
        self.new_items_file()
    }
}

/// Lowercase ID from a display name: alphanumeric runs joined by single underscores
pub fn slugify(name: &str) -> String {
    name.to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '_' })
        .collect::<String>()
        .split('_')
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("_")
}

#[cfg(test)]
#[path = "edit_tests.rs"]
mod tests;
