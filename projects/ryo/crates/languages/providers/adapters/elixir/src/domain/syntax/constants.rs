//! Fixed operator and keyword spellings published in the Elixir grammar vocabulary.

/// Standard Elixir operator and keyword names registered as fixed vocabulary entries.
pub(super) const ELIXIR_FIXED_NAMES: &[&str] = &[
    "!", "!=", "!==", "&", "&&", "&&&", "*", "**", "+", "++", "+++", "-", "--", "---", "->", ".",
    "..", "/", "//", "::", "<", "<-", "<<<", "<<~", "<=", "<>", "<|>", "<~", "<~>", "=", "==",
    "===", "=>", "=~", ">", ">=", ">>>", "@", "\\\\", "^", "^^^", "and", "in", "not", "not in",
    "or", "when", "|", "|>", "||", "|||", "~>", "~>>", "~~~",
];
