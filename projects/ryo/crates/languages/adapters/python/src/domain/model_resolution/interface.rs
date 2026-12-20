//! The `model_resolution` concept's interface.
use super::types::{OriginProof, ResolutionModel, ResolvedBinding};
use crate::domain::model_definitions::types::DefinitionModel;
use crate::domain::model_lexical::interface::ModelLexicalServicePort;
use crate::domain::model_lexical::types::{LexicalModel, TypedTree};
use crate::domain::model_names::types::{NameCode, NameTable};
use ryo_language::Instruments;
use ryo_language::Position;

/// The `model_resolution` concept interface.
pub(crate) trait ModelResolutionServicePort: ResolveNameServicePort {
    /// Whole-file traversal bound to a caller-selected lookup at composition.
    type Pass<L:ModelLexicalServicePort+Clone+Send+Sync,B:ResolveNameServicePort+Clone+Send+Sync,I:Instruments>:From<(L,B,I)>+BuildResolutionServicePort+Clone+Send+Sync;

    /// The definition the name expression `at` resolves to, when it is read and resolves to one.
    #[must_use = "returns a value that should be used by the caller"]
    fn resolved_at(&self, model: &ResolutionModel, at: Position) -> ResolvedBinding;

    /// Whether the origin of the name `name` read at `at`, resolved to `binding`, is proven: a wildcard import or a deletion between
    /// the definition and the read leaves it unproven.
    #[must_use = "returns a value that should be used by the caller"]
    fn proof_of(
        &self,
        model: &DefinitionModel,
        lexical: &LexicalModel,
        names: &NameTable,
        at: Position,
        name: NameCode,
        binding: ResolvedBinding,
    ) -> OriginProof;
}

/// Builds the file's resolution model.
pub(crate) trait BuildResolutionServicePort {
    /// Resolves every name expression of the file that is read.
    fn build(
        &self,
        model: &mut ResolutionModel,
        definitions: &DefinitionModel,
        lexical: &LexicalModel,
        tree: TypedTree<'_, '_>,
    );
}

/// Lookup needed by whole-file resolution builders.
pub(crate) trait ResolveNameServicePort {
    /// The one definition the name `name` read at `at` resolves to, by the static rule this file's header states.
    #[must_use = "returns a value that should be used by the caller"]
    fn resolve(
        &self,
        model: &DefinitionModel,
        lexical: &LexicalModel,
        tree: TypedTree<'_, '_>,
        at: Position,
        name: NameCode,
    ) -> ResolvedBinding;
}
