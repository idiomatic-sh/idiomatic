//! Graph publication on the worker-bound sink.
use crate::kernels::concepts::partitions::schema::GraphColumns;
use crate::kernels::concepts::storage::schema::GraphFault;

use crate::kernels::concepts::storage::schema::Components;
use crate::kernels::schema::{Destinations, GraphScratch};
use ryo_table::table::types::CellWord;
/// Publish rows without taking a second writer or a materialized copy of the edges.
pub(crate) trait GraphOutputServicePort {
    /// Emit all eligible paths using the opened destination cursor and partition keys.
    fn write_graph(
        &mut self,
        scratch: &mut GraphScratch,
        columns: &GraphColumns<impl ryo_table::column_read::interface::ColumnReadServicePort>,
        destinations: Destinations,
    ) -> Result<(), GraphFault>;
    /// Emit each vertex in a nontrivial component or with a self-edge exactly once.
    fn emit_components(
        &mut self,
        graph: &mut Components,
        edges: impl Iterator<Item = (CellWord, CellWord)>,
    ) -> Result<(), GraphFault>;
}
