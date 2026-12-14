//! The parser's diagnostics, including malformed UTF-8, recovered syntax, and lazily computed
//! `oxc_semantic` early errors.

use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::TypeScriptFile;
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};

/// Reads the `syntax-error` rows of one TypeScript file from its syntax tree and lazy semantics.
pub(super) struct SyntaxErrorItem<I, V> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Worker-bound file view operations.
    views: V,
}

impl<I, V> SyntaxErrorItem<I, V> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I, views: V) -> Self {
        Self { instruments, views }
    }
}

// The engine fills `syntax-error` from the walked file: parser diagnostics plus semantic early errors.
impl<I, V> FillItem for SyntaxErrorItem<I, V>
where
    I: Instruments,
    V: FileViewServicePort<Instruments = I>,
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
            self.views.syntax_error_rows(file, words, rows);
        }
    }
}
