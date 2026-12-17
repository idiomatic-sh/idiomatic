//! Read one terminal outcome for every visible function definition.
use super::constants::INCOMPLETE;
use crate::domain::model_view::types::PythonFile;
use crate::domain::terminal_facts::interface::{
    TerminalFactsServicePort, TerminalRowsServicePort as _,
};
use ryo_language::FunctionTerminal;

/// Reads one terminal outcome for each visible function.
pub(super) struct FunctionTerminalItem<I, Voc> {
    /// Worker-selected facts operations.
    facts: Voc,
    /// Recorder selected by the worker.
    instruments: I,
}

impl<Voc: TerminalFactsServicePort + Send + Sync + 'static, I> FunctionTerminalItem<I, Voc> {
    /// Bind the reader at worker construction.
    pub(super) const fn new(facts: Voc, instruments: I) -> Self {
        Self { facts, instruments }
    }
}

// The engine fills `function-terminal` from the walked file: every row of the file, once.
ryo_language::fills! {
    FunctionTerminalItem<I, Voc: TerminalFactsServicePort> => FunctionTerminal, file<'f>(PythonFile<'f>) |file, words, rows, _kit, owner| {
            if file.syntax.completeness.syntax == ryo_language::author::types::SyntaxCompleteness::Incomplete {
                rows.partial(ryo_language::ReportText::from(INCOMPLETE), ryo_language::Missing::Any);
            }
            let memo = &mut file.model.words.get_mut().fixed;
            Voc::Output::from((&owner.facts,rows)).rows(&file.syntax,words,memo);
        }
}
