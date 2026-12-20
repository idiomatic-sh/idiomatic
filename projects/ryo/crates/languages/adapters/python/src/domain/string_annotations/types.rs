//! The types of the `string_annotations` concept: what a typing form is asked for, and the imports of a file that can name one.

use crate::domain::model_lexical::types::TypedTree;
use crate::domain::model_view::types::QualifiedPath;
use crate::domain::model_view::types::{Built, FormImports, SemanticModel};
use ryo_language::Position;

/// What asks for the typing form of an expression: the forms it tells apart differ.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FormUse {
    /// The object of a subscription: `Literal`, `Annotated` and the generic classes read their operands differently.
    Subscripted,
    /// The callee of a call: `cast`, `NewType` and `TypeVar` read some of their arguments as types.
    Called,
    /// The annotation of an annotated assignment: `TypeAlias` makes the value a type.
    Annotating,
}

/// What a string's type context is decided through: the tree, the imports that can name a form, and the model, built the first
/// time a name has to be resolved.
#[derive(Debug)]
pub(crate) struct FormSource<'s, 't, 'a> {
    /// The tree.
    pub tree: TypedTree<'t, 'a>,
    /// The imports of the file that can name a typing form.
    pub imports: &'s FormImports,
    /// The model of the file.
    pub model: &'s mut SemanticModel,
    /// The parts of the model built for the tree in hand.
    pub built: &'s mut Built,
    /// The qualified name in hand.
    pub path: &'s mut QualifiedPath,
}

/// Whether a name can name a typing form.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FormNaming {
    /// An import of the file brings the name from a module with such forms, or it is a builtin generic class.
    Possible,
    /// Nothing brings it: it is no form, whatever it resolves to.
    Impossible,
}

/// Reusable list of string-literal host positions classified as type expressions.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct HostPositions(pub Vec<Position>);

impl std::ops::Deref for HostPositions {
    type Target = Vec<Position>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl std::ops::DerefMut for HostPositions {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}
