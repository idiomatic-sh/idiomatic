//! The names of the `inline_prose` concept.

use ryo_language::NameText;

/// What separates two words of a run.
pub(crate) const WORD_SPACE: NameText<'static> = NameText(" ");

/// What opens and closes a code span.
pub(crate) const CODE_FENCE: char = '`';
