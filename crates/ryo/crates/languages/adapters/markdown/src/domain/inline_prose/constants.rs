//! The names of the `inline_prose` concept.

use ryo_language::{NameText, name_literal};

/// What separates two words of a run.
pub(crate) const WORD_SPACE: NameText<'static> = name_literal(b" ");

/// What opens and closes a code span.
pub(crate) const CODE_FENCE: char = '`';
