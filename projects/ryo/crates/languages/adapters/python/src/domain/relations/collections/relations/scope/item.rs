//! The `scope` relation of the language: the module of a file, and a function, a class, a lambda or a comprehension, each under the
//! scope that encloses it, the module's for the outermost; the module encloses itself.

use crate::domain::keyed_rows::interface::KeyedRowsServicePort;
use crate::domain::lexical_facts::interface::LexicalFactsServicePort;
use crate::types::IndexedFile;

/// Reads the `scope` rows of one Python file from its syntax tree.
pub(super) struct ScopeItem<I, W, K> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Whole-file projection.
    lexical: std::sync::Arc<W>,
    /// Projection for a single key.
    keyed: std::sync::Arc<K>,
}

impl<I, W, K> ScopeItem<I, W, K> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(
        instruments: I,
        lexical: std::sync::Arc<W>,
        keyed: std::sync::Arc<K>,
    ) -> Self {
        Self {
            instruments,
            lexical,
            keyed,
        }
    }
}

impl<I: ryo_language::Instruments, W: LexicalFactsServicePort, K: KeyedRowsServicePort>
    ryo_language::FillItem for ScopeItem<I, W, K>
{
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
            self.lexical.scope_rows(file, rows);
        }
    }
}

impl<I: ryo_language::Instruments, W: LexicalFactsServicePort, K: KeyedRowsServicePort>
    ryo_language::KeyedFillItem for ScopeItem<I, W, K>
{
    ryo_language::fills! {
        method ScopeItem, self, kit = &self.instruments;
        keys(ryo_language::Scope);
        key(ryo_language::Column::Scope(ryo_language::ScopeColumn::Child)) |file, _words, key, rows| {
            self.keyed.scope_rows_of(file, key, rows);
        }
    }
}
