//! The `binding_facts` concept's interface.

use crate::domain::model_flow::types::{FlowContext, FlowEventKind, FlowRead, FlowShadow};
use crate::domain::model_names::types::FactWords;
use crate::domain::model_reaching::types::FlowReadState;
use crate::domain::model_view::interface::SemanticsAccess;
use crate::domain::model_view::types::{ModelPart, ModelRead};
use ryo_language::{
    BindingEventRow, BindingReadRow, BindingResolutionRow, BindingShadowRow, BindingUseRow,
    Dictionary, LookupScopeRow, NameText, Rows,
};

/// The `binding_facts` concept interface.
pub(crate) trait BindingFacts {
    /// A file writer constructed by the linked provider.
    type Writer<I: ryo_language::Instruments>: WriteBindingFacts;
    /// Bind once for all files handled by this provider.
    fn writer<I>(&self, instruments: I) -> Self::Writer<I>
    where
        I: ryo_language::Instruments;

    /// The word of an event's kind.
    fn event_word(&self, kind: FlowEventKind) -> NameText<'static>;

    /// The word of what a read is for.
    fn context_word(&self, context: FlowContext) -> NameText<'static>;

    /// The word of what can reach a read.
    fn state_word(&self, state: FlowReadState) -> NameText<'static>;

    /// The file's model with `part` built, a part that holds the flow; none, with the relation said partly read, when the flow
    /// could not be interpreted.
    fn flow_read<'v, V, Row>(
        &self,
        file: &'v mut V,
        part: ModelPart,
        rows: &mut impl Rows<Row>,
    ) -> Option<ModelRead<'v>>
    where
        V: SemanticsAccess;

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

    /// Writes the rows of the lookup path of one read: one row per namespace its name is looked up in, nearest first.
    fn path_rows(
        &self,
        read: ModelRead<'_>,
        words: &mut Dictionary,
        known: &mut FactWords,
        each: &FlowRead,
        rows: &mut impl Rows<LookupScopeRow>,
    );
}

/// Whole-file binding relation writers.
pub(crate) trait WriteBindingFacts {
    /// Writes one row per binding event, in evaluation order.
    fn binding_event_rows<V>(
        &self,
        file: &mut V,
        words: &mut Dictionary,
        rows: &mut impl Rows<BindingEventRow>,
    ) where
        V: SemanticsAccess;

    /// Writes one row per read, in evaluation order.
    fn binding_read_rows<V>(
        &self,
        file: &mut V,
        words: &mut Dictionary,
        rows: &mut impl Rows<BindingReadRow>,
    ) where
        V: SemanticsAccess;

    /// Writes one row per definition that can reach a read, in the order of the reads.
    fn binding_use_rows<V>(
        &self,
        file: &mut V,
        words: &mut Dictionary,
        rows: &mut impl Rows<BindingUseRow>,
    ) where
        V: SemanticsAccess;

    /// Writes one row per binding that shadows an earlier definition of its name, in evaluation order.
    fn binding_shadow_rows<V>(
        &self,
        file: &mut V,
        words: &mut Dictionary,
        rows: &mut impl Rows<BindingShadowRow>,
    ) where
        V: SemanticsAccess;

    /// Writes one row per namespace on the lookup path of each read or deletion, in evaluation order, nearest first.
    fn lookup_scope_rows<V>(
        &self,
        file: &mut V,
        words: &mut Dictionary,
        rows: &mut impl Rows<LookupScopeRow>,
    ) where
        V: SemanticsAccess;

    /// Writes, for each read or deletion and each namespace on its lookup path that holds an event of its name, the event in effect
    /// there when the file's schedule runs in order: one pass over the events keeps the latest of each name in each namespace. A
    /// `global` or `nonlocal` declaration holds for its whole block, so its namespace holds it from the start; the reads of a
    /// type parameter's bound or default are answered after the whole schedule. Rows are in the order of the reads, nearest first.
    fn binding_resolution_rows<V>(
        &self,
        file: &mut V,
        words: &mut Dictionary,
        rows: &mut impl Rows<BindingResolutionRow>,
    ) where
        V: SemanticsAccess;
}
