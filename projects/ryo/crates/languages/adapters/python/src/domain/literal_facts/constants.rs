//! Merged module definitions.

/// The text `string`.
pub(crate) const STRING: &str = "string";
/// The text `null`.
pub(crate) const NULL: &str = "null";
/// The kinds of a primitive literal, as a filler writes them: the same in every file, so fixed names of the run.
pub(crate) const FIXED_NAMES: &[ryo_language::NameText<'static>] = &[
    ryo_language::NameText(STRING),
    ryo_language::NameText(NULL),
    ryo_language::NameText(crate::domain::syntax::constants::BYTES_SCALAR),
    ryo_language::NameText(crate::domain::syntax::constants::INTEGER_SCALAR),
    ryo_language::NameText(crate::domain::syntax::constants::FLOAT_SCALAR),
    ryo_language::NameText(crate::domain::syntax::constants::COMPLEX_SCALAR),
    ryo_language::NameText(crate::domain::syntax::constants::BOOLEAN_SCALAR),
    ryo_language::NameText(crate::domain::syntax::constants::ELLIPSIS_SCALAR),
];
