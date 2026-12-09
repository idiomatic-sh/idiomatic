//! Data contracts for opened physical input columns and single-row output views.
use ryo_table::{
    CellKind, CellWord, ColumnNumber, ColumnRead, Count, RowCount, RowNumber, StoredRead,
    TableColumns,
};

/// Four physical cursor slots cover common scalar and composite partition keys on the stack.
pub(crate) const INLINE_COLUMNS: usize = 4;

/// Eight inline physical column slots cover common joins, walks and graph indices without allocating.
pub(crate) const INLINE_OPEN: usize = 8;

/// One physical column cursor cached for the current operator invocation.
#[derive(Clone, Copy)]
pub(crate) struct OpenedColumn<C> {
    /// Physical ordinal of the opened column.
    pub column: ColumnNumber,
    /// Borrowed reader for that column.
    pub cursor: C,
}

/// Deduplicate physical column bindings within one input table without allocating for common widths.
pub(crate) struct OpenedColumns<C> {
    /// Stack-resident entries for up to `INLINE_OPEN` distinct columns.
    pub inline: [Option<OpenedColumn<C>>; INLINE_OPEN],
    /// Number of populated inline slots.
    pub len: Count,
    /// Additional columns beyond the inline prefix.
    pub overflow: Vec<OpenedColumn<C>>,
}

/// Values bound once per physical column; wide declared keys retain their full width.
pub(crate) enum BoundCursors<C> {
    /// No partition tuple was declared.
    Empty,
    /// The first `width` entries are live.
    Short {
        /// Fixed-capacity cursor storage.
        slots: [C; INLINE_COLUMNS],
        /// Number of declared columns in the inline prefix.
        width: Count,
    },
    /// More columns than the inline representation can hold.
    Wide(Vec<C>),
}

impl<C> AsRef<[C]> for BoundCursors<C> {
    fn as_ref(&self) -> &[C] {
        match self {
            Self::Empty => &[],
            Self::Short { slots, width } => slots.split_at(usize::from(*width)).0,
            Self::Wide(values) => values,
        }
    }
}

/// Short-lived view for one result. A zero-width view still has one row.
pub(crate) struct Row<K, V> {
    /// Number of columns in the result.
    pub width: Count,
    /// Logical kind at each output ordinal.
    pub kind: K,
    /// Value at each output ordinal.
    pub value: V,
}

impl<K, V> StoredRead for Row<K, V>
where
    K: Fn(ColumnNumber) -> CellKind,
    V: Fn(ColumnNumber) -> CellWord,
{
    fn width(&self) -> Count {
        self.width
    }
    fn rows(&self) -> RowCount {
        1.into()
    }
    fn kind(&self, column: ColumnNumber) -> CellKind {
        (self.kind)(column)
    }
    fn cell(&self, _: RowNumber, column: ColumnNumber) -> CellWord {
        (self.value)(column)
    }
}

/// A single-row column cursor.
pub(crate) struct Single<'a, V> {
    /// Read the original row only when the consumer asks for its value.
    pub read: &'a V,
    /// Projected source column.
    pub column: ColumnNumber,
}
impl<V> Copy for Single<'_, V> {}
impl<V> Clone for Single<'_, V> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<V> ColumnRead for Single<'_, V>
where
    V: Fn(ColumnNumber) -> CellWord,
{
    fn at(&self, _: RowNumber) -> CellWord {
        (self.read)(self.column)
    }
}
impl<K, V> TableColumns for Row<K, V>
where
    K: Fn(ColumnNumber) -> CellKind,
    V: Fn(ColumnNumber) -> CellWord,
{
    type Cursor<'a>
        = Single<'a, V>
    where
        Self: 'a;
    fn column(&self, column: ColumnNumber) -> Self::Cursor<'_> {
        Single {
            read: &self.value,
            column,
        }
    }
}
