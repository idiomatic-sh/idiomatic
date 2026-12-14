//! The `model_view` concept's interface.

use super::types::{Built, ModelPart, ModelRead, SemanticModel};
use crate::domain::model_lexical::types::TypedTree;

/// The per-file view as the semantic fillers read it.
pub(crate) trait SemanticsAccess {
    /// Whole-file builder shared by the linked worker.
    type Builder: BuildModel;
    /// The file's model with at least `part` built: built by the first fill that asks, inside the walk's visit frame.
    fn semantics(
        &mut self,
        part: ModelPart,
    ) -> ModelRead<'_, <Self::Builder as BuildModel>::Instruments>;
}

/// The `model_view` concept interface.
pub(crate) trait ModelView {
    /// Reads the semantic model view for `part` through a per-file `SemanticsAccess` handle.
    fn read<'a, V>(
        &self,
        view: &'a mut V,
        part: ModelPart,
    ) -> ModelRead<'a, <V::Builder as BuildModel>::Instruments>
    where
        V: SemanticsAccess;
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

/// A worker-bound relation on an indexed Python file.
pub(crate) trait PythonFill<I: ryo_language::Instruments>
where
    ryo_language::CatalogMembership: From<[Self::Relation; 0]>,
{
    /// Relation supplied by this reader.
    type Relation: ryo_language::RelationsItem;
    /// Write all rows in source order.
    fn fill(
        &self,
        file: &mut <super::types::PythonWalk<I> as ryo_language::Fillers>::File<'_>,
        words: &mut ryo_language::Dictionary<I>,
        rows: &mut impl ryo_language::Rows<<Self::Relation as ryo_language::RelationsItem>::Row>,
    );
}
