//! Reader handles scoped to the lifetime of a worker and a physical table.
use super::types::{GraphBuffers, GraphInput, GraphRequest};
use instrumentation::Instruments;
use ryo_table::column_read::interface::ColumnReadServicePort;
use ryo_table::table::errors::TableError;
use ryo_table::table_columns::interface::TableColumnsServicePort;

/// Select a physical graph reader independently of the unary dispatcher.
pub trait GraphReadBindingServicePort {
    /// Recorder shared by physical reads and the selected graph algorithms.
    type Kit: Instruments;
    /// Borrow the reader's recorder for a table loan.
    fn observer(&self) -> &Self::Kit;
    /// A reader borrows the worker buffers only until it opens the source columns.
    type Reader<'a, 'r: 'a, T: TableColumnsServicePort + 'r>: GraphReaderServicePort<Cursor = T::Cursor<'r>>
        + From<(&'a Self, &'r T, GraphBuffers<'a>)>
    where
        Self: 'a;
}

/// Resolve graph names and open physical columns for one traversal.
pub trait GraphReaderServicePort {
    /// Cursor borrowing the original table.
    type Cursor: ColumnReadServicePort;
    /// Fill the selected key buffers and return the source cursors in input order.
    ///
    /// # Errors
    /// Return the source error if a column cannot be resolved or read.
    fn read(self, request: GraphRequest<'_>) -> Result<GraphInput<Self::Cursor>, TableError>;
}
