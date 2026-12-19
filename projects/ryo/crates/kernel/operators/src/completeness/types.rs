//! Classification of missing rows by operator input position.
use ryo_table::table::types::Count;

/// Identifies which upstream input ordinal is absence-sensitive for negative or grouping steps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AbsenceSensitivity {
    /// No absence sensitivity (monotonic step).
    Monotonic,
    /// Ordered nearest-match step whose right input must exclude affected files.
    OrderedRight(Count),
    /// Negative or grouping step whose output must withhold rows from affected files.
    WithholdInput(Count),
}
