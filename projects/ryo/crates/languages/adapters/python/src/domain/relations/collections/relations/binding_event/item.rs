//! The `binding_event` relation of the language: every lexical binding or deletion event in Python control flow.
use crate::domain::binding_facts::interface::BindingFactsServicePort;
use crate::types::IndexedFile;
use ryo_language::{BindingEvent, FillItem, Instruments};
use std::sync::Arc;

/// Reads the `binding_event` rows of one Python file from its syntax tree.
pub(super) struct BindingEventItem<I, W> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Whole-file projection.
    bindings: Arc<W>,
}

impl<I, W> BindingEventItem<I, W> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I, bindings: Arc<W>) -> Self {
        Self {
            instruments,
            bindings,
        }
    }
}

impl<I: Instruments, W: BindingFactsServicePort> FillItem for BindingEventItem<I, W> {
    type Instruments = I;
    type File<'f> = IndexedFile<'f, I>;
    type Relation = BindingEvent;

    ryo_language::fills! {
        method BindingEventItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut ryo_language::Dictionary,
            rows: &mut impl ryo_language::Rows<<Self::Relation as ryo_language::RelationsItem>::Row>,
        ) {
            self.bindings.binding_event_rows(file, words, rows);
        }
    }
}
