//! Data used for a single physical operator invocation.

/// One non-empty input paired with its authored ordinal for N-ary union execution.
#[derive(Clone, Copy)]
pub(crate) struct UnionSource<R> {
    /// Authored input ordinal in the union call.
    pub input: crate::operator_catalog::concepts::tokens::types::SourceOrdinal,
    /// Reader over that input's rows.
    pub reader: R,
}
