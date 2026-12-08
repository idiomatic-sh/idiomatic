//! File-subject propagation lattice for split-rule crossings.

use ryo_table::ColumnNumber;

/// File-subject propagation lattice for one step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SubjectUse {
    /// No downstream consumer observed yet.
    Unseen,
    /// Multiple or non-file uses require every row.
    Whole,
    /// Every downstream use preserves this file column.
    File(ColumnNumber),
}
