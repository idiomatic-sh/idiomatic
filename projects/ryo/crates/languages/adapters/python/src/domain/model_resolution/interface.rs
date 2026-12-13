//! The `model_resolution` concept's interface.

use super::types::{OriginProof, ResolutionModel};
use crate::domain::model_definitions::types::DefinitionModel;
use crate::domain::model_lexical::interface::ModelLexical;
use crate::domain::model_lexical::types::{LexicalModel, TypedTree};
use crate::domain::model_names::types::{NameCode, NameTable};
use ryo_language::Position;

/// The `model_resolution` concept interface.
pub(crate) trait ModelResolution: ResolveName {
    /// Whole-file resolution pass. Its lexical input selects reads and its resolver handles scope lookup.
    type Builder<I: ryo_language::Instruments, L: ModelLexical, R: ResolveName>: BuildResolution;

    /// The definition the name expression `at` resolves to, when it is read and resolves to one.
    #[must_use = "returns a value that should be used by the caller"]
    fn resolved_at(&self, model: &ResolutionModel, at: Position) -> Option<Position>;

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
        binding: Option<Position>,
    ) -> OriginProof;
}

/// Builds the file's resolution model.
pub(crate) trait BuildResolution {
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
pub(crate) trait ResolveName {
    /// The one definition the name `name` read at `at` resolves to, by the static rule this file's header states.
    #[must_use = "returns a value that should be used by the caller"]
    fn resolve(
        &self,
        model: &DefinitionModel,
        lexical: &LexicalModel,
        tree: TypedTree<'_, '_>,
        at: Position,
        name: NameCode,
    ) -> Option<Position>;
}
