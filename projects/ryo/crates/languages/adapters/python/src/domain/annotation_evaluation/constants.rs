//! The names of the `annotation_evaluation` concept.

use ryo_language::NameText;

/// Evaluated when its definition or statement runs.
pub(crate) const EAGER: &str = "eager";
/// Kept as text and not evaluated unless asked.
pub(crate) const POSTPONED: &str = "postponed";
/// Evaluated when first asked.
pub(crate) const DEFERRED: &str = "deferred";
/// Never evaluated.
pub(crate) const UNEVALUATED: &str = "unevaluated";
/// The annotations of the file are evaluated when first asked.
pub(crate) const LAZY: &str = "lazy";
/// The kind of the root of a Python file.
pub(crate) const MODULE: &str = "module";

/// Pair of `(evaluation, mode)` names for one annotation root bit.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ClassNames {
    /// When the annotation is evaluated.
    pub(crate) evaluation: NameText<'static>,
    /// Evaluation mode (`eager` or `lazy`).
    pub(crate) mode: NameText<'static>,
}

/// The classes of an annotation's root, by their place in a root's bits: the evaluation and the mode of each.
pub(crate) const CLASSES: [ClassNames; 5] = [
    ClassNames {
        evaluation: NameText("eager"),
        mode: NameText("eager"),
    },
    ClassNames {
        evaluation: NameText("postponed"),
        mode: NameText("lazy"),
    },
    ClassNames {
        evaluation: NameText("deferred"),
        mode: NameText("lazy"),
    },
    ClassNames {
        evaluation: NameText("unevaluated"),
        mode: NameText("lazy"),
    },
    ClassNames {
        evaluation: NameText("unevaluated"),
        mode: NameText("eager"),
    },
];

/// The texts of this concept a filler writes that are the same in every file: fixed names of the run.
pub(crate) const FIXED_NAMES: &[NameText<'static>] = &[
    NameText(EAGER),
    NameText(POSTPONED),
    NameText(DEFERRED),
    NameText(UNEVALUATED),
    NameText(LAZY),
];
