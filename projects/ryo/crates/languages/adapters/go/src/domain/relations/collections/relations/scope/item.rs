//! The `scope` relation of the language: the file, and each function, method and function literal, each under the scope that
//! encloses it, the file's for the outermost; the file encloses itself. A `go.mod` is a file of the module too, and encloses itself.

use crate::domain::scopes::interface::Scopes as _;
use crate::domain::scopes::interface::WriteScopes as _;
use crate::domain::scopes::service::ScopesService;
use ryo_language::FillItem;
use ryo_language::Scope;

/// The reader the `parse` contract hands the `scope` relation to, which reads its rows from a file's tree.
pub(super) struct ScopeItem<I> {
    /// Worker recorder.
    instruments: I,
}
impl<I> ScopeItem<I> {
    /// Bind the worker inputs.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: ryo_language::Instruments> FillItem for ScopeItem<I> {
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
            ScopesService.writer(&self.instruments).scope_rows(&file.tree, rows);
        }
    }
}
