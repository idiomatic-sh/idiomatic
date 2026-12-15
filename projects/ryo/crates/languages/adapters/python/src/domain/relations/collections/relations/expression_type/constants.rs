//! Stable expression-type relation vocabulary.
use crate::domain::expression_types::constants::{ATOM, NO_TYPE, TYPE_ERROR, UNION, UNKNOWN};
use ryo_language::NameText;

/// Required literal payloads were not supplied completely.
pub(crate) const INCOMPLETE: &str = "basic expression types require complete parser payloads";
/// The texts of this concept a filler writes that are the same in every file: fixed names of the run.
pub(crate) const FIXED_NAMES: &[NameText<'static>] = &[
    NameText(ATOM),
    NameText(UNION),
    NameText(UNKNOWN),
    NameText(TYPE_ERROR),
    NameText(NO_TYPE),
];
