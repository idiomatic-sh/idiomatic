//! Types identifying incomplete inputs and their uncertainty scope.

use ryo_operators::PlanNodeId;
use ryo_relations::cells::types::FileId;

/// One plan input node whose rows were read only in part.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct IncompleteRead {
    /// Plan node carrying the incomplete input.
    pub input: PlanNodeId,
    /// Scope of rows that may be missing from this input.
    pub scope: IncompleteScope,
}

/// Scope of uncertainty attached to an [`IncompleteRead`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum IncompleteScope {
    /// Missing rows may affect any file across the repository.
    Repository,
    /// Missing rows are confined to one specific file.
    File(FileId),
}
