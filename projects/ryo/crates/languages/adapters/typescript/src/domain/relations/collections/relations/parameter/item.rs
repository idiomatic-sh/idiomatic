//! TypeScript parameter rows.

use crate::domain::file_view::types::TypeScriptFile;
use crate::domain::name_facts::interface::NameFactsServicePort;
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};

/// Reads the `parameter` rows of one TypeScript file from its syntax tree.
pub(super) struct ParameterItem<I, N> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Worker-bound name facts operations.
    names: N,
}

impl<I, N> ParameterItem<I, N> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I, names: N) -> Self {
        Self { instruments, names }
    }
}

// The engine fills `parameter` from the walked file: every row of the file, once.
impl<I, N> FillItem for ParameterItem<I, N>
where
    I: Instruments,
    N: NameFactsServicePort<Instruments = I>,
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
            self.names.parameter_rows(file, words, rows);
        }
    }
}
