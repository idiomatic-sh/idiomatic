//! Closed CSS Syntax Level 3 structural production kinds in kebab-case.

/// Concrete structural production of a CSS Syntax Level 3 stylesheet.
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
    /// Root stylesheet containing top-level rules.
    Stylesheet,
    /// Qualified rule consisting of a selector prelude and a `{ ... }` block.
    QualifiedRule,
    /// At-rule consisting of an `@keyword`, an optional prelude, and an optional `{ ... }` block.
    AtRule,
    /// Component-value prelude preceding a rule block or terminating `;`.
    Prelude,
    /// Curly-braced `{ ... }` body of a qualified rule or at-rule.
    Block,
    /// Property declaration (`name: value [!important]`).
    Declaration,
    /// Functional component value (`name( ... )`).
    Function,
    /// Simple block component value (`[...]`, `(...)`, or `{...}`).
    SimpleBlock,
}
