//! Compose a merge over one planner's catalog, operators and recorder.

use super::service::LogicalMerge;
use crate::lower::concepts::canonical::interface::{
    CanonicalServicePort, MergeKeyServicePort, ProjectionColumnsServicePort,
    ScanConditionServicePort,
};

/// Supply the normalizer shared across all merge passes.
pub(crate) trait MergeSessionsServicePort<C, O, I> {
    /// Borrow the planner's inputs for one normalization or merge.
    fn session(
        &self,
    ) -> LogicalMerge<
        '_,
        C,
        O,
        I,
        impl CanonicalServicePort
        + MergeKeyServicePort
        + ProjectionColumnsServicePort
        + ScanConditionServicePort,
    >;
}
