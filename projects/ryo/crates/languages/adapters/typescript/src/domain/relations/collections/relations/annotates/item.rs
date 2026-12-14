//! TypeScript annotates rows.

use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::name_facts::interface::NameFactsServicePort;
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};

/// Reads the `annotates` rows of one TypeScript file from its syntax tree.
pub(super) struct AnnotatesItem<I, N> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Worker-bound name facts operations.
    names: N,
}

impl<I, N> AnnotatesItem<I, N> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I, names: N) -> Self {
        Self { instruments, names }
    }
}

// The engine fills `annotates` from the walked file: every row of the file, once.
impl<I, N> FillItem for AnnotatesItem<I, N>
where
    I: Instruments,
    N: NameFactsServicePort<Instruments = I>,
{
    type Instruments = I;
    type Relation = ryo_language::Annotates;
    type File<'f> = TypeScriptFile<'f, I>;

    ryo_language::fills! {
        method AnnotatesItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut Dictionary<I>,
            rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
        ) {
            self.names.annotates_rows(file, words, rows);
        }
    }
}
