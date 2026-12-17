//! The `model_definitions` concept's interface.
use super::types::{
    DefinitionCode, DefinitionModel, DefinitionWord, NameDefinition, PlacedParameter, Routing,
};
use crate::domain::model_declarations::interface::BindingScopesServicePort;
use crate::domain::model_lexical::interface::ModelLexicalServicePort;
use crate::domain::model_lexical::types::{LexicalModel, TypedTree};
use crate::domain::model_names::interface::FindNameServicePort;
use crate::domain::model_names::types::{NameCode, NameTable};
use ruff_python_ast::{Alias, AnyNodeRef, Identifier};
use ryo_language::DeclarationKind;
use ryo_language::Instruments;
use ryo_language::Position;

/// The `model_definitions` concept interface.
pub(crate) trait ModelDefinitionsServicePort: DefinitionRulesServicePort {
    /// Whole-file traversal bound to a caller-selected lookup at composition.
    type Pass<L:ModelLexicalServicePort+Clone+Send+Sync,B:BindingScopesServicePort+Clone+Send+Sync,N:FindNameServicePort+Clone+Send+Sync,I:Instruments>:From<(L,B,N,I)>+BuildDefinitionsServicePort+Clone+Send+Sync;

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
pub(crate) trait BuildDefinitionsServicePort {
    /// Builds the definitions part of the model for one file, from its lexical part.
    fn build(
        &self,
        model: &mut DefinitionModel,
        lexical: &LexicalModel,
        names: &NameTable,
        tree: TypedTree<'_, '_>,
    );
}

/// Definition forms recognized when indexing the file's binders.
pub(crate) trait DefinitionRulesServicePort {
    /// A definition named by the identifier `identifier`, owned by the namespace the node `at` binds in.
    fn named(
        &self,
        lexical: &LexicalModel,
        tree: TypedTree<'_, '_>,
        at: Position,
        identifier: &Identifier,
        kind: DeclarationKind,
        word: DefinitionWord,
    ) -> NameDefinition;
    /// How the parameter `at` takes its argument, and the callable it belongs to.
    fn placed(
        &self,
        lexical: &LexicalModel,
        tree: TypedTree<'_, '_>,
        at: Position,
    ) -> Option<PlacedParameter>;
    /// The definition a type parameter makes: its owner is the definition the parameters belong to.
    fn type_parameter(
        &self,
        lexical: &LexicalModel,
        tree: TypedTree<'_, '_>,
        at: Position,
        identifier: &Identifier,
        word: DefinitionWord,
    ) -> NameDefinition;
    /// The definition an imported name makes: `import a.b` binds `a`, an `as` binds its name, `*` binds names unknown here.
    fn imported(
        &self,
        lexical: &LexicalModel,
        names: &NameTable,
        tree: TypedTree<'_, '_>,
        at: Position,
        alias: &Alias,
    ) -> Option<NameDefinition>;
    /// The definition made by a pattern capture or PEP 695 type parameter node, when `node` is one.
    fn pattern_or_type_param_definition(
        &self,
        lexical: &LexicalModel,
        tree: TypedTree<'_, '_>,
        at: Position,
        node: AnyNodeRef<'_>,
    ) -> Option<NameDefinition>;
    /// The definition the node `at` makes, when it makes one.
    fn definition(
        &self,
        lexical: &LexicalModel,
        names: &NameTable,
        tree: TypedTree<'_, '_>,
        at: Position,
    ) -> Option<NameDefinition>;
}
