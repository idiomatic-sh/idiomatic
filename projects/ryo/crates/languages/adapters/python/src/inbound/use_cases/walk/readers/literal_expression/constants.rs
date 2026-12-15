//! The names of this concept.
use crate::domain::literal_expression_parsing::constants::PYTHON_STRING_ANNOTATION;
/// The texts of this concept a filler writes that are the same in every file: fixed names of the run.
pub(crate) const FIXED_NAMES: &[ryo_language::NameText<'static>] =
    &[ryo_language::NameText(PYTHON_STRING_ANNOTATION)];
