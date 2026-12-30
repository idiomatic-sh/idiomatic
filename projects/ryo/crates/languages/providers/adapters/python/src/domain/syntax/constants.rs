//! Python operator spellings published in the static walk vocabulary.

/// Operator spellings accepted by first-class RyoQL `n.op` predicates.
pub(crate) const PYTHON_OPERATORS: &[&str] = &[
    "+", "-", "*", "@", "/", "%", "**", "<<", ">>", "|", "^", "&", "//", "+=", "-=", "*=", "@=",
    "/=", "%=", "**=", "<<=", ">>=", "|=", "^=", "&=", "//=", "~", "not", "and", "or", "==", "!=",
    "<", "<=", ">", ">=", "is", "is not", "in", "not in", ":=",
];
