//! The `scope` relation of the language: the file, and each function, method and function literal, each under the scope that
//! encloses it, the file's for the outermost; the file encloses itself. A `go.mod` is a file of the module too, and encloses itself.

use crate::domain::scopes::interface::ScopesServicePort;
use ryo_language::FillItem;
use ryo_language::Scope;

/// The reader the `parse` contract hands the `scope` relation to, which reads its rows from a file's tree.
pub(super) struct ScopeItem<I, C> {
    /// Worker recorder.
    instruments: I,
    /// Bound scope writer.
    scopes: C,
}
impl<I, C> ScopeItem<I, C> {
    /// Bind the worker inputs.
    pub(super) const fn new(instruments: I, scopes: C) -> Self {
        Self {
            instruments,
            scopes,
        }
    }
}

impl<I: ryo_language::Instruments, C: ScopesServicePort + Send + Sync + 'static> FillItem
    for ScopeItem<I, C>
{
    type Instruments = I;
    type File<'a> = crate::domain::file_view::types::GoFile<'a, I>;
    type Relation = Scope;
    ryo_language::fills! {
        method ScopeItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            _words: &mut ryo_language::Dictionary<I>,
            rows: &mut impl ryo_language::Rows<ryo_language::ScopeRow>,
        ) {
            for row in self.scopes.scope_rows(&file.tree) { rows.write(row); }
        }
    }
}
