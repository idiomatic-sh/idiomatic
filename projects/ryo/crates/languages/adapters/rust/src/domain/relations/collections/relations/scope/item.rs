//! The `scope` relation of the language: the module of a file, the modules, `impl`s, traits and functions in it, each with the scope that
//! encloses it; the module of the file encloses itself.
use crate::domain::file_view::types::FileParts;
use crate::domain::scopes::interface::ScopesServicePort;

use ryo_language::Scope;

/// The reader implementing the `scope` relation's rows.
pub(super) struct ScopeItem<I, W> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Writer for this relation.
    writer: W,
}

impl<I, W> ScopeItem<I, W> {
    /// Bind the direct inputs for this reader at worker construction.
    pub(super) const fn new(instruments: I, writer: W) -> Self {
        Self {
            instruments,
            writer,
        }
    }
}

ryo_language::fills! {
    ScopeItem<I, W: ScopesServicePort> => Scope,
    file<'f>(FileParts<'f>) |file, _words, rows, _kit, owner| {
        for row in owner.writer.scope_rows(file) { rows.write(row); }

    }
}
