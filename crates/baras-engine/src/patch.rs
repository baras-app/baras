//! A player's entry on top of the bundled one with its id: only the top-level keys that differ (each replaces the
//! bundled value whole), plus `reset = [..]` for bundled keys the player cleared

use toml::{Table, Value};

pub(crate) const RESET_KEY: &str = "reset";

/// Tables diffed one level down (cleared sub-keys reset as `key.sub`), so the
/// `audio.enabled` toggle does not pin the bundled sound, offset and countdown
const NESTED_KEYS: &[&str] = &["audio"];

/// What `changed` has that `base` has not, without `id_key`. Empty when nothing differs
pub(crate) fn diff(changed: &Table, base: &Table, id_key: &str) -> Table {
    let (mut out, mut reset) = (Table::new(), Vec::new());
    diff_table(changed, base, "", id_key, &mut out, &mut reset);
    if !reset.is_empty() {
        out.insert(RESET_KEY.into(), Value::Array(reset));
    }
    out
}

fn diff_table(changed: &Table, base: &Table, prefix: &str, id_key: &str, out: &mut Table, reset: &mut Vec<Value>) {
    for (k, v) in changed.iter().filter(|(k, _)| *k != id_key) {
        match (v, base.get(k)) {
            (Value::Table(sub), Some(Value::Table(base_sub)))
                if prefix.is_empty() && NESTED_KEYS.contains(&k.as_str()) =>
            {
                let mut sub_out = Table::new();
                diff_table(sub, base_sub, k, id_key, &mut sub_out, reset);
                if !sub_out.is_empty() {
                    out.insert(k.clone(), Value::Table(sub_out));
                }
            }
            (v, b) if b != Some(v) => {
                out.insert(k.clone(), v.clone());
            }
            _ => {}
        }
    }
    let path = |k: &str| match prefix {
        "" => k.to_string(),
        p => format!("{p}.{k}"),
    };
    reset.extend(
        base.keys()
            .filter(|k| !changed.contains_key(*k))
            .map(|k| Value::String(path(k))),
    );
}

pub(crate) fn merge(entry: &Table, mut base: Table) -> Table {
    for key in entry
        .get(RESET_KEY)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
    {
        match key.split_once('.') {
            Some((k, sub)) => {
                if let Some(Value::Table(t)) = base.get_mut(k) {
                    t.remove(sub);
                }
            }
            None => {
                base.remove(key);
            }
        }
    }
    for (k, v) in entry.iter().filter(|(k, _)| *k != RESET_KEY) {
        match (base.get_mut(k), v) {
            (Some(Value::Table(old)), Value::Table(new)) if NESTED_KEYS.contains(&k.as_str()) => {
                old.extend(new.clone());
            }
            _ => {
                base.insert(k.clone(), v.clone());
            }
        }
    }
    base
}
