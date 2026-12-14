//! TypeScript `call_argument` rows: each argument of a call or `new`, by its place among the arguments.

use crate::domain::call_argument_reader::interface::CallArgumentReaderServicePort;
use crate::domain::file_view::types::TypeScriptFile;
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};

/// Reads the `call-argument` rows of one TypeScript file from its syntax tree.
pub(super) struct CallArgumentItem<I, A> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Worker-bound call argument reader operations.
    arguments: A,
}

impl<I, A> CallArgumentItem<I, A> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I, arguments: A) -> Self {
        Self {
            instruments,
            arguments,
        }
    }
}

// The engine fills `call-argument` from the walked file: every row of the file, once.
impl<I, A> FillItem for CallArgumentItem<I, A>
where
    I: Instruments,
    A: CallArgumentReaderServicePort<Instruments = I>,
{
    type Instruments = I;
    type Relation = ryo_language::CallArgument;
    type File<'f> = TypeScriptFile<'f, I>;

    ryo_language::fills! {
        method CallArgumentItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut Dictionary<I>,
            rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
        ) {
            self.arguments.call_argument_rows(file, words, rows);
        }
    }
}
