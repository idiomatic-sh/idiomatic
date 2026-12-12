//! The `model_definitions` concept's interface.

use super::types::{DefinitionCode, DefinitionModel, NameDefinition, Routing};
use crate::domain::model_lexical::types::{LexicalModel, TypedTree};
use crate::domain::model_names::types::{NameCode, NameTable};
use ryo_language::Position;

/// The `model_definitions` concept interface.
pub(crate) trait ModelDefinitions {
    /// Bound whole-file operations.
    type Builder<I: ryo_language::Instruments>: BuildDefinitions;

    /// Bind the provider's measuring kit at link time.
    fn builder<I>(&self, instruments: I) -> Self::Builder<I>
    where
        I: ryo_language::Instruments;

    /// The definition of the node `at`, when it defines a name.
    #[must_use = "returns a value that should be used by the caller"]
    fn definition_of<'a>(
        &self,
        model: &'a DefinitionModel,
        at: Position,
    ) -> Option<&'a NameDefinition>;

    /// Routes each `nonlocal` name to the function that binds it, once the definitions are known, and re-routes the deletions
    /// of the names it moves. Answers whether any name moved off the nearest function around its scope: the definitions are then
    /// to be built again.
    fn routed(
        &self,
        model: &mut LexicalModel,
        definitions: &DefinitionModel,
        tree: TypedTree<'_, '_>,
    ) -> Routing;

    /// The definitions of the name `name` in the namespace of `owner`, in source order.
    #[must_use = "returns a value that should be used by the caller"]
    fn definitions_of<'a>(
        &self,
        model: &'a DefinitionModel,
        owner: Position,
        name: NameCode,
    ) -> &'a [DefinitionCode];

    /// Where the definition `code` is.
    fn place_of(&self, model: &DefinitionModel, code: DefinitionCode) -> Position;
}

/// Builds the file's definitions model.
pub(crate) trait BuildDefinitions {
    /// Builds the definitions part of the model for one file, from its lexical part.
    fn build(
        &self,
        model: &mut DefinitionModel,
        lexical: &LexicalModel,
        names: &NameTable,
        tree: TypedTree<'_, '_>,
    );
}
