//! The `annotation_evaluation` concept's interface.

use super::types::{AnnotationScratch, EvaluationRow, Target};
use crate::domain::standard_library::types::TargetVersion;
use ryo_language::{FileTree, Flag, Position};

/// The `annotation_evaluation` concept interface.
pub(crate) trait AnnotationEvaluationServicePort {
    /// Returns whether `tree` contains any annotation or return-annotation element.
    #[must_use = "returns whether any annotation element is present in the tree"]
    fn has_annotation(&self, tree: &FileTree<impl ryo_language::Instruments>) -> Flag;

    /// Classifies annotation evaluation policy from the module's `__future__` annotations flag
    /// and configured Python target version.
    #[must_use = "returns a value that should be used by the caller"]
    fn target(&self, future: Option<Flag>, version: TargetVersion) -> Target;

    /// Emits evaluation rows for every element inside an annotation using reusable worker `scratch`.
    #[must_use = "consume the annotation rows before releasing the worker scratch"]
    fn rows(
        &self,
        tree: &FileTree<impl ryo_language::Instruments>,
        target: Target,
        embedded: impl IntoIterator<Item = Position>,
        scratch: &mut AnnotationScratch,
    ) -> impl Iterator<Item = EvaluationRow>;
}
