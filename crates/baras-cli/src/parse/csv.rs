use std::collections::HashMap;
use std::io::{self, BufWriter, Write};
use std::path::Path;

use crate::output::FightReport;
use arrow::array::{Array, ArrayRef, AsArray, ListArray};
use arrow::datatypes::{DataType, Int64Type};
use arrow::error::ArrowError;
use arrow::util::display::{ArrayFormatter, FormatOptions};
use baras_analysis::storage::FinishedPull;
use baras_engine::atomic_write::write_atomic_with;
use serde::Serialize;
use serde_json::value::RawValue;

/// Of FightReport. Its players have a file of their own.
const FIGHT_COLUMNS: [&str; 20] = [
    "name",
    "kind",
    "boss_id",
    "boss_name",
    "difficulty_id",
    "difficulty",
    "area_id",
    "area_name",
    "server",
    "start",
    "end",
    "duration_ms",
    "result",
    "partial",
    "deaths",
    "phases",
    "furthest_phase",
    "bosses",
    "counters",
    "challenges",
];

/// Of PlayerReport
const PLAYER_COLUMNS: [&str; 22] = [
    "id",
    "name",
    "discipline",
    "class",
    "role",
    "item_rating",
    "team",
    "damage",
    "damage_effective",
    "damage_boss",
    "healing",
    "healing_effective",
    "shielding",
    "healing_received",
    "healing_received_effective",
    "damage_taken",
    "damage_taken_effective",
    "threat",
    "interrupts",
    "actions_per_minute",
    "damage_crit_pct",
    "healing_crit_pct",
];

// ═══════════════════════════════════════════════════════════════════════════
// Fights and players
// ═══════════════════════════════════════════════════════════════════════════

/// `events` has the events file of each fight, by its encounter_id
pub fn fights(fights: &[FightReport], events: &HashMap<u64, String>) -> io::Result<Vec<u8>> {
    let mut out = Vec::new();
    write_row(
        &mut out,
        ["encounter_id", "events_file"].into_iter().chain(FIGHT_COLUMNS),
    )?;
    for fight in fights {
        let id = fight.encounter_id.to_string();
        let file = events.get(&fight.encounter_id).map_or("", String::as_str);
        let cells = cells(fight, &FIGHT_COLUMNS)?;
        write_row(
            &mut out,
            [id.as_str(), file].into_iter().chain(cells.iter().map(String::as_str)),
        )?;
    }
    Ok(out)
}

pub fn players(fights: &[FightReport]) -> io::Result<Vec<u8>> {
    let mut out = Vec::new();
    write_row(&mut out, std::iter::once("encounter_id").chain(PLAYER_COLUMNS))?;
    for fight in fights {
        let id = fight.encounter_id.to_string();
        for player in &fight.players {
            let cells = cells(player, &PLAYER_COLUMNS)?;
            write_row(
                &mut out,
                std::iter::once(id.as_str()).chain(cells.iter().map(String::as_str)),
            )?;
        }
    }
    Ok(out)
}

/// The values as summary.json writes them: a text without its quotes, nothing for null, JSON for the rest
fn cells<T: Serialize>(report: &T, columns: &[&str]) -> io::Result<Vec<String>> {
    let json = serde_json::to_string(report)?;
    let fields: HashMap<&str, &RawValue> = serde_json::from_str(&json)?;
    columns
        .iter()
        .map(|column| match fields.get(column).map_or("null", |value| value.get()) {
            "null" => Ok(String::new()),
            text if text.starts_with('"') => Ok(serde_json::from_str(text)?),
            other => Ok(other.to_owned()),
        })
        .collect()
}

// ═══════════════════════════════════════════════════════════════════════════
// Events
// ═══════════════════════════════════════════════════════════════════════════

enum Column<'a> {
    Plain(ArrayFormatter<'a>),
    Lists(&'a ListArray),
}

/// The rows and columns of the pull's Parquet file
pub fn write_events(pull: &FinishedPull, path: &Path) -> io::Result<()> {
    write_atomic_with(path, |file| write_rows(pull, BufWriter::new(file)))
}

fn write_rows(pull: &FinishedPull, mut out: impl Write) -> io::Result<()> {
    let options = FormatOptions::new().with_timestamp_format(Some("%Y-%m-%dT%H:%M:%S%.3f"));
    if let Some(batch) = pull.batches.first() {
        write_row(
            &mut out,
            batch.schema().fields().iter().map(|field| field.name().as_str()),
        )?;
    }
    let mut cell = String::new();
    for batch in &pull.batches {
        let columns = batch
            .columns()
            .iter()
            .map(|column| Column::new(column, &options))
            .collect::<Result<Vec<_>, _>>()
            .map_err(io::Error::other)?;
        for row in 0..batch.num_rows() {
            for (i, column) in columns.iter().enumerate() {
                if i > 0 {
                    out.write_all(b",")?;
                }
                cell.clear();
                column.write(row, &mut cell).map_err(io::Error::other)?;
                write_cell(&mut out, &cell)?;
            }
            out.write_all(b"\n")?;
        }
    }
    out.flush()
}

impl<'a> Column<'a> {
    fn new(column: &'a ArrayRef, options: &FormatOptions<'a>) -> Result<Self, ArrowError> {
        Ok(match column.data_type() {
            DataType::List(_) => Self::Lists(column.as_list()),
            _ => Self::Plain(ArrayFormatter::try_new(column.as_ref(), options)?),
        })
    }

    fn write(&self, row: usize, cell: &mut String) -> Result<(), ArrowError> {
        match self {
            Self::Plain(values) => values.value(row).write(cell),
            Self::Lists(lists) => {
                if !lists.is_null(row) {
                    write_structs(&lists.value(row), cell);
                }
                Ok(())
            }
        }
    }
}

/// As JSON. Every list in the files is one of structs of whole numbers.
fn write_structs(list: &ArrayRef, cell: &mut String) {
    let structs = list.as_struct();
    let names = structs.column_names();
    cell.push('[');
    for i in 0..structs.len() {
        cell.push_str(if i == 0 { "{" } else { ",{" });
        for (at, (name, values)) in names.iter().zip(structs.columns()).enumerate() {
            let comma = if at == 0 { "" } else { "," };
            let value = values.as_primitive::<Int64Type>().value(i);
            cell.push_str(&format!("{comma}\"{name}\":{value}"));
        }
        cell.push('}');
    }
    cell.push(']');
}

// ═══════════════════════════════════════════════════════════════════════════
// Rows
// ═══════════════════════════════════════════════════════════════════════════

fn write_row<'a>(out: &mut impl Write, cells: impl IntoIterator<Item = &'a str>) -> io::Result<()> {
    for (i, cell) in cells.into_iter().enumerate() {
        if i > 0 {
            out.write_all(b",")?;
        }
        write_cell(out, cell)?;
    }
    out.write_all(b"\n")
}

fn write_cell(out: &mut impl Write, text: &str) -> io::Result<()> {
    if !text.contains([',', '"', '\n', '\r']) {
        return out.write_all(text.as_bytes());
    }
    write!(out, "\"{}\"", text.replace('"', "\"\""))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cells_are_quoted_only_where_csv_needs_it() {
        #[derive(Serialize)]
        struct Report {
            name: &'static str,
            pct: f32,
            none: Option<i64>,
            list: Vec<&'static str>,
        }
        let report = Report {
            name: "Dread Master \"Styrak\", the",
            pct: 12.3,
            none: None,
            list: vec!["a", "é"],
        };
        let cells = cells(&report, &["name", "pct", "none", "list"]).unwrap();
        let mut out = Vec::new();
        write_row(&mut out, cells.iter().map(String::as_str).chain(["two\nlines"])).unwrap();
        assert_eq!(
            String::from_utf8(out).unwrap(),
            "\"Dread Master \"\"Styrak\"\", the\",12.3,,\"[\"\"a\"\",\"\"é\"\"]\",\"two\nlines\"\n"
        );
    }
}
