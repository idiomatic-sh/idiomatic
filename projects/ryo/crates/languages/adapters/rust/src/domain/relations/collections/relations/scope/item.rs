//! The `scope` relation of the language: the module of a file, the modules, `impl`s, traits and functions in it, each with the scope that
//! encloses it; the module of the file encloses itself.

use crate::domain::file_view::types::FileParts;
use crate::domain::scopes::interface::WriteScopes;
use ryo_language::{Dictionary, FillItem, Rows, Scope, ScopeRow};

/// The reader implementing the `scope` relation's rows.
pub(crate) struct ScopeItem<I, W> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Writer for this relation.
    writer: W,
}

impl<I, W> ScopeItem<I, W> {
    /// Bind the direct inputs for this reader at worker construction.
    pub(crate) const fn new(instruments: I, writer: W) -> Self {
        Self {
            instruments,
            writer,
        }
    }
}

impl<I: ryo_language::Instruments, W: WriteScopes> FillItem for ScopeItem<I, W> {
    type Instruments = I;
    type File<'a> = FileParts<'a>;
    type Relation = Scope;

    fn fill(
        &self,
        file: &mut Self::File<'_>,
        _words: &mut Dictionary<I>,
        rows: &mut impl Rows<ScopeRow>,
    ) {
        self.instruments.measure_component(
            ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ScopeItem.fill)
            )),
            &[],
            || {
                self.writer.scope_rows(file.into(), rows);
            },
        );
    }
}
