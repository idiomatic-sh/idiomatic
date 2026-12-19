//! Graph publication on the worker-bound sink.
use crate::kernels::concepts::storage::schema::{Components, DirectedEdge, GraphFault};

use ryo_table::table::types::CellKind;
use ryo_table::table::types::CellWord;

/// Publish rows without taking a second writer or a materialized copy of the edges.
pub(crate) trait GraphOutputServicePort {
    /// Write a graph edge with its partition prefix from the representative row.
    fn emit_partitioned(
        &mut self,
        prefix: impl ExactSizeIterator<Item = CellWord>,
        kinds: &[CellKind],
        endpoints: [CellKind; 2],
        origin: CellWord,
        word: CellWord,
    );
    /// Emit each vertex in a nontrivial component or with a self-edge exactly once.
    fn emit_components(
        &mut self,
        graph: &mut Components,
        edges: impl Iterator<Item = DirectedEdge>,
    ) -> Result<(), GraphFault>;
}
