//! SQL source file extension and fixed operator spelling constants.

/// File extension recognized by the SQL provider (matched ASCII case-insensitively).
pub(crate) const SQL_EXTENSION: &str = ".sql";

/// Fixed SQL operator spellings exposed via `NodeOperator` for `op` guards.
pub(crate) const SQL_FIXED_OPERATORS: &[&str] = &[
    "=", "!=", "<>", "<", ">", "<=", ">=", "+", "-", "*", "/", "%", "::", "||",
];
