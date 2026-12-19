//! The `model_flow` concept's interface.

use super::types::FlowModel;
use crate::domain::model_names::types::NameCode;

use crate::domain::model_reaching::types::FlowSource;
use ryo_language::Count;
use ryo_language::Position;

/// Build and index the flow data held by `SemanticModel`. Keyed fills read this same
/// file-owned model through the same worker's index operations.
pub(crate) trait ModelFlowServicePort: BuildFlowServicePort + FlowIndexServicePort {
    /// Lists the reads by the name each reads, in evaluation order under one name: one sort of the reads, made once for a file.
    fn list_reads(&self, model: &mut FlowModel);

    /// Lists the shadows by the binding of each, in evaluation order under one binding: one sort of the shadows, made once for a
    /// file.
    fn list_shadows(&self, model: &mut FlowModel);

    /// Lists the reads by the name expression of each: one sort of the reads, made once for a file.
    fn list_reads_by_node(&self, model: &mut FlowModel);
}

/// Builds the file's flow model.
pub(crate) trait BuildFlowServicePort {
    /// Interprets the schedule of one file. A schedule whose phases or alternatives do not pair up leaves the flow incomplete.
    fn build(&self, model: &mut FlowModel, source: FlowSource<'_, '_, '_>);
}

/// Ordered lookup in a file's indexes, materialized by the requesting fill.
pub(crate) trait FlowIndexServicePort {
    /// Read positions matching one interned name.
    fn reads_of(&self, flow: &FlowModel, name: NameCode) -> impl Iterator<Item = Count>;
    /// Shadow positions matching one binding.
    fn shadows_of(&self, flow: &FlowModel, binding: Position) -> impl Iterator<Item = Count>;
    /// Read positions matching one reference.
    fn references_of(&self, flow: &FlowModel, reference: Position) -> impl Iterator<Item = Count>;
}
