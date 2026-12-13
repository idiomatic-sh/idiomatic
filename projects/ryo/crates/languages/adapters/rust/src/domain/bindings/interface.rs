//! Contract for the `bindings` domain concept.

use super::types::{Annotated, Binding, BindingSpread, Constness, LetPattern, PossibleConstant};
use ryo_language::Tree;

/// Operations provided by the `bindings` domain concept.
pub(crate) trait ReadBindings {
    /// The `NAME` node a `let` or a parameter at `owner` binds: its pattern is one name, and not a
    /// destructuring or a wildcard.
    fn bound_name(
        &self,
        tree: &Tree<'_>,
        owner: ryo_language::Position,
    ) -> Option<ryo_language::Position>;

    /// Whether the name pattern at `at` is nested in the pattern of a `let`, and not the whole pattern: it binds one of the names a
    /// destructuring `let` binds.
    fn in_let_pattern(&self, tree: &Tree<'_>, at: ryo_language::Position) -> LetPattern;

    /// Whether the name node at `name` starts as a constant, a unit struct or a variant is written: such a name in a pattern may be one
    /// of those and not a binding, which the syntax alone does not say.
    fn looks_like_constant(&self, tree: &Tree<'_>, name: ryo_language::Position) -> Constness;

    /// The value a single-name `let` at `at` binds, when it is a string literal.
    fn assigned_string(
        &self,
        tree: &Tree<'_>,
        at: ryo_language::Position,
    ) -> Option<ryo_language::Position>;

    /// Whether the element at `at` is a name in a destructuring `let` that starts as a constant does: it may be one, and then it binds
    /// nothing.
    fn names_a_possible_constant(
        &self,
        tree: &Tree<'_>,
        at: ryo_language::Position,
    ) -> PossibleConstant;

    /// The receiver and the parameters of the parameter list at `list`, in order.
    fn parameters_of<'a>(
        &'a self,
        tree: &'a Tree<'a>,
        list: ryo_language::Position,
    ) -> impl Iterator<Item = ryo_language::Position> + 'a;

    /// How many arguments the parameter at `parameter` takes: the arguments left over when it is written `...`, else one.
    fn spread(&self, tree: &Tree<'_>, parameter: ryo_language::Position) -> BindingSpread;

    /// What the parameter at `parameter` binds.
    fn binding_of(&self, tree: &Tree<'_>, parameter: ryo_language::Position) -> Binding;

    /// The types the element at `at` annotates, each with what it annotates.
    fn annotations<'a>(
        &'a self,
        tree: &'a Tree<'a>,
        at: ryo_language::Position,
    ) -> impl Iterator<Item = Annotated> + 'a;
}

/// Stream bindings in source order, one relation per request.
pub(crate) trait Bindings: ReadBindings {
    /// Parameters in binding order, with a receiver first when present.
    fn parameter_rows(
        &self,
        file: crate::domain::file_view::types::FileParts<'_>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::ParameterRow>,
    );
    /// Written type annotations for bindings and return types.
    fn annotates_rows(
        &self,
        file: crate::domain::file_view::types::FileParts<'_>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::AnnotatesRow>,
    );
    /// Direct assignments of string literals to names.
    fn assigns_rows(
        &self,
        file: crate::domain::file_view::types::FileParts<'_>,
        words: &mut ryo_language::Dictionary<impl ryo_language::Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::AssignsRow>,
    );
}
