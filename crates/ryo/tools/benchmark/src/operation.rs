//! Identity of a replayable production operation.
/// Stable identifier for a selectable production operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OperationId(&'static str);

impl OperationId {
    /// Names one production operation.
    #[must_use = "use this ID to name the operation in its replay case"]
    pub const fn new(name: &'static str) -> Self {
        Self(name)
    }
}

impl From<OperationId> for &'static str {
    fn from(id: OperationId) -> Self {
        id.0
    }
}
