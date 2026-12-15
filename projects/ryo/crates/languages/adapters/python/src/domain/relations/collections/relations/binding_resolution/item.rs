//! The `binding_resolution` relation of the language: binding events resolving each read in Python control flow.
use crate::domain::binding_facts::interface::BindingFactsServicePort;
use crate::types::IndexedFile;
use ryo_language::{BindingResolution, FillItem, Instruments};
use std::sync::Arc;

/// Reads the `binding_resolution` rows of one Python file from its syntax tree.
pub(super) struct BindingResolutionItem<I, W> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Whole-file projection.
    bindings: Arc<W>,
}

impl<I, W> BindingResolutionItem<I, W> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I, bindings: Arc<W>) -> Self {
        Self {
            instruments,
            bindings,
        }
    }
}

impl<I: Instruments, W: BindingFactsServicePort> FillItem for BindingResolutionItem<I, W> {
    type Instruments = I;
    type File<'f> = IndexedFile<'f, I>;
    type Relation = BindingResolution;

    ryo_language::fills! {
        method BindingResolutionItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut ryo_language::Dictionary,
            rows: &mut impl ryo_language::Rows<<Self::Relation as ryo_language::RelationsItem>::Row>,
        ) {
            self.bindings.binding_resolution_rows(file, words, rows);
        }
    }
}
