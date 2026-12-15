//! The names of this concept.
use crate::domain::standard_format_spec::constants::{
    DYNAMIC, INVALID_TYPE, OTHER_ERROR, RECOGNIZED,
};
/// The cause of a reading that is only partial.
pub(crate) const PARTIAL_CAUSE: &str =
    "format specifications require complete parser-decoded inputs";
/// The texts of this concept a filler writes that are the same in every file: fixed names of the run.
pub(crate) const FIXED_NAMES: &[ryo_language::NameText<'static>] = &[
    ryo_language::NameText(RECOGNIZED),
    ryo_language::NameText(DYNAMIC),
    ryo_language::NameText(INVALID_TYPE),
    ryo_language::NameText(OTHER_ERROR),
];
