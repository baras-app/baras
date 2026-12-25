//! Changes to an area's bosses as the encounter editor saves them: the player's files get only what differs from the
//! files below

use std::path::{Path, PathBuf};

use toml::{Table, Value};

use super::items::{bad_number, find_item, id_key, is_identity, item_table, items_of, own_fields};
use super::loader::is_custom;
use super::player_file::{EditError, PlayerFile};
use super::{AreaIndexEntry, BossEncounterDefinition, EncounterItem, EncounterItemKind, Layers, Level};
use crate::patch::{self, RESET_KEY};
use crate::timers::reset_cosmetic;

/// One area's files, to change the player's own
pub struct AreaEditor<'a> {
    area: &'a AreaIndexEntry,
    /// Where a new file for the player's changes goes
    own_dir: &'a Path,
}

/// Where the colors, sounds and switches of our items are
#[derive(Clone, Copy, PartialEq)]
enum Looks {
    InPreferences,
    InFile,
}

fn boss<'b>(bosses: &'b [BossEncounterDefinition], id: &str) -> Option<&'b BossEncounterDefinition> {
    bosses.iter().find(|b| b.id == id)
}

/// Leaves out what the player's preferences hold for one of ours. `below` is the same item
fn without_preferences(item: &mut EncounterItem, below: Option<&EncounterItem>, is_ours: bool) {
    match (item, below) {
        (EncounterItem::Timer(t), Some(EncounterItem::Timer(b))) if is_ours => reset_cosmetic(t, b),
        (EncounterItem::Timer(t), Some(EncounterItem::Timer(b))) => t.roles = b.roles.clone(),
        (EncounterItem::Timer(t), _) => t.roles = Vec::new(),
        (EncounterItem::Phase(p), Some(EncounterItem::Phase(b))) if is_ours => p.enabled = b.enabled,
        (EncounterItem::Counter(c), Some(EncounterItem::Counter(b))) if is_ours => c.enabled = b.enabled,
        // The editor fills in an unset one
        (EncounterItem::Entity(e), Some(EncounterItem::Entity(b))) if e.is_kill_target() == b.is_kill_target() => {
            e.is_kill_target = b.is_kill_target;
        }
        _ => {}
    }
}

/// None when nothing differs
fn entry(
    boss_id: &str,
    item: &EncounterItem,
    below: Option<&EncounterItem>,
    is_ours: bool,
) -> Result<Option<Table>, EditError> {
    let mut item = item.clone();
    without_preferences(&mut item, below, is_ours);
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

/// The boss's own fields that are not as they are `now`, and what a file on top of `below` has to say about them
fn fields(
    changed: &BossEncounterDefinition,
    now: Option<&BossEncounterDefinition>,
    below: Option<&BossEncounterDefinition>,
) -> Result<(Vec<String>, Table), EditError> {
    let table = |boss: &BossEncounterDefinition| -> Result<Table, EditError> {
        let mut table = Table::try_from(own_fields(boss))?;
        table.retain(|key, _| !is_identity(key));
        Ok(table)
    };
    let changed = table(changed)?;
    let now = now.map(table).transpose()?.unwrap_or_default();
    let below = below.map(table).transpose()?.unwrap_or_default();
    let mut touched: Vec<String> = changed.keys().chain(now.keys()).cloned().collect();
    touched.retain(|key| changed.get(key) != now.get(key));
    touched.dedup();
    let mut fields = patch::diff(&changed, &below, "id");
    if let Some(Value::Array(reset)) = fields.get_mut(RESET_KEY) {
        reset.retain(|key| touched.iter().any(|t| key.as_str() == Some(t)));
    }
    fields.retain(|key, value| match key == RESET_KEY {
        true => value.as_array().is_some_and(|reset| !reset.is_empty()),
        false => touched.iter().any(|t| t == key),
    });
    Ok((touched, fields))
}

fn count_named(boss: Option<&BossEncounterDefinition>, name: &str) -> usize {
    boss.map_or(0, |b| b.entities.iter().filter(|e| e.name == name).count())
}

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

    /// Where something new goes. Files named `_custom` are read last, so it counts
    fn new_items_file(&self) -> PathBuf {
        match self.area.edits.last() {
            Some(last) if is_custom(last) || self.area.files.is_empty() => last.clone(),
            _ => {
                let stem = self.area.path().file_stem().and_then(|s| s.to_str()).unwrap_or("area");
                self.own_dir.join(format!("{stem}_custom.toml"))
            }
        }
    }

    fn save(&self, mut file: PlayerFile, below: &Layers) -> Result<(), EditError> {
        if file.is_empty() && !self.area.files.is_empty() {
            return file.delete();
        }
        match &below.area {
            Some(area) => file.set_area(area)?,
            None => {
                if let Some(area) = Layers::read(self.area.all_files()).area {
                    file.set_area(&area)?;
                }
            }
        }
        file.save()
    }

    /// Its entry in `path` is not used, so the editor showed the item without it
    fn refuse_broken(&self, path: &Path, boss_id: &str, item: &EncounterItem) -> Result<(), EditError> {
        let mut layers = self.below(path);
        layers.problems.clear();
        layers.add_file(path);
        let name = format!("{boss_id} {} {}", item.kind(), item.id());
        let problem = layers
            .problems
            .into_iter()
            .find(|p| p.level == Level::Error && p.code != "duplicate-id" && p.item == name);
        problem.map_or(Ok(()), |problem| {
            Err(EditError::BrokenEntry {
                path: path.to_path_buf(),
                line: problem.line.unwrap_or_default(),
                id: item.id().to_string(),
                reason: problem.message,
            })
        })
    }

    /// `before`: its id until now, for one that was renamed
    pub fn set_item(&self, boss_id: &str, item: &EncounterItem, before: Option<&str>) -> Result<(), EditError> {
        let kind = item.kind();
        let before = before.unwrap_or(item.id());
        let all = Layers::read(self.area.all_files());
        let now_boss = boss(&all.bosses, boss_id);
        let now = now_boss.and_then(|b| find_item(b, kind, before));
        if before != item.id() && now_boss.is_some_and(|b| find_item(b, kind, item.id()).is_some()) {
            return Err(EditError::ItemExists(item.id().to_string()));
        }
        let ours = Layers::read(&self.area.files);
        let is_ours = boss(&ours.bosses, boss_id).is_some_and(|b| find_item(b, kind, before).is_some());
        if before == item.id()
            && let Some(now) = &now
            && entry(boss_id, item, Some(now), is_ours)?.is_none()
        {
            return Ok(());
        }
        if kind == EncounterItemKind::Entity && count_named(now_boss, before) > 1 {
            return Err(EditError::SameName(before.to_string()));
        }
        let path = self
            .file_with(|f| f.has_item(boss_id, kind, before) || f.has_item(boss_id, kind, item.id()))?
            .unwrap_or_else(|| self.new_items_file());
        let mut file = PlayerFile::open(&path)?;
        self.refuse_broken(&path, boss_id, item)?;
        let below = self.below(&path);
        let below_boss = boss(&below.bosses, boss_id);
        let below_item = |id| find_item(below_boss?, kind, id);
        let entry = entry(boss_id, item, below_item(item.id()).as_ref(), is_ours)?;
        // A change of one of ours that gets another name is a new one beside it
        let place = match below_item(before) {
            Some(_) => item.id(),
            None => before,
        };
        file.set_item(boss_id, kind, place, entry);
        if below_boss.is_some() {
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
        let now = boss(&all.bosses, boss_id).ok_or_else(|| EditError::NoBoss(boss_id.to_string()))?;
        let mut changed = now.clone();
        change(&mut changed);
        let path = self
            .file_with(|f| f.has_boss(boss_id))?
            .unwrap_or_else(|| self.new_items_file());
        let below = self.below(&path);
        let below_boss = boss(&below.bosses, boss_id);
        let (touched, fields) = fields(&changed, Some(now), below_boss)?;
        if touched.is_empty() {
            return Ok(());
        }
        let mut file = PlayerFile::open(&path)?;
        file.set_boss_fields(boss_id, &touched, fields);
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
        self.lay(&mut file, &below, bosses, Looks::InPreferences)?;
        self.save(file, &below)
    }

    /// A file for somebody else, that makes what comes with the definitions into `bosses`
    pub fn share(&self, bosses: &[BossEncounterDefinition]) -> Result<Option<String>, EditError> {
        let below = Layers::read(&self.area.files);
        let mut file = PlayerFile::new(PathBuf::new());
        self.lay(&mut file, &below, bosses, Looks::InFile)?;
        if file.is_empty() {
            return Ok(None);
        }
        if let Some(area) = Layers::read(self.area.all_files()).area {
            file.set_area(&area)?;
        }
        Ok(Some(file.text()?))
    }

    fn lay(
        &self,
        file: &mut PlayerFile,
        below: &Layers,
        bosses: &[BossEncounterDefinition],
        looks: Looks,
    ) -> Result<(), EditError> {
        let ours = Layers::read(&self.area.files);
        let mut now = below.clone();
        if looks == Looks::InPreferences {
            now = Layers::read(self.area.all_files());
        }
        for new in bosses {
            let below_boss = boss(&below.bosses, &new.id);
            let is_new = below_boss.is_none() && !file.has_boss(&new.id);
            let (touched, mut own) = fields(new, boss(&now.bosses, &new.id), below_boss)?;
            if is_new {
                own = Table::from_iter([("name".to_string(), Value::from(new.name.clone()))])
                    .into_iter()
                    .chain(own)
                    .collect();
            }
            file.set_boss_fields(&new.id, &touched, own);
            for item in items_of(new) {
                let (kind, id) = (item.kind(), item.id());
                if kind == EncounterItemKind::Entity && count_named(Some(new), id) > 1 {
                    let same = |b: Option<&BossEncounterDefinition>| -> Vec<_> {
                        let entities = b.into_iter().flat_map(|b| &b.entities);
                        entities.filter(|e| e.name == id).cloned().collect()
                    };
                    match is_new {
                        true => file.push_item(&new.id, kind, item_table(&item)?),
                        false if same(Some(new)) == same(boss(&now.bosses, &new.id)) => {}
                        false => return Err(EditError::SameName(id.to_string())),
                    }
                    continue;
                }
                let is_ours = looks == Looks::InPreferences
                    && boss(&ours.bosses, &new.id).is_some_and(|b| find_item(b, kind, id).is_some());
                let below_item = below_boss.and_then(|b| find_item(b, kind, id));
                let entry = entry(&new.id, &item, below_item.as_ref(), is_ours)?;
                file.set_item(&new.id, kind, id, entry);
            }
            if below_boss.is_some() {
                file.drop_bare(&new.id);
            }
        }
        Ok(())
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
