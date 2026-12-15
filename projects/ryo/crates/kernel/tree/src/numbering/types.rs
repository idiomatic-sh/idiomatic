//! Token slots assigned during numbering.
use ryo_table::table::types::Position;
/// A token needs a parent to be recorded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StagedToken {
    /// The offset into the pending token segment.
    Pending(Position),
    /// No parent element is open.
    Outside,
}
