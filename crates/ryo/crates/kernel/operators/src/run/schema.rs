//! Data contracts and trait implementations for worker table handles and buffers.
use crate::prepare::concepts::steps::types::RelationInput;
use crate::run::types::{FileBuffers, NodeRows, TableHandle};
use ryo_table::{
    CellWord, PackTables, PackedColumn, StoredRead as _, TableColumns, TableError, Tables,
};

impl<T> AsRef<T> for TableHandle<T> {
    fn as_ref(&self) -> &T {
        match self {
            Self::Owned(table) | Self::Lent(table) => table,
        }
    }
}

impl<S: Tables> PackTables for FileBuffers<S> {
    type Table = S::Table;
    type Packed = S::Packed;
    fn columns<'t>(&self, table: &'t S::Table) -> impl TableColumns + Copy + 't + use<'t, S>
    where
        Self: 't,
    {
        self.as_ref().store.columns(table)
    }
    fn pack(
        &mut self,
        table: &S::Table,
        origin: CellWord,
        columns: impl IntoIterator<Item = PackedColumn, IntoIter: ExactSizeIterator>,
    ) -> Result<S::Packed, TableError> {
        self.as_mut().store.pack(table, origin, columns)
    }
}

impl<S: Tables> std::fmt::Debug for FileBuffers<S> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct(stringify!(FileBuffers))
            .field(stringify!(counts), &self.as_ref().counts)
            .field(stringify!(file_slots), &self.as_ref().frame.len())
            .field(stringify!(request_slots), &self.as_ref().constants.len())
            .finish_non_exhaustive()
    }
}

impl<S: Tables> std::fmt::Debug for NodeRows<'_, S> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Absent => f.write_str(stringify!(Absent)),
            Self::Empty => f.write_str(stringify!(Empty)),
            Self::Materialized(reader) => f
                .debug_struct(stringify!(Materialized))
                .field(stringify!(rows), &reader.rows())
                .field(stringify!(width), &reader.width())
                .finish_non_exhaustive(),
        }
    }
}

/// A provider relation and the declared shape of its lent tables.
#[derive(Clone, Copy)]
pub(crate) struct FactSource<'a> {
    /// Prepared graph holding declared provider demands.
    pub program: &'a crate::prepare::types::PreparedProgram,
    /// Physical source bound to this logical input.
    pub relation: RelationInput,
    /// Required width, resolved at preparation.
    pub shape: &'a ryo_table::Shape,
}
