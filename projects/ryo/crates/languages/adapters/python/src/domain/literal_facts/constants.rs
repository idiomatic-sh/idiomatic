//! Merged module definitions.

/// The text `string`.
pub(crate) const STRING: &str = "string";
/// The text `null`.
pub(crate) const NULL: &str = "null";
/// The kinds of a primitive literal, as a filler writes them: the same in every file, so fixed names of the run.
pub(crate) const FIXED_NAMES: &[&str] = &[
    STRING,
    NULL,
    crate::domain::syntax::constants::BYTES_SCALAR,
    crate::domain::syntax::constants::INTEGER_SCALAR,
    crate::domain::syntax::constants::FLOAT_SCALAR,
    crate::domain::syntax::constants::COMPLEX_SCALAR,
    crate::domain::syntax::constants::BOOLEAN_SCALAR,
    crate::domain::syntax::constants::ELLIPSIS_SCALAR,
];
