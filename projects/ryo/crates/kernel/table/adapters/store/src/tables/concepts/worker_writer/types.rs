//! `WorkerWriter`, `FillWriter` and `ValidatedFill` types.

use crate::tables::concepts::worker_table::types::FilledInner;

use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellWord;
use std::rc::Rc;

/// Lifecycle state of a `WorkerWriter` so `Drop` returns columns only on unfinished writers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WriteState {
    /// Writer still owns its pooled columns and must return them if dropped unfinished.
    Open,
    /// Writer has handed its columns to a finished `WorkerTable`.
    Finished,
}

/// Whether a `WorkerWriter` draws from the reusable column pool or owns retained capacity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RetentionMode {
    /// Ordinary pooled writer whose columns recycle directly through `ColumnPoolServicePort::give`.
    Pooled,
    /// Retained writer whose capacity is charged against `ColumnPoolServicePort` retained accounting.
    Retained,
}

/// Consumed parts extracted from a `FillWriter` during validation.
#[derive(Debug)]
pub(crate) struct FillerParts {
    /// Declared shape of the fill.
    pub(crate) shape: Shape,
    /// Columns submitted by the language provider.
    pub(crate) submitted: Vec<Vec<CellWord>>,
}

/// Shared validated language fill holding original raw columns and a once-installed `WordMap`.
#[derive(Debug)]
pub struct ValidatedFill<C> {
    /// Shared validated filled table payload.
    pub(crate) inner: Rc<FilledInner>,
    /// Shared worker context binding tables created from this fill.
    pub(crate) context: Rc<C>,
}
