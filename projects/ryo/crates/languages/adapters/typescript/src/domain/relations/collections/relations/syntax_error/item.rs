//! The parser's diagnostics, including malformed UTF-8, recovered syntax, and lazily computed
//! `oxc_semantic` early errors.

use crate::domain::file_view::interface::{FileView as _, WriteDiagnostics as _};
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::TypeScriptFile;
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};

/// Reads the `syntax-error` rows of one TypeScript file from its syntax tree and lazy semantics.
pub(super) struct SyntaxErrorItem<I> {
    /// Recorder selected by the worker.
    instruments: I,
}

impl<I> SyntaxErrorItem<I> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

// The engine fills `syntax-error` from the walked file: parser diagnostics plus semantic early errors.
impl<I> FillItem for SyntaxErrorItem<I>
where
    I: Instruments,
{
    type Instruments = I;
    type Relation = ryo_language::SyntaxError;
    type File<'f> = TypeScriptFile<'f, I>;

    ryo_language::fills! {
        method SyntaxErrorItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut Dictionary<I>,
            rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
        ) {
            FileViewService.diagnostics(kit).syntax_error_rows(file, words, rows);
        }
    }
}
