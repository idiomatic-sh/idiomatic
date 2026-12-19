//! The `binding_facts` concept's interface.

use crate::domain::model_flow::types::{FlowEventKind, FlowRead, FlowShadow};
use crate::domain::model_names::types::FactWords;
use crate::domain::model_reaching::types::FlowReadState;
use crate::domain::model_view::types::ModelRead;
use crate::domain::model_view::types::PythonFile;
use ryo_language::BindingEventRow;
use ryo_language::BindingReadRow;
use ryo_language::BindingResolutionRow;
use ryo_language::BindingShadowRow;
use ryo_language::BindingUseRow;
use ryo_language::Dictionary;
use ryo_language::Instruments;
use ryo_language::LookupScopeRow;
use ryo_language::NameText;
use ryo_language::ReportText;
use ryo_language::RowsServicePort as Rows;

/// The `binding_facts` concept interface.
pub(crate) trait BindingFactsServicePort {
    /// Kit selected when binding the worker.
    type Recorder: Instruments;
    /// Reuse the worker recorder for a scoped projection.
    fn instruments(&self) -> &Self::Recorder;
    /// Bind a mutable file model and its selected relation writer for a single projection.
    type Projection<'a, 'f, Out>: From<(&'a Self, &'a mut PythonFile<'f>, &'a mut Out)>
        + BindingProjectionServicePort<Out>
    where
        Self: 'a,
        'f: 'a,
        Out: 'a;

    /// The word of an event's kind.
    fn event_word(&self, kind: FlowEventKind) -> NameText<'static>;

    /// The word of what can reach a read.
    fn state_word(&self, state: FlowReadState) -> NameText<'static>;

    /// Refuse a partial flow before resolving any of its rows.
    fn flow_read<'v>(&self, read: ModelRead<'v>) -> Result<ModelRead<'v>, ReportText<'static>>;

    /// The row of one read: what the read is for and what can reach it.
    fn read_row(
        &self,
        read: ModelRead<'_>,
        words: &mut Dictionary,
        known: &mut FactWords,
        each: &FlowRead,
    ) -> BindingReadRow;

    /// The row of one binding that shadows an earlier definition of its name.
    fn shadow_row(
        &self,
        read: ModelRead<'_>,
        words: &mut Dictionary,
        known: &mut FactWords,
        each: &FlowShadow,
    ) -> BindingShadowRow;
}

/// A single file and its output writer, borrowed from the dispatching reader.
pub(crate) trait BindingProjectionServicePort<Out> {
    /// Writes one row per binding event, in evaluation order.
    fn binding_event_rows(self, words: &mut Dictionary)
    where
        Out: Rows<BindingEventRow>;
    /// Writes one row per read, in evaluation order.
    fn binding_read_rows(self, words: &mut Dictionary)
    where
        Out: Rows<BindingReadRow>;
    /// Writes one row per definition that can reach a read, in the order of the reads.
    fn binding_use_rows(self, words: &mut Dictionary)
    where
        Out: Rows<BindingUseRow>;
    /// Writes one row per binding that shadows an earlier definition of its name, in evaluation order.
    fn binding_shadow_rows(self, words: &mut Dictionary)
    where
        Out: Rows<BindingShadowRow>;
    /// Writes one row per namespace on the lookup path of each read or deletion, in evaluation order, nearest first.
    fn lookup_scope_rows(self, words: &mut Dictionary)
    where
        Out: Rows<LookupScopeRow>;
    /// Writes, for each read or deletion and each namespace on its lookup path that holds an event of its name, the event in effect
    /// there when the file's schedule runs in order: one pass over the events keeps the latest of each name in each namespace. A
    /// `global` or `nonlocal` declaration holds for its whole block, so its namespace holds it from the start; the reads of a
    /// type parameter's bound or default are answered after the whole schedule. Rows are in the order of the reads, nearest first.
    fn binding_resolution_rows(self, words: &mut Dictionary)
    where
        Out: Rows<BindingResolutionRow>;
}
