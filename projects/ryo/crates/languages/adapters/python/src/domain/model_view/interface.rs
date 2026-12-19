//! The `model_view` concept's interface.

use super::types::{Built, ModelPart, ModelRead, PythonFile, SemanticModel};
use crate::domain::model_lexical::types::TypedTree;
use ryo_language::Instruments as InstrumentsPort;

use crate::domain::model_flow::interface::FlowIndexServicePort;
/// The `model_view` concept interface.
pub(crate) trait ModelViewServicePort {
    /// Read keyed subsets of the flow data using its original ordering.
    fn index(&self) -> &impl FlowIndexServicePort;
    /// Materialize only the selected semantic stage and borrow the resulting view.
    fn read<'a>(&self, file: &'a mut PythonFile<'_>, part: ModelPart) -> ModelRead<'a>;
    /// Kit selected at provider construction.
    type Instruments: InstrumentsPort;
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

/// Ordered passes that determine the bindings visible in a file.
pub(crate) struct BindingPasses<L, C, D, R> {
    /// Index lexical scopes and names.
    pub(crate) lexical: L,
    /// Locate declarations in those scopes.
    pub(crate) declarations: C,
    /// Map declarations to definitions.
    pub(crate) definitions: D,
    /// Resolve references against definitions.
    pub(crate) resolution: R,
}
