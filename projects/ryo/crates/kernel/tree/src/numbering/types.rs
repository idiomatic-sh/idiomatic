//! Token slots assigned during numbering.
/// A token needs a parent to be recorded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StagedToken {
    /// The offset into the pending token segment.
    Pending(ryo_table::table::types::Position),
    /// No parent element is open.
    Outside,
}
