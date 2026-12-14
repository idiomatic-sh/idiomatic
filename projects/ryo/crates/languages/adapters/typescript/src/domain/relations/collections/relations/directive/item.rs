//! TypeScript `directive` rows: the directives of a prologue, by the word between their quotes.

use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::prologues::interface::Prologues as _;
use crate::domain::prologues::service::ProloguesService;
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};

/// Reads the `directive` rows of one TypeScript file from its syntax tree.
pub(super) struct DirectiveItem<I> {
    /// Recorder selected by the worker.
    instruments: I,
}

impl<I> DirectiveItem<I> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

// The engine fills `directive` from the walked file: every row of the file, once.
impl<I> FillItem for DirectiveItem<I>
where
    I: Instruments,
{
    type Instruments = I;
    type Relation = ryo_language::Directive;
    type File<'f> = TypeScriptFile<'f, I>;

    ryo_language::fills! {
        method DirectiveItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut Dictionary<I>,
            rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
        ) {
            ProloguesService::new(kit).directive_rows(file, words, rows);
        }
    }
}
