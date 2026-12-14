//! TypeScript parameter rows.

use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::name_facts::interface::{NameFacts as _, WriteNameFacts as _};
use crate::domain::name_facts::service::NameFactsService;
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};

/// Reads the `parameter` rows of one TypeScript file from its syntax tree.
pub(super) struct ParameterItem<I> {
    /// Recorder selected by the worker.
    instruments: I,
}

impl<I> ParameterItem<I> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

// The engine fills `parameter` from the walked file: every row of the file, once.
impl<I> FillItem for ParameterItem<I>
where
    I: Instruments,
{
    type Instruments = I;
    type Relation = ryo_language::Parameter;
    type File<'f> = TypeScriptFile<'f, I>;

    ryo_language::fills! {
        method ParameterItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut Dictionary<I>,
            rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
        ) {
            NameFactsService.writer(kit).parameter_rows(file, words, rows);
        }
    }
}
