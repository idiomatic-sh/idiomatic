//! The `terminal_facts` concept's interface.
use super::types::{AlternativeCoverage, Ending};
use crate::domain::model_names::types::FixedWords;
use crate::domain::node::types::SyntaxFile;
use crate::domain::terminal_flow::types::TerminalOutcome;
use ruff_python_ast::{Stmt, StmtFunctionDef, StmtTry};
use ryo_language::Dictionary;
use ryo_language::FunctionTerminalRow;
use ryo_language::Instruments;
use ryo_language::NameText;
use ryo_language::RowsServicePort as Rows;

/// The `terminal_facts` concept interface.
pub(crate) trait TerminalFactsServicePort: StatementFlowServicePort {
    /// The observer shared by projections of this worker.
    type Recorder: Instruments;
    /// Borrow the selected observer.
    fn instruments(&self) -> &Self::Recorder;

    /// How the body of a function ends, as the relation names it: `implicit` when it falls off its end, `raise`,
    /// `return-or-raise`, or `conditional-return` when one path returns and another falls off.
    #[must_use = "returns a value that should be used by the caller"]
    fn outcome(&self, function: &StmtFunctionDef) -> NameText<'static>;

    /// Attach the selected row destination to this statement reader.
    type Output<'a, O: Rows<FunctionTerminalRow> + 'a>: From<(&'a Self, &'a mut O)>
        + TerminalRowsServicePort
    where
        Self: 'a;
}
/// A relation projection with a bound destination.
pub(crate) trait TerminalRowsServicePort {
    /// Write the outcomes of all visible functions in declaration-kind order.
    fn rows(&mut self, file: &SyntaxFile<'_>, words: &mut Dictionary, memo: &mut FixedWords);
}

/// Read the parser's statements with one bound outcome algebra.
pub(crate) trait StatementFlowServicePort {
    /// How a run of statements ends: the sequence of its statements' outcomes, implicit when none ends it, and whether a `break`
    /// leaves the loop around it before a `return` or a `raise` stands in its way.
    fn run_ending(&self, statements: &[Stmt]) -> Ending;

    /// What alternatives end as: their joined outcome when one of them always runs, a conditional return when one of them returns,
    /// nothing otherwise.
    fn settled(&self, coverage: AlternativeCoverage, joined: TerminalOutcome) -> TerminalOutcome;

    /// How a `try` statement ends.
    fn try_ending(&self, statement: &StmtTry) -> Ending;

    /// How a loop with this body and this `else` ends.
    fn loop_ending(&self, body: &[Stmt], orelse: &[Stmt]) -> Ending;

    /// How one statement ends. A definition ends nothing of the body it stands in.
    fn ending(&self, statement: &Stmt) -> Ending;
}
