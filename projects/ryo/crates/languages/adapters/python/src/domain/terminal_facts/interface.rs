//! The `terminal_facts` concept's interface.

use ruff_python_ast::StmtFunctionDef;
use ryo_language::NameText;

/// The `terminal_facts` concept interface.
pub(crate) trait TerminalFacts {
    /// How the body of a function ends, as the relation names it: `implicit` when it falls off its end, `raise`,
    /// `return-or-raise`, or `conditional-return` when one path returns and another falls off.
    #[must_use = "returns a value that should be used by the caller"]
    fn outcome(&self, function: &StmtFunctionDef) -> NameText<'static>;
}
