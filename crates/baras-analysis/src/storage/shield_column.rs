use std::sync::Arc;

use arrow::array::{ArrayBuilder, ArrayRef, Int64Array, Int64Builder, ListArray, StructArray};
use arrow::buffer::{NullBuffer, OffsetBuffer};
use arrow::datatypes::{DataType, Field, Fields};
use arrow::error::ArrowError;

use baras_engine::encounter::ShieldCredit;

/// Lists of whose shields took a hit, null for a row without
pub(super) struct ShieldColumn {
    effect_ids: Int64Builder,
    source_ids: Int64Builder,
    amounts: Int64Builder,
    /// Where each row's list ends
    ends: Vec<i32>,
    present: Vec<bool>,
}

fn credit_fields() -> Fields {
    Fields::from(vec![
        Field::new("effect_id", DataType::Int64, false),
        Field::new("source_id", DataType::Int64, false),
        Field::new("amount", DataType::Int64, false),
    ])
}

fn credit_field() -> Arc<Field> {
    Arc::new(Field::new("item", DataType::Struct(credit_fields()), true))
}

impl ShieldColumn {
    pub fn with_capacity(rows: usize) -> Self {
        Self {
            effect_ids: Int64Builder::with_capacity(rows),
            source_ids: Int64Builder::with_capacity(rows),
            amounts: Int64Builder::with_capacity(rows),
            ends: Vec::with_capacity(rows),
            present: Vec::with_capacity(rows),
        }
    }

    pub fn data_type() -> DataType {
        DataType::List(credit_field())
    }

    pub fn append(&mut self, credits: &[ShieldCredit]) {
        for credit in credits {
            self.effect_ids.append_value(credit.effect_id);
            self.source_ids.append_value(credit.source_id);
            self.amounts.append_value(credit.amount);
        }
        self.ends.push(self.effect_ids.len() as i32);
        self.present.push(!credits.is_empty());
    }

    pub fn finish(&mut self) -> Result<ListArray, ArrowError> {
        let values = [
            self.effect_ids.finish(),
            self.source_ids.finish(),
            self.amounts.finish(),
        ];
        let lists = lists(values, &self.ends, &self.present);
        self.ends.clear();
        self.present.clear();
        lists
    }

    pub fn finish_cloned(&self) -> Result<ListArray, ArrowError> {
        let values = [
            self.effect_ids.finish_cloned(),
            self.source_ids.finish_cloned(),
            self.amounts.finish_cloned(),
        ];
        lists(values, &self.ends, &self.present)
    }
}

fn lists(values: [Int64Array; 3], ends: &[i32], present: &[bool]) -> Result<ListArray, ArrowError> {
    let values = values.into_iter().map(|array| Arc::new(array) as ArrayRef).collect();
    let credits = StructArray::try_new(credit_fields(), values, None)?;
    let offsets: Vec<i32> = std::iter::once(0).chain(ends.iter().copied()).collect();
    ListArray::try_new(
        credit_field(),
        OffsetBuffer::new(offsets.into()),
        Arc::new(credits),
        Some(NullBuffer::from(present)),
    )
}
