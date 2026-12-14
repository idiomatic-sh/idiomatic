//! TypeScript scope rows from its standard syntax tree.

use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::scopes::interface::{Scopes as _, WriteScopes as _};
use crate::domain::scopes::service::ScopesService;
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};

/// Reads the `scope` rows of one TypeScript file from its syntax tree.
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

// The engine fills `scope` from the walked file: every row of the file, once.
impl<I> FillItem for ScopeItem<I>
where
    I: Instruments,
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
            ScopesService.writer(kit).scope_rows(file, rows);
        }
    }
}
