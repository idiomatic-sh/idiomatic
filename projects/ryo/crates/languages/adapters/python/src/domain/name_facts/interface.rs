//! The `name_facts` concept's interface.

use super::types::{Decoration, ImportedName};
use crate::domain::model::types::TextBuffer;
use crate::domain::name_facts::types::ParameterPlace;
use crate::domain::node::types::SyntaxFile;
use crate::domain::unresolved_names::types::{Dottedness, Unresolved};
use ruff_python_ast::Expr;
use ryo_language::{Integer, NameText, Position};

/// The `name_facts` concept interface.
pub(crate) trait NameFacts {
    /// Batch writer bound to the requesting worker.
    type Writer<'i, I: ryo_language::Instruments + 'i>: WriteNameFacts;

    /// Borrow the kit once for a complete file request.
    fn writer<'i, I>(&self, instruments: &'i I) -> Self::Writer<'i, I>
    where
        I: ryo_language::Instruments;

    /// Writes the dotted name a name or an attribute chain writes after what `dotted_name` holds; says whether the expression is one.
    fn dotted(&self, expression: &Expr, dotted_name: &mut TextBuffer) -> Dottedness;

    /// What the alias at `id` binds and imports, written into `names`: `import a.b` binds `a` and imports `a.b`; `from .m import n as
    /// k` binds `k` and imports `.m.n`; `from m import *` binds names no file states and imports `m`. None for any other node.
    fn imported<'b>(
        &self,
        file: &SyntaxFile<'_, impl ryo_language::Instruments>,
        id: Position,
        names: &'b mut TextBuffer,
    ) -> Option<ImportedName<'b>>;

    /// What the decorator at `id` names and is called with, written into `names`: the dotted name it writes or calls, and the text
    /// between the parentheses of its call. None for any other node.
    fn decoration<'b>(
        &self,
        file: &SyntaxFile<'_, impl ryo_language::Instruments>,
        id: Position,
        names: &'b mut TextBuffer,
    ) -> Option<Decoration<'b>>;

    /// Why a class base names no class a file states, or none when `dotted_name` now holds the dotted name it writes: a starred base
    /// and a base subscripted by a number name none; a subscripted base names what it subscripts.
    fn base(&self, expression: &Expr, dotted_name: &mut TextBuffer) -> Option<Unresolved>;

    /// The name an argument hands on: the one name it writes, behind any stars; none when it is anything else.
    #[must_use = "returns a value that should be used by the caller"]
    fn passed<'a>(&self, argument: &'a Expr) -> Option<NameText<'a>>;

    /// How the parameter at `id` takes its argument, its place among the parameters of its callable, and the callable: none for a node
    /// that is no parameter of a parameter list.
    #[must_use = "returns a value that should be used by the caller"]
    fn parameter_place(
        &self,
        file: &SyntaxFile<'_, impl ryo_language::Instruments>,
        id: Position,
    ) -> Option<ParameterPlace>;

    /// The place of the decorator at `id` among the decorators of its definition, from zero.
    #[must_use = "returns a value that should be used by the caller"]
    fn decorator_ordinal(
        &self,
        file: &SyntaxFile<'_, impl ryo_language::Instruments>,
        id: Position,
    ) -> Integer;
}

/// Stream the requested facts in syntax order.
pub(crate) trait WriteNameFacts {
    /// Emit the complete result of one file request.
    fn call_argument_rows(
        &self,
        syntax: &SyntaxFile<'_, impl ryo_language::Instruments>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::CallArgumentRow>,
    );
}
