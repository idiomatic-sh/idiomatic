//! Data used for a single physical operator invocation.
use crate::steps::types::SourceOrdinal;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::Count;

/// An input paired with its authored ordinal, even when earlier inputs were skipped.
#[derive(Clone, Copy, Debug)]
pub struct UnionSource<R> {
    /// Authored input ordinal in the union call.
    pub input: SourceOrdinal,
    /// Reader over that input's rows.
    pub reader: R,
}

/// Reordering of source columns into the left input's schema.
#[derive(Clone, Copy)]
pub(crate) enum UnionColumns<'a> {
    /// A restricted pair maps only the right input.
    Restricted(&'a [ColumnNumber]),
    /// One complete mapping per authored non-leading input, including any empty ones.
    Authored {
        /// Number of output fields in each mapping.
        width: Count,
        /// Concatenated mappings in input order.
        columns: &'a [ColumnNumber],
    },
}
