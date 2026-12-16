//! Graph publication on the worker-bound sink.
use crate::kernels::concepts::partitions::schema::GraphColumns;
use crate::kernels::concepts::storage::schema::{Components, DirectedEdge, GraphFault};
use crate::kernels::schema::{Destinations, GraphScratch};
use ryo_table::column_read::interface::ColumnReadServicePort;
use ryo_table::table::types::CellKind;
use ryo_table::table::types::CellWord;
use ryo_table::table::types::RowNumber;

/// Publish rows without taking a second writer or a materialized copy of the edges.
pub(crate) trait GraphOutputServicePort {
    /// Write a graph edge with its partition prefix from the representative row.
    fn emit_partitioned(
        &mut self,
        columns: &GraphColumns<impl ColumnReadServicePort>,
        kinds: &[CellKind],
        partition: RowNumber,
        origin: CellWord,
        word: CellWord,
    );
    /// Emit all eligible paths using the opened destination cursor and partition keys.
    fn write_graph(
        &mut self,
        scratch: &mut GraphScratch,
        columns: &GraphColumns<impl ColumnReadServicePort>,
        destinations: Destinations,
    ) -> Result<(), GraphFault>;
    /// Emit each vertex in a nontrivial component or with a self-edge exactly once.
    fn emit_components(
        &mut self,
        graph: &mut Components,
        edges: impl Iterator<Item = DirectedEdge>,
    ) -> Result<(), GraphFault>;
}
