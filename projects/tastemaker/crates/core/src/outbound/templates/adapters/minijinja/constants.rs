//! The filters and functions a template's content may use, beside minijinja's own.

/// `UpperCamelCase`.
pub(super) const PASCAL: &str = "pascal";
/// `lowerCamelCase`.
pub(super) const CAMEL: &str = "camel";
/// `snake_case`.
pub(super) const SNAKE: &str = "snake";
/// `kebab-case`.
pub(super) const KEBAB: &str = "kebab";
/// `SHOUTY_SNAKE_CASE`.
pub(super) const SHOUTY: &str = "shouty";
/// `refuse("why")`: the template renders nothing and says why, as when a first writing needs a value nothing gave.
pub(super) const REFUSE: &str = "refuse";
/// What joins the words of a param's name as it is written, `item-trait`, which a message says it by.
pub(super) const KEBAB_TEXT: &str = "-";
/// Maximum VM fuel consumed by a single template render, bounding runaway loops and instruction count.
pub(super) const TEMPLATE_FUEL_LIMIT: u64 = 100_000;
/// Maximum byte length of emitted output from a single template render (does not bound intermediate value allocations inside minijinja before emission).
pub(super) const MAX_RENDERED_BYTES: usize = 4 * 1024 * 1024;
/// Reason reported when emitted template output exceeds `MAX_RENDERED_BYTES`.
pub(super) const OUTPUT_TOO_LARGE: &str = "rendered template exceeds the maximum size limit";
