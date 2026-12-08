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

/// Stable identifier for one real-project corpus in the standard replay matrix.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CorpusName(&'static str);

impl CorpusName {
    /// Names one replay corpus.
    #[must_use = "use this identity to label a corpus replay manifest"]
    pub const fn new(name: &'static str) -> Self {
        Self(name)
    }
}

impl From<CorpusName> for &'static str {
    fn from(name: CorpusName) -> Self {
        name.0
    }
}

impl std::fmt::Display for CorpusName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}
