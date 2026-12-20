//! The types of the `annotation_evaluation` concept.

use ryo_language::Flag;
use ryo_language::NameText;
use ryo_language::Position;

/// Whether the module states `from __future__ import annotations`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum PostponeFuture {
    /// The file did not report whether the future import is active.
    #[default]
    Unknown,
    /// `from __future__ import annotations` is active.
    Enabled,
    /// `from __future__ import annotations` is not active.
    Disabled,
}

/// How the configured Python target version evaluates annotations without PEP 563.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum TargetTiming {
    /// Python 3.x prior to 3.14 evaluates annotations immediately.
    #[default]
    Immediate,
    /// Python 3.14+ evaluates annotations natively lazily (PEP 649 / 749).
    Native,
    /// Target outside Python 3.x.
    Other,
}

/// What the file's compiler features and target say about when annotations are evaluated.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Target {
    /// Whether the file postpones annotations via `__future__`.
    pub(crate) future: PostponeFuture,
    /// Native target-version annotation timing.
    pub(crate) timing: TargetTiming,
}

/// Bitmask of annotation evaluation classes attached to an annotation root.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct EvalBits(pub u8);

/// An enclosing or direct annotation with its evaluation classes.
#[derive(Clone, Copy, Debug)]
pub(super) struct EvaluationRoot {
    /// Position of the annotation expression.
    pub(super) root: Position,
    /// Evaluation classes selected for that expression.
    pub(super) bits: EvalBits,
}

/// One row: an element inside an annotation, the annotation, when it is evaluated and in which mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct EvaluationRow {
    /// The element.
    pub(crate) id: Position,
    /// The annotation it belongs to.
    pub(crate) root: Position,
    /// Its evaluation.
    pub(crate) evaluation: NameText<'static>,
    /// The mode of the answer.
    pub(crate) mode: NameText<'static>,
}

/// Reusable per-worker scratch buffers for annotation evaluation traversal.
#[derive(Clone, Debug, Default)]
pub(crate) struct AnnotationScratch {
    /// The class bits of each element that is an annotation root.
    pub(crate) class: Vec<Option<EvalBits>>,
    /// The roots of the subtrees that have their own evaluation.
    pub(crate) bodies: Vec<Position>,
    /// Whether each element is inside such a subtree.
    pub(crate) excluded: Vec<Flag>,
    /// The nearest root above each element (`Position::from(u32::MAX)` for none).
    pub(crate) nearest: Vec<Position>,
    /// Whether the nearest root of each element is known.
    pub(crate) done: Vec<Flag>,
    /// The ancestors whose answer is the one being found.
    pub(crate) chain: Vec<Position>,
    /// The comprehension clauses of one generator.
    pub(crate) clauses: Vec<Position>,
}

/// Optional `from __future__ import annotations` module flag supplied for target classification.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FutureAnnotationsFlag {
    /// The module reported this flag value.
    Reported(Flag),
    /// The module did not report a future-annotations flag.
    Unreported,
}

impl From<Option<Flag>> for FutureAnnotationsFlag {
    fn from(value: Option<Flag>) -> Self {
        match value {
            Some(flag) => Self::Reported(flag),
            None => Self::Unreported,
        }
    }
}

impl From<FutureAnnotationsFlag> for Option<Flag> {
    fn from(value: FutureAnnotationsFlag) -> Self {
        match value {
            FutureAnnotationsFlag::Reported(flag) => Some(flag),
            FutureAnnotationsFlag::Unreported => None,
        }
    }
}
