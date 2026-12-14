//! The `scope` relation of the language: the module of a file, and a function, a class, a lambda or a comprehension, each under the
//! scope that encloses it, the module's for the outermost; the module encloses itself.

use crate::domain::keyed_rows::interface::KeyedRows as _;
use crate::domain::lexical_facts::interface::WriteLexicalFacts as _;
use crate::types::IndexedFile;

/// Reads the `scope` rows of one Python file from its syntax tree.
pub(super) struct ScopeItem<I> {
    /// Recorder selected by the worker.
    instruments: I,
}

impl<I> ScopeItem<I> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: ryo_language::Instruments> ryo_language::FillItem for ScopeItem<I> {
    type Instruments = I;
    type File<'f> = IndexedFile<'f, I>;
    type Relation = ryo_language::Scope;

    ryo_language::fills! {
        method ScopeItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            _words: &mut ryo_language::Dictionary<I>,
            rows: &mut impl ryo_language::Rows<<Self::Relation as ryo_language::RelationsItem>::Row>,
        ) {
            file.lexical.scope_rows(file, rows);
        }
    }
}

impl<I: ryo_language::Instruments> ryo_language::KeyedFillItem for ScopeItem<I> {
    ryo_language::fills! {
        method ScopeItem, self, kit = &self.instruments;
        keys(ryo_language::Scope);
        key(ryo_language::Column::Scope(ryo_language::ScopeColumn::Child)) |file, _words, key, rows| {
            file.keyed.scope_rows_of(file, key, rows);
        }
    }
}
