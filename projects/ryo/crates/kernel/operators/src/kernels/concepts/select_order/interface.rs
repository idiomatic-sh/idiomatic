//! Select the first reader for ordered pair workloads.
use crate::prepare::types::{BoundNode, PreparedProgram};
use crate::run::types::FileBuffers;
use crate::steps::types::SourceOrdinal;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Choose evaluation order without changing which faults are observable.
pub(crate) trait SelectOrderServicePort {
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
