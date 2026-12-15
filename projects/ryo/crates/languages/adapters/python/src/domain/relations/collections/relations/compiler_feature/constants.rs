//! The names of this concept.
/// The text `python.future-annotations`.
pub(crate) const FUTURE_ANNOTATIONS: &str = "python.future-annotations";
/// The text `compiler feature requires a canonical native module mode`.
pub(crate) const INCOMPLETE: &str = "compiler feature requires a canonical native module mode";
/// The texts of this concept a filler writes that are the same in every file: fixed names of the run.
pub(crate) const FIXED_NAMES: &[ryo_language::NameText<'static>] =
    &[ryo_language::NameText(FUTURE_ANNOTATIONS)];
