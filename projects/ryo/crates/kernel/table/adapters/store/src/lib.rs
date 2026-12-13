#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

// The same worker fixture is compiled by the unit tests and the external suites.
#[cfg(test)]
extern crate self as ryo_store;

pub mod column_pool;
pub mod tables;

pub use crate::column_pool::service::ColumnPoolService;
pub use crate::tables::concepts::answer_rows::types::{AnswerRows, AnswerRowsWriter};
pub use crate::tables::concepts::distinct::types::DistinctKeys;
pub use crate::tables::concepts::packed_table::types::PackedTable;
pub use crate::tables::concepts::prepared_shape::types::PreparedShape;
pub use crate::tables::concepts::stores::types::Stores;
pub use crate::tables::concepts::worker_column::types::WorkerColumn;
pub use crate::tables::concepts::worker_reader::types::{WorkerPieces, WorkerReader};
pub use crate::tables::concepts::worker_table::types::WorkerTable;
pub use crate::tables::concepts::worker_writer::types::{
    ValidatedFill, WorkerFiller, WorkerWriter,
};
