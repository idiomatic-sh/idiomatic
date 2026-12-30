//! Fixed operator and keyword spellings published in the Haskell grammar vocabulary.

/// Standard Haskell operator and keyword names registered as fixed vocabulary entries.
pub(super) const HASKELL_FIXED_NAMES: &[&str] = &[
    "$", "$!", ".", "==", "/=", "<", "<=", ">", ">=", "&&", "||", "+", "-", "*", "/", "^", "^^",
    "**", "++", ":", "!!", "<$>", "<*>", "<*", "*>", "<$", "$>", "<&>", "<|>", "<|", "|>", ">>=",
    "=<<", ">>", ">=>", "<=<", "<>", "***", "&&&", "->", "<-", "=>", "::", "\\", "=", "|", "infix",
    "infixl", "infixr",
];
