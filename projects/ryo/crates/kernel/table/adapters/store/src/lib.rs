#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

pub mod column_pool;
pub mod tables;

pub use crate::column_pool::service::ColumnPoolService;
pub use crate::tables::composition::Store;
pub use crate::tables::concepts::answer_rows::types::{AnswerRows, AnswerRowsWriter};
pub use crate::tables::concepts::distinct::types::DistinctKeys;
pub use crate::tables::concepts::packed_table::types::PackedTable;
pub use crate::tables::concepts::prepared_shape::types::PreparedShape;
pub use crate::tables::concepts::stores::types::Stores;
pub use crate::tables::concepts::worker_column::types::WorkerColumn;
/// Table handle from the configured worker.
pub type WorkerTable<P, I> =
    tables::concepts::worker_table::types::WorkerTable<tables::composition::Worker<P, I>>;
/// Borrowed reader from the configured worker.
pub type WorkerReader<'t, P, I> =
    tables::concepts::worker_reader::types::WorkerReader<'t, tables::composition::Worker<P, I>>;
/// Pieces lent by the configured worker.
pub type WorkerPieces<'t, P, I> =
    tables::concepts::worker_reader::types::WorkerPieces<'t, tables::composition::Worker<P, I>>;
/// Writer bound to a worker pool share.
pub type WorkerWriter<P, I> =
    tables::concepts::worker_writer::types::WorkerWriter<tables::composition::Worker<P, I>>;
/// Provider fill bound to a worker pool share.
pub type WorkerFiller<P, I> =
    tables::concepts::worker_writer::types::WorkerFiller<tables::composition::Worker<P, I>>;
/// Validated columns retained by a worker.
pub type ValidatedFill<P, I> =
    tables::concepts::worker_writer::types::ValidatedFill<tables::composition::Worker<P, I>>;
