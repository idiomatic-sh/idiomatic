//! The `annotation_evaluation` concept's interface.

use super::types::{AnnotationScratch, EvaluationRow, Target};
use crate::domain::standard_library::types::TargetVersion;
use ryo_language::{FileTree, Flag, Position};

/// The `annotation_evaluation` concept interface.
pub(crate) trait AnnotationEvaluation {
    /// Read the explicit future import from the module, preserving missing or malformed metadata.
    #[must_use = "unknown module metadata must remain distinct from an explicit negative"]
    fn future_annotations(&self, tree: &FileTree<impl ryo_language::Instruments>) -> Option<Flag>;

    /// Returns whether `tree` contains any annotation or return-annotation element.
    #[must_use = "returns whether any annotation element is present in the tree"]
    fn has_annotation(&self, tree: &FileTree<impl ryo_language::Instruments>) -> Flag;

    /// Classifies annotation evaluation policy from the module's `__future__` annotations flag
    /// and configured Python target version.
    #[must_use = "returns a value that should be used by the caller"]
    fn target(&self, future: Option<Flag>, version: TargetVersion) -> Target;

    /// Emits evaluation rows for every element inside an annotation using reusable worker `scratch`.
    fn rows(
        &self,
        tree: &FileTree<impl ryo_language::Instruments>,
        target: Target,
        embedded: impl IntoIterator<Item = Position>,
        scratch: &mut AnnotationScratch,
        emit: &mut impl FnMut(EvaluationRow),
    );
}
