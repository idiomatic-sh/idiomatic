//! The `binding_resolution` relation of the language: binding events resolving each read in Python control flow.

use crate::domain::binding_facts::interface::WriteBindingFacts as _;
use crate::types::IndexedFile;

/// Reads the `binding_resolution` rows of one Python file from its syntax tree.
pub(super) struct BindingResolutionItem<I> {
    /// Recorder selected by the worker.
    instruments: I,
}

impl<I> BindingResolutionItem<I> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: ryo_language::Instruments> ryo_language::FillItem for BindingResolutionItem<I> {
    type Instruments = I;
    type File<'f> = IndexedFile<'f, I>;
    type Relation = ryo_language::BindingResolution;

    ryo_language::fills! {
        method BindingResolutionItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut ryo_language::Dictionary<I>,
            rows: &mut impl ryo_language::Rows<<Self::Relation as ryo_language::RelationsItem>::Row>,
        ) {
            file.bindings.binding_resolution_rows(file, words, rows);
        }
    }
}
