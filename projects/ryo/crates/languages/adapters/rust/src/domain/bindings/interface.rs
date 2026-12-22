//! Contract for the `bindings` domain concept.
use super::types::Annotated;
use super::types::AssignedString;
use super::types::Binding;
use super::types::BindingSpread;
use super::types::Constness;
use super::types::LetPattern;
use super::types::PossibleConstant;
use super::types::SingleBoundName;
use crate::domain::file_view::types::FileParts;
use ryo_language::AnnotatesRow;
use ryo_language::AssignsRow;
use ryo_language::Dictionary;
use ryo_language::ParameterRow;
use ryo_language::Position;

use crate::domain::file_view::types::RustTree;

/// Operations provided by the `bindings` domain concept.
pub(crate) trait BindingsServicePort {
    /// The `NAME` node a `let` or a parameter at `owner` binds: its pattern is one name, and not a
    /// destructuring or a wildcard.
    fn bound_name(&self, tree: &RustTree<'_>, owner: Position) -> SingleBoundName;

    /// Whether the name pattern at `at` is nested in the pattern of a `let`, and not the whole pattern: it binds one of the names a
    /// destructuring `let` binds.
    fn in_let_pattern(&self, tree: &RustTree<'_>, at: Position) -> LetPattern;

    /// Whether the name node at `name` starts as a constant, a unit struct or a variant is written: such a name in a pattern may be one
    /// of those and not a binding, which the syntax alone does not say.
    fn looks_like_constant(&self, tree: &RustTree<'_>, name: Position) -> Constness;

    /// The value a single-name `let` at `at` binds, when it is a string literal.
    fn assigned_string(&self, tree: &RustTree<'_>, at: Position) -> AssignedString;

    /// Whether the element at `at` is a name in a destructuring `let` that starts as a constant does: it may be one, and then it binds
    /// nothing.
    fn names_a_possible_constant(&self, tree: &RustTree<'_>, at: Position) -> PossibleConstant;

    /// The receiver and the parameters of the parameter list at `list`, in order.
    fn parameters_of<'a>(
        &'a self,
        tree: &'a RustTree<'a>,
        list: Position,
    ) -> impl Iterator<Item = Position> + 'a;

    /// How many arguments the parameter at `parameter` takes: the arguments left over when it is written `...`, else one.
    fn spread(&self, tree: &RustTree<'_>, parameter: Position) -> BindingSpread;

    /// What the parameter at `parameter` binds.
    fn binding_of(&self, tree: &RustTree<'_>, parameter: Position) -> Binding;

    /// The types the element at `at` annotates, each with what it annotates.
    fn annotations<'a>(
        &'a self,
        tree: &'a RustTree<'a>,
        at: Position,
    ) -> impl Iterator<Item = Annotated> + 'a;
    /// Parameters in binding order, with a receiver first when present.
    fn parameter_rows<'a>(
        &'a self,
        file: &'a mut FileParts<'_>,
        words: &'a mut Dictionary,
    ) -> impl Iterator<Item = ParameterRow> + 'a;
    /// Written type annotations for bindings and return types.
    fn annotates_rows<'a>(
        &'a self,
        file: &'a mut FileParts<'_>,
        words: &'a mut Dictionary,
    ) -> impl Iterator<Item = AnnotatesRow> + 'a;
    /// Direct assignments of string literals to names.
    fn assigns_rows(&self, file: &mut FileParts<'_>) -> impl Iterator<Item = AssignsRow>;
}
