//! The `annotation_evaluation` concept's interface.

use super::types::{AnnotationScratch, EvaluationRow, FutureAnnotationsFlag, Target};
use crate::domain::node::interface::NodeIndexServicePort;
use crate::domain::standard_library::types::TargetVersion;
use ryo_language::FileColumns;
use ryo_language::Flag;
use ryo_language::Instruments;
use ryo_language::Position;

/// The `annotation_evaluation` concept interface.
pub(crate) trait AnnotationEvaluationServicePort {
    /// Measurement kit selected for annotation evaluation.
    type Recorder: Instruments;
    /// Index used by this parser.
    type Index: NodeIndexServicePort;
    /// Reuse the selected kit during the walk.
    fn instruments(&self) -> &Self::Recorder;
    /// Reuse the selected syntax index.
    fn nodes(&self) -> &Self::Index;
    /// Returns whether `tree` contains any annotation or return-annotation element.
    #[must_use = "returns whether any annotation element is present in the tree"]
    fn has_annotation(&self, tree: &FileColumns) -> Flag;

    /// Classifies annotation evaluation policy from the module's `__future__` annotations flag
    /// and configured Python target version.
    #[must_use = "returns a value that should be used by the caller"]
    fn target(&self, future: FutureAnnotationsFlag, version: TargetVersion) -> Target;

    /// A traversal borrowing the current reader's own annotation storage.
    type Traversal<'a>: From<(&'a Self, &'a mut AnnotationScratch)> + AnnotationTraversalServicePort
    where
        Self: 'a;
}

/// Evaluate a file using the storage selected by the worker.
pub(crate) trait AnnotationTraversalServicePort {
    /// Emits evaluation rows for every element inside an annotation using reusable worker `scratch`.
    #[must_use = "consume the annotation rows before releasing the worker scratch"]
    fn rows(
        self,
        tree: &FileColumns,
        target: Target,
        embedded: impl IntoIterator<Item = Position>,
    ) -> impl Iterator<Item = EvaluationRow>;
}
