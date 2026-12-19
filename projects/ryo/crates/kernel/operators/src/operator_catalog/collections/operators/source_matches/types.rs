//! The physical field declared by a source-match output.
use ryo_table::table::types::{CellKind, ColumnName};

/// A field borrowed from the authored list of match outputs.
pub(super) struct MatchField<'a>(pub &'a ColumnName, pub CellKind);
