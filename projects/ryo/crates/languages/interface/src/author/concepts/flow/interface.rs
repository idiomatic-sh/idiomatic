//! Contract for control-flow catalog vocabulary words.

use super::types::{FlowEdgeKind, FlowStepKind};
use ryo_table::table::types::NameText;

/// Translates control-flow edge and step kinds to their catalog spellings.
pub trait FlowServicePort {
    /// Returns the catalog spelling for `kind` in `flow-edge.edge-kind`.
    fn flow_edge_word(&self, kind: FlowEdgeKind) -> NameText<'static>;

    /// Returns the catalog spelling for `kind` in `flow-step.step-kind`.
    fn flow_step_word(&self, kind: FlowStepKind) -> NameText<'static>;
}
