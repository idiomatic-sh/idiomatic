//! The `lookup_path` concept's interface.

use crate::domain::model_flow::types::{FlowContext, FlowRead};
use crate::domain::model_names::types::FactWords;
use crate::domain::model_view::types::ModelRead;
use ryo_language::{Dictionary, Integer, LookupScopeRow, NameText, Position, Rows};

/// The `lookup_path` concept interface.
pub(crate) trait LookupPath {
    /// Batch writer bound to the requesting worker.
    type Writer<'i, I: ryo_language::Instruments + 'i>: WriteLookupPath;

    /// Borrow the kit once for a complete file request.
    fn writer<'i, I>(&self, instruments: &'i I) -> Self::Writer<'i, I>
    where
        I: ryo_language::Instruments;

    /// The word of what a read is for.
    fn context_word(&self, context: FlowContext) -> NameText<'static>;
    /// Writes the rows of the lookup path of one read: one row per namespace its name is looked up in, nearest first.
    fn path_rows(
        &self,
        read: ModelRead<'_, impl ryo_language::Instruments>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        known: &mut FactWords,
        each: &FlowRead,
        rows: &mut impl Rows<LookupScopeRow>,
    );
    /// Walks the scopes consulted when resolving `each`, handing each `(scope, depth)` to `step`.
    fn stepped<F>(
        &self,
        read: ModelRead<'_, impl ryo_language::Instruments>,
        each: &FlowRead,
        step: &mut F,
    ) where
        F: FnMut(Position, Integer);
}

/// Stream the requested facts in syntax order.
pub(crate) trait WriteLookupPath {
    /// Emit the complete result of one file request.
    fn paths(
        &self,
        read: ModelRead<'_, impl ryo_language::Instruments>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl Rows<LookupScopeRow>,
    );
}
