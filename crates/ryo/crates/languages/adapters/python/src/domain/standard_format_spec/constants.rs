//! Target milestone owned by the standard formatting grammar.
use super::types::{StandardFormatTarget, TargetVersionPart};

/// First Python version (3.11) where zero-coercion format specifiers are valid.
pub(crate) const ZERO_COERCION_TARGET: StandardFormatTarget = StandardFormatTarget {
    major: TargetVersionPart(3),
    minor: TargetVersionPart(11),
};
