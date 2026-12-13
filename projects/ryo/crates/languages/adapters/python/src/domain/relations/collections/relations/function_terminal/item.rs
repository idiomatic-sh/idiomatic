//! Read one terminal outcome for every visible function definition.
use super::constants::INCOMPLETE;
use crate::domain::relations::types::PythonFile;
use crate::domain::terminal_facts::interface::TerminalFacts as _;

/// Reads one terminal outcome for each visible function.
pub(crate) struct FunctionTerminalItem<I>(core::marker::PhantomData<I>);

// The engine fills `function-terminal` from the walked file: every row of the file, once.
ryo_language::fills! {
    FunctionTerminalItem<I> => ryo_language::FunctionTerminal, file('f, PythonFile<'f, I>) |file, words, rows| {
        if file.syntax.completeness.syntax == ryo_language::SyntaxCompleteness::Incomplete {
            rows.partial(ryo_language::ReportText::from(INCOMPLETE), ryo_language::Missing::Any);
        }
        let memo = &mut file.model.words.get_mut().fixed;
        file.terminals.rows(&file.syntax,words,memo,rows);
    }
}
