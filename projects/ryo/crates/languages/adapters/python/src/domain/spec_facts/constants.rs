//! Merged module definitions.

/// The text `brace-string`.
pub(crate) const BRACE_STRING: &str = "brace-string";
/// The text of an observation that has none.
pub(crate) const NO_TEXT: &str = "";
/// The text `fstring`.
pub(crate) const FSTRING: &str = "fstring";
/// The texts of this concept a filler writes that are the same in every file: fixed names of the run.
pub(crate) const FIXED_NAMES: &[ryo_language::NameText<'static>] = &[
    ryo_language::NameText(BRACE_STRING),
    ryo_language::NameText(FSTRING),
    ryo_language::NameText(NO_TEXT),
];
