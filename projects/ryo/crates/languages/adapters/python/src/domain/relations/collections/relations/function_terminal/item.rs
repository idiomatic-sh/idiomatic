//! Read one terminal outcome for every visible function definition.
use super::constants::INCOMPLETE;
use crate::domain::terminal_facts::interface::TerminalFacts as _;
use crate::types::IndexedFile;

/// Reads one terminal outcome for each visible function.
pub(super) struct FunctionTerminalItem<I> {
    /// Recorder selected by the worker.
    instruments: I,
}

impl<I> FunctionTerminalItem<I> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

// The engine fills `function-terminal` from the walked file: every row of the file, once.
impl<I: ryo_language::Instruments> ryo_language::FillItem for FunctionTerminalItem<I> {
    type Instruments = I;
    type File<'f> = IndexedFile<'f, I>;
    type Relation = ryo_language::FunctionTerminal;

    ryo_language::fills! {
        method FunctionTerminalItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            words: &mut ryo_language::Dictionary<I>,
            rows: &mut impl ryo_language::Rows<<Self::Relation as ryo_language::RelationsItem>::Row>,
        ) {
            if file.syntax.completeness.syntax == ryo_language::SyntaxCompleteness::Incomplete {
                rows.partial(ryo_language::ReportText::from(INCOMPLETE), ryo_language::Missing::Any);
            }
            let memo = &mut file.model.words.get_mut().fixed;
            file.terminals.rows(&file.syntax,words,memo,rows);
        }
    }
}
