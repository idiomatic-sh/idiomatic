//! Validated row kind literals.

use crate::row_writer::types::RowKind;

/// Constructs a row kind from UTF-8 bytes.
///
/// # Panics
///
/// Invalid UTF-8 cannot name a catalog entry.
#[must_use = "use the decoded catalog spelling"]
pub const fn row_kind_literal<const N: usize>(
    bytes: &'static super::types::RowKindBytes<N>,
) -> RowKind {
    super::types::wrap_row_kind(crate::catalog::service::checked_spelling(bytes))
}
