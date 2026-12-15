//! Data used for a single physical operator invocation.

/// An input paired with its authored ordinal, even when earlier inputs were skipped.
#[derive(Clone, Copy)]
pub(crate) struct UnionSource<R> {
    /// Authored input ordinal in the union call.
    pub input: crate::steps::types::SourceOrdinal,
    /// Reader over that input's rows.
    pub reader: R,
}

/// Reordering of source columns into the left input's schema.
#[derive(Clone, Copy)]
pub(crate) enum UnionColumns<'a> {
    /// A restricted pair maps only the right input.
    Restricted(&'a [ryo_table::table::schema::ColumnNumber]),
    /// One complete mapping per authored non-leading input, including any empty ones.
    Authored {
        /// Number of output fields in each mapping.
        width: ryo_table::table::types::Count,
        /// Concatenated mappings in input order.
        columns: &'a [ryo_table::table::schema::ColumnNumber],
    },
}
