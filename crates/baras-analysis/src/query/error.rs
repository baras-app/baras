use arrow::datatypes::DataType;
use datafusion::error::DataFusionError;

use crate::storage::FightFileError;

#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum QueryError {
    #[error(transparent)]
    File(#[from] FightFileError),
    #[error("the query failed: {0}")]
    Failed(#[source] Box<DataFusionError>),
    #[error("column {column} of the result holds {found}, not {expected}")]
    WrongType {
        column: usize,
        expected: &'static str,
        found: DataType,
    },
    #[error("the fight has no rows yet")]
    Empty,
}

impl From<DataFusionError> for QueryError {
    fn from(error: DataFusionError) -> Self {
        Self::Failed(Box::new(error))
    }
}
