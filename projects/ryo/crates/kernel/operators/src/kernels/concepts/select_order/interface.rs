//! Select the first reader for ordered pair workloads.
use crate::operator_catalog::concepts::tokens::types::SourceOrdinal;
use crate::prepare::types::{BoundNode, PreparedProgram};
use crate::run::types::FileBuffers;
use ryo_table::Tables;

/// Choose evaluation order without changing which faults are observable.
pub(crate) trait PairedOrder {
    /// Return the input to open first for an as-of or ordered match.
    fn choose_paired_first<S>(
        &self,
        program: &PreparedProgram,
        node: &BoundNode,
        buffers: &FileBuffers<S>,
    ) -> SourceOrdinal
    where
        S: Tables;
}
