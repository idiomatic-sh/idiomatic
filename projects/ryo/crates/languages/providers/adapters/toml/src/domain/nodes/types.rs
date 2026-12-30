//! Concrete TOML 1.0 AST production kinds.

/// Closed set of TOML AST production kinds, serialized in kebab-case.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    Hash,
    strum::EnumIter,
    strum::IntoStaticStr,
    strum::FromRepr,
    strum::EnumCount,
)]
#[strum(serialize_all = "kebab-case")]
#[repr(u16)]
pub(crate) enum Node {
    /// Whole TOML document root (`document`).
    Document,
    /// Standard table section `[a.b]` with its entries (`table`).
    Table,
    /// Array-of-tables section `[[a.b]]` with its entries (`array-table`).
    ArrayTable,
    /// Key-value assignment `key = value` (`pair`).
    Pair,
    /// Simple or dotted key `a.b.c` (`key`).
    Key,
    /// Single segment of a key: bare, basic-quoted, or literal-quoted (`key-segment`).
    KeySegment,
    /// Array literal `[ ... ]` (`array`).
    Array,
    /// Inline table literal `{ ... }` (`inline-table`).
    InlineTable,
    /// String value literal: basic, literal, multiline basic, or multiline literal (`string`).
    String,
    /// Integer value literal (`integer`).
    Integer,
    /// Floating-point value literal (`float`).
    Float,
    /// Boolean value literal `true` or `false` (`boolean`).
    Boolean,
    /// Offset date-time, local date-time, local date, or local time literal (`datetime`).
    Datetime,
}
