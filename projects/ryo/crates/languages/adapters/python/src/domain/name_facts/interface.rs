//! The `name_facts` concept's interface.
use super::types::{
    ClassBaseOutcome, DecorationMatch, ImportedNameMatch, ParameterPlaceMatch, PassedName,
};
use crate::domain::model::types::TextBuffer;
use crate::domain::node::types::SyntaxFile;
use crate::domain::unresolved_names::types::Dottedness;
use ruff_python_ast::Expr;
use ryo_language::CallArgumentRow;
use ryo_language::Dictionary;
use ryo_language::Instruments;
use ryo_language::Integer;
use ryo_language::Position;
use ryo_language::RowsServicePort as Rows;

/// The `name_facts` concept interface.
pub(crate) trait NameSyntaxServicePort {
    /// Writes the dotted name a name or an attribute chain writes after what `dotted_name` holds; says whether the expression is one.
    fn dotted(&self, expression: &Expr, dotted_name: &mut TextBuffer) -> Dottedness;

    /// Why a class base names no class a file states, or resolved when `dotted_name` now holds the dotted name it writes: a starred base
    /// and a base subscripted by a number name none; a subscripted base names what it subscripts.
    fn base(&self, expression: &Expr, dotted_name: &mut TextBuffer) -> ClassBaseOutcome;

    /// The name an argument hands on: the one name it writes, behind any stars; not a simple name when it is anything else.
    #[must_use = "returns a value that should be used by the caller"]
    fn passed<'a>(&self, argument: &'a Expr) -> PassedName<'a>;
}

/// Stream the requested facts in syntax order.
pub(crate) trait NameFactsServicePort: NameSyntaxServicePort {
    /// The observer shared by projections of this worker.
    type Recorder: Instruments;
    /// Borrow the selected observer.
    fn instruments(&self) -> &Self::Recorder;

    /// How the parameter at `id` takes its argument, its place among the parameters of its callable, and the callable: not a parameter
    /// for a node that is no parameter of a parameter list.
    #[must_use = "returns a value that should be used by the caller"]
    fn parameter_place(&self, file: &SyntaxFile<'_>, id: Position) -> ParameterPlaceMatch;

    /// The place of the decorator at `id` among the decorators of its definition, from zero.
    #[must_use = "returns a value that should be used by the caller"]
    fn decorator_ordinal(&self, file: &SyntaxFile<'_>, id: Position) -> Integer;

    /// What the alias at `id` binds and imports, written into `names`: `import a.b` binds `a` and imports `a.b`; `from .m import n as
    /// k` binds `k` and imports `.m.n`; `from m import *` binds names no file states and imports `m`. Not an import alias for any other node.
    fn imported<'b>(
        &self,
        file: &SyntaxFile<'_>,
        id: Position,
        names: &'b mut TextBuffer,
    ) -> ImportedNameMatch<'b>;

    /// What the decorator at `id` names and is called with, written into `names`: the dotted name it writes or calls, and the text
    /// between the parentheses of its call. Not a decorator for any other node.
    fn decoration<'b>(
        &self,
        file: &SyntaxFile<'_>,
        id: Position,
        names: &'b mut TextBuffer,
    ) -> DecorationMatch<'b>;

    /// Keep the output borrowed only for the active query.
    type Arguments<'a, O: Rows<CallArgumentRow> + 'a>: From<(&'a Self, &'a mut O)>
        + CallArgumentServicePort
    where
        Self: 'a;
}

/// Argument rows for a selected syntax file and destination.
pub(crate) trait CallArgumentServicePort {
    /// Emit the complete result of one file request.
    fn call_argument_rows(&mut self, syntax: &SyntaxFile<'_>, words: &mut Dictionary);
}
