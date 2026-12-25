//! Compares the Parquet files of two runs row by row: live files are cut into other chunks than the worker's, so their
//! bytes always differ.

use std::collections::{BTreeSet, HashSet};
use std::fs::File;
use std::path::Path;

use arrow::array::{Array, BooleanArray, UInt64Array};
use arrow::compute::kernels::cmp::distinct;
use arrow::compute::{concat_batches, filter_record_batch};
use arrow::record_batch::RecordBatch;
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;

use crate::isolated::Error;

/// Prints one line per differing file. True when any does
pub fn run(a: &Path, b: &Path) -> Result<bool, Error> {
    let (in_a, in_b) = (parquet_names(a)?, parquet_names(b)?);
    let mut differ = false;
    for name in in_a.union(&in_b) {
        let found = match (in_a.contains(name), in_b.contains(name)) {
            (true, true) => compare(&read(&a.join(name))?, &read(&b.join(name))?)?,
            (true, false) => vec![format!("only in the first, {} rows", read(&a.join(name))?.num_rows())],
            _ => vec![format!("only in the second, {} rows", read(&b.join(name))?.num_rows())],
        };
        if !found.is_empty() {
            differ = true;
            println!("{name}: {}", found.join("; "));
        }
    }
    Ok(differ)
}

fn parquet_names(dir: &Path) -> Result<BTreeSet<String>, Error> {
    let mut names = BTreeSet::new();
    for entry in std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))? {
        let name = entry?.file_name().to_string_lossy().into_owned();
        if name.ends_with(".parquet") {
            names.insert(name);
        }
    }
    Ok(names)
}

fn read(path: &Path) -> Result<RecordBatch, Error> {
    let builder =
        ParquetRecordBatchReaderBuilder::try_new(File::open(path)?).map_err(|e| format!("{}: {e}", path.display()))?;
    let schema = builder.schema().clone();
    let batches = builder.build()?.collect::<Result<Vec<_>, _>>()?;
    Ok(concat_batches(&schema, &batches)?)
}

fn compare(a: &RecordBatch, b: &RecordBatch) -> Result<Vec<String>, Error> {
    if a.schema().fields() != b.schema().fields() {
        return Ok(vec!["other columns".into()]);
    }
    let mut found = Vec::new();
    let (mut a, mut b) = (a.clone(), b.clone());
    let (lines_a, lines_b) = (line_numbers(&a)?, line_numbers(&b)?);
    if lines_a != lines_b {
        let (set_a, set_b): (HashSet<u64>, HashSet<u64>) = (
            lines_a.values().iter().copied().collect(),
            lines_b.values().iter().copied().collect(),
        );
        for (which, lines, other) in [("first", &lines_a, &set_b), ("second", &lines_b, &set_a)] {
            let only: Vec<u64> = lines.values().iter().copied().filter(|l| !other.contains(l)).collect();
            if let Some(line) = only.first() {
                found.push(format!("{} rows only in the {which}, from line {line}", only.len()));
            }
        }
        a = shared_rows(&a, &lines_a, &set_b)?;
        b = shared_rows(&b, &lines_b, &set_a)?;
    }
    let lines = line_numbers(&a)?;
    if lines != line_numbers(&b)? {
        found.push("shared lines repeat or come in another order".into());
        return Ok(found);
    }
    for (i, field) in a.schema().fields().iter().enumerate() {
        let (x, y) = (a.column(i), b.column(i));
        if x.to_data() == y.to_data() {
            continue;
        }
        let rows: Vec<usize> = match distinct(x, y) {
            Ok(rows) => (0..rows.len()).filter(|&row| rows.value(row)).collect(),
            // Lists cannot be compared by the kernel
            Err(_) => (0..x.len())
                .filter(|&row| x.slice(row, 1).to_data() != y.slice(row, 1).to_data())
                .collect(),
        };
        if let Some(&row) = rows.first() {
            found.push(format!(
                "{} in {} rows, from line {}",
                field.name(),
                rows.len(),
                lines.value(row)
            ));
        }
    }
    Ok(found)
}

fn line_numbers(batch: &RecordBatch) -> Result<UInt64Array, Error> {
    batch
        .column_by_name("line_number")
        .and_then(|column| column.as_any().downcast_ref::<UInt64Array>())
        .cloned()
        .ok_or_else(|| "no line_number column".into())
}

fn shared_rows(batch: &RecordBatch, lines: &UInt64Array, other: &HashSet<u64>) -> Result<RecordBatch, Error> {
    let keep: BooleanArray = lines.values().iter().map(|line| Some(other.contains(line))).collect();
    Ok(filter_record_batch(batch, &keep)?)
}
