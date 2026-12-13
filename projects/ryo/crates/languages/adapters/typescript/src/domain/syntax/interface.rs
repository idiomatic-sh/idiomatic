//! Grammar operations used by the walk and by syntax-dependent relation readers.

use ryo_language::{Flag, KindBits, NameText, TextCarriage, WalkKinds};

/// Supply the selected grammar vocabulary and token spelling rules.
pub(crate) trait Syntax {
    /// The kinds in numeric order.
    fn names(&self) -> WalkKinds;
    /// Whether this kind carries text.
    fn spells(&self, kind: KindBits) -> TextCarriage;
}

/// Comment and feature predicates used by relation readers.
pub(crate) trait SyntaxFlags {
    /// Whether a raw comment is documentation.
    #[must_use = "returns whether the comment is documentation"]
    fn documentation_of(&self, raw: NameText<'_>) -> Flag;
    /// Whether the program was parsed as TypeScript.
    #[must_use = "returns whether the syntax flag is raised"]
    fn syntax_flag(&self, flag: NameText<'_>) -> Flag;
}
