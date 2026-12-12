//! Stable expression-type relation vocabulary.
use crate::domain::expression_types::constants::{ATOM, NO_TYPE, TYPE_ERROR, UNION, UNKNOWN};

/// Required literal payloads were not supplied completely.
pub(crate) const INCOMPLETE: &str = "basic expression types require complete parser payloads";
/// The texts of this concept a filler writes that are the same in every file: fixed names of the run.
pub(crate) const FIXED_NAMES: &[&str] = &[ATOM, UNION, UNKNOWN, TYPE_ERROR, NO_TYPE];
