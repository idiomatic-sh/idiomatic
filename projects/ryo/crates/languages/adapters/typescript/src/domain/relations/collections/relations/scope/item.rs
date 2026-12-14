//! TypeScript scope rows from its standard syntax tree.

use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::scopes::interface::ScopesServicePort;
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};

/// Reads the `scope` rows of one TypeScript file from its syntax tree.
pub(super) struct ScopeItem<I, L> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Worker-bound scopes operations.
    scopes: L,
}

impl<I, L> ScopeItem<I, L> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I, scopes: L) -> Self {
        Self {
            instruments,
            scopes,
        }
    }
}

// The engine fills `scope` from the walked file: every row of the file, once.
impl<I, L> FillItem for ScopeItem<I, L>
where
    I: Instruments,
    L: ScopesServicePort<Instruments = I>,
{
    type Instruments = I;
    type Relation = ryo_language::Scope;
    type File<'f> = TypeScriptFile<'f, I>;

    ryo_language::fills! {
        method ScopeItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            _words: &mut Dictionary<I>,
            rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
        ) {
            self.scopes.scope_rows(file, rows);
        }
    }
}
