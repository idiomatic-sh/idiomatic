//! Data contracts for opened physical input columns and single-row output views.
use ryo_table::{ColumnNumber, Count, TableColumns};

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

/// A resolved output column uses the reader for its side.
pub(crate) enum Pick<Cursor> {
    /// A column of the left source.
    Left(Cursor),
    /// A column of the right source.
    Right(Cursor),
}

/// One projected output with its bound reader and logical kind.
pub(crate) struct ProjectedColumn<Cursor> {
    /// Logical cell kind carried through to the output.
    pub kind: ryo_table::CellKind,
    /// Reader for the paired row on the selected input side.
    pub source: Pick<Cursor>,
}

/// Cache each physical cursor against the reader that supplied it.
pub(crate) struct OpenedColumns<'a, T: TableColumns> {
    /// The sole source of cursors for this binding.
    pub(super) reader: &'a T,
    /// Stack-resident entries.
    pub(super) inline: [Option<OpenedColumn<T::Cursor<'a>>>; INLINE_OPEN],
    /// Populated inline slots.
    pub(super) len: Count,
    /// Entries beyond the inline prefix.
    pub(super) overflow: Vec<OpenedColumn<T::Cursor<'a>>>,
}
