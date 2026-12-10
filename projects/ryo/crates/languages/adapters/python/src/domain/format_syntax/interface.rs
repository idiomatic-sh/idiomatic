//! The `format_syntax` concept's interface.

use super::types::{FlagRecognition, FlagSpelling, FormatCharacter, FormatFlags};

/// The `format_syntax` concept interface.
pub(crate) trait FormatSyntax {
    /// Retain one recognized grammar flag; false leaves the cursor at the next grammar component.
    fn insert_flag(&self, flags: &mut FormatFlags, character: FormatCharacter) -> FlagRecognition;

    /// Unique flag characters in ASCII order, with no allocation or semantic simplification.
    fn flag_text(&self, flags: FormatFlags) -> FlagSpelling;
}
