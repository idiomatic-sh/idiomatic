//! Target milestone owned by the standard formatting grammar.
use super::types::{StandardFormatTarget, TargetVersionPart};

/// First Python version (3.11) where zero-coercion format specifiers are valid.
pub(crate) const ZERO_COERCION_TARGET: StandardFormatTarget = StandardFormatTarget {
    major: TargetVersionPart(3),
    minor: TargetVersionPart(11),
};

/// The label of a specification that is a valid standard one.
pub(crate) const RECOGNIZED: &str = "recognized";
/// The label of a specification built from dynamic input.
pub(crate) const DYNAMIC: &str = "dynamic";
/// The label of a specification with an invalid presentation type.
pub(crate) const INVALID_TYPE: &str = "invalid-type";
/// The label of a specification with any other error.
pub(crate) const OTHER_ERROR: &str = "other-error";
