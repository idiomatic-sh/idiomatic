//! The `terminal_facts` concept's interface.

use super::types::{AlternativeCoverage, Ending};
use crate::domain::terminal_flow::types::TerminalOutcome;
use ruff_python_ast::{Stmt, StmtFunctionDef, StmtTry};
use ryo_language::NameText;

/// The `terminal_facts` concept interface.
pub(crate) trait TerminalFacts {
    /// Selected statement fold.
    type Flow: StatementFlow;
    /// Borrow the selected fold for a function body.
    fn flow(&self) -> &Self::Flow;
    /// How the body of a function ends, as the relation names it: `implicit` when it falls off its end, `raise`,
    /// `return-or-raise`, or `conditional-return` when one path returns and another falls off.
    #[must_use = "returns a value that should be used by the caller"]
    fn outcome(&self, function: &StmtFunctionDef) -> NameText<'static>;

    /// Write the outcomes of all visible functions in declaration-kind order.
    fn rows(
        &self,
        file: &crate::domain::node_projection::types::SyntaxFile<
            '_,
            impl ryo_language::Instruments,
        >,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        memo: &mut crate::domain::model_names::types::FixedWords,
        rows: &mut impl ryo_language::Rows<ryo_language::FunctionTerminalRow>,
    );
}

/// Read the parser's statements with one bound outcome algebra.
pub(crate) trait StatementFlow {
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
