//! The `model_view` concept's interface.

use super::types::{Built, ModelInput, ModelPart, ModelRead, SemanticModel};
use crate::domain::model_lexical::types::TypedTree;

/// The per-file view as the semantic fillers read it.
pub(crate) trait SemanticsAccess {
    /// Instrumentation of the borrowed file table.
    type Instruments: ryo_language::Instruments;
    /// Borrow the file data for a lazy request.
    fn input(&mut self) -> ModelInput<'_, Self::Instruments>;
}

/// The `model_view` concept interface.
pub(crate) trait ModelView {
    /// Build only the requested passes, then lend the resulting data to the writer.
    fn read<'v, I: ryo_language::Instruments>(
        &self,
        input: ModelInput<'v, I>,
        part: ModelPart,
    ) -> ModelRead<'v, I>;
}

/// Lazily materializes a whole-file model.
pub(crate) trait BuildModel {
    /// Kit selected at provider construction.
    type Instruments: ryo_language::Instruments;
    /// Builds the parts of `model` that `part` needs and `built` lacks, from the parser's own nodes: `tree` holds the node of each
    /// place with its parent and the end of its subtree, and each node's index is its place. It reads no node table, so the walk can
    /// ask it before its table is finished. Annotations are scheduled lazily when the model's language target defers them or the
    /// module postpones them. A list of the flow part by key is made by the first fill that asks for one key of it.
    fn built(
        &self,
        model: &mut SemanticModel,
        built: &mut Built,
        part: ModelPart,
        tree: TypedTree<'_, '_>,
    );
}
