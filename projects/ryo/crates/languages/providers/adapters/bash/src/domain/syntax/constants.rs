//! Fixed operator and keyword spellings published in the Bash grammar vocabulary.

/// Standard Bash operator, redirection, and keyword spellings registered as fixed vocabulary entries.
pub(super) const BASH_FIXED_NAMES: &[&str] = &[
    "&&", "||", "|", "|&", ";", "&", "!", "=", "==", "!=", "=~", "<", "<=", ">", ">=", "+", "-",
    "*", "/", "%", "**", "++", "--", "+=", "-=", "*=", "/=", "%=", "<<", ">>", "<<=", ">>=", "&=",
    "|=", "^", "^=", "~", "-a", "-o", ">|", "<&", ">&", "<&-", ">&-", "&>", "&>>", "<<-", "<<<",
    "<(", ">(", "$(", "$((", "$[", "${", "`", "[", "[[", "((", ":-", ":=", ":?", ":+", "#", "##",
    "%", "%%", "//", "/#", "/%", "^^", ",,", "local", "export", "declare", "readonly", "typeset",
    "while", "until", "unset", "unsetenv",
];
