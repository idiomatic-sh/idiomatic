//! The `lookup_path` concept's interface.

use crate::domain::model_flow::types::{FlowContext, FlowRead};
use crate::domain::model_names::types::FactWords;
use crate::domain::model_view::types::ModelRead;
use ryo_language::Dictionary;
use ryo_language::Instruments;
use ryo_language::Integer;
use ryo_language::LookupScopeRow;
use ryo_language::NameText;
use ryo_language::Position;
use ryo_language::RowsServicePort as Rows;

/// The `lookup_path` concept interface.
pub(crate) trait LookupPathServicePort {
    /// Kit selected when binding the worker.
    type Recorder: Instruments;
    /// Reuse the worker recorder for a scoped projection.
    fn instruments(&self) -> &Self::Recorder;
    /// The word of what a read is for.
    fn context_word(&self, context: FlowContext) -> NameText<'static>;

    /// Bind the namespace callback to one traversal.
    type Steps<'a, F>: From<(&'a Self, F)> + ScopeStepsServicePort
    where
        Self: 'a,
        F: FnMut(Position, Integer);
    /// Bind the row destination for the requested scopes.
    type Projection<'a, Out>: From<(&'a Self, &'a mut Out)> + ScopeProjectionServicePort
    where
        Self: 'a,
        Out: Rows<LookupScopeRow> + 'a;
}
/// Visit namespaces in lexical order.
pub(crate) trait ScopeStepsServicePort {
    /// Walk the scopes consulted by one read.
    fn stepped(&mut self, read: ModelRead<'_>, each: &FlowRead);
}
/// Write nearest namespaces first.
pub(crate) trait ScopeProjectionServicePort {
    /// Writes the rows of the lookup path of one read: one row per namespace its name is looked up in, nearest first.
    fn path_rows(
        &mut self,
        read: ModelRead<'_>,
        words: &mut Dictionary,
        known: &mut FactWords,
        each: &FlowRead,
    );
    /// Emit the complete result of one file request.
    fn paths(&mut self, read: ModelRead<'_>, words: &mut Dictionary);
}
