//! Merged module definitions.
use ryo_language::NameText;

/// The text `string`.
pub(crate) const STRING: &str = "string";
/// The text `null`.
pub(crate) const NULL: &str = "null";
/// The kinds of a primitive literal, as a filler writes them: the same in every file, so fixed names of the run.
pub(crate) const FIXED_NAMES: &[NameText<'static>] = &[
    NameText(STRING),
    NameText(NULL),
    NameText(crate::domain::syntax::constants::BYTES_SCALAR),
    NameText(crate::domain::syntax::constants::INTEGER_SCALAR),
    NameText(crate::domain::syntax::constants::FLOAT_SCALAR),
    NameText(crate::domain::syntax::constants::COMPLEX_SCALAR),
    NameText(crate::domain::syntax::constants::BOOLEAN_SCALAR),
    NameText(crate::domain::syntax::constants::ELLIPSIS_SCALAR),
];
