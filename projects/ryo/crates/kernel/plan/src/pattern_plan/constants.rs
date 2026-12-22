//! Structural expression vocabulary.
/// The `_` terminal.
pub(super) const WILDCARD: &str = "_";
/// Operator role carried by the parent's grammar header.
pub(super) const OP: &str = "op";
/// The `text` terminal.
pub(super) const TEXT: &str = "text";
/// The `source` terminal.
pub(super) const SOURCE: &str = "source";
/// The `line` terminal.
pub(super) const LINE: &str = "line";
/// The `start_line` terminal.
pub(super) const START_LINE: &str = "start_line";
/// The `end_line` terminal.
pub(super) const END_LINE: &str = "end_line";
/// The `start` terminal.
pub(super) const START: &str = "start";
/// The `end` terminal.
pub(super) const END: &str = "end";
/// The `column` terminal.
pub(super) const COLUMN: &str = "column";
/// The `between` terminal.
pub(super) const BETWEEN: &str = "between";
/// The `strip_prefix` terminal.
pub(super) const STRIP_PREFIX: &str = "strip_prefix";
/// The `=` terminal.
pub(super) const EQUAL: &str = "=";
/// The `!=` terminal.
pub(super) const UNEQUAL: &str = "!=";
/// The `<` terminal.
pub(super) const LESS: &str = "<";
/// The `<=` terminal.
pub(super) const AT_MOST: &str = "<=";
/// The `>` terminal.
pub(super) const GREATER: &str = ">";
/// The `>=` terminal.
pub(super) const AT_LEAST: &str = ">=";
/// The `matches` terminal.
pub(super) const MATCHES: &str = "matches";
/// The `excludes` terminal.
pub(super) const EXCLUDES: &str = "excludes";
/// The `attributes` terminal.
pub(super) const ATTRIBUTES: &str = "attributes";
/// The leading comment set of an expression.
pub(super) const LEADING_COMMENTS: &str = "leading_comments";
/// The `expression_key` terminal.
pub(super) const EXPRESSION_KEY: &str = "expression_key";
/// The `expression_pure` terminal.
pub(super) const EXPRESSION_PURE: &str = "expression_pure";
/// The `numeric_radix` terminal.
pub(super) const NUMERIC_RADIX: &str = "numeric_radix";
/// The `numeric_value` terminal.
pub(super) const NUMERIC_VALUE: &str = "numeric_value";
/// The `numeric_digits` terminal.
pub(super) const NUMERIC_DIGITS: &str = "numeric_digits";
/// The `numeric_suffix` terminal.
pub(super) const NUMERIC_SUFFIX: &str = "numeric_suffix";
/// The `numeric_float` terminal.
pub(super) const NUMERIC_FLOAT: &str = "numeric_float";
/// The `numeric_width` terminal.
pub(super) const NUMERIC_WIDTH: &str = "numeric_width";
/// The `string_decoded` terminal.
pub(super) const STRING_DECODED: &str = "string_decoded";
/// The `string_raw` terminal.
pub(super) const STRING_RAW: &str = "string_raw";
/// The `string_escaped` terminal.
pub(super) const STRING_ESCAPED: &str = "string_escaped";
/// The `decoration_target` terminal.
pub(super) const DECORATION_TARGET: &str = "decoration_target";
/// The `decoration_arguments` terminal.
pub(super) const DECORATION_ARGUMENTS: &str = "decoration_arguments";
/// Canonical key of each decoration element.
pub(super) const DECORATION_ITEM: &str = "decoration_item";
/// File path terminal.
pub(super) const FILE: &str = "file";
/// Numeric integer group.
pub(super) const NUMERIC_INTEGER_GROUP: &str = "numeric_integer_group";
/// Numeric fraction group.
pub(super) const NUMERIC_FRACTION_GROUP: &str = "numeric_fraction_group";
/// Numeric integer length.
pub(super) const NUMERIC_INTEGER_LENGTH: &str = "numeric_integer_length";
/// Numeric fraction length.
pub(super) const NUMERIC_FRACTION_LENGTH: &str = "numeric_fraction_length";
/// Inclusive upper bound of an integer or range.
pub(super) const RANGE_END: &str = "range_end";
/// Sortable key for a signed numeric constant.
pub(super) const NUMERIC_ORDER: &str = "numeric_order";
/// Inclusive lower bound of an integer or range.
pub(super) const RANGE_START: &str = "range_start";

/// Remove a literal suffix.
pub(super) const STRIP_SUFFIX: &str = "strip_suffix";
/// Significant bits in a given radix.
pub(super) const BIT_LENGTH: &str = "bit_length";
/// Maximum of a numeric series.
pub(super) const MAX: &str = "max";
/// Ordered window over preceding rows.
pub(super) const PRIOR_MAX: &str = "prior_max";
