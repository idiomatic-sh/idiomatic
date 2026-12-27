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
/// Position in a matched field.
pub(super) const FIELD_INDEX: &str = "field_index";
/// Cardinality of a distinct numeric column.
pub(super) const COUNT_DISTINCT: &str = "count_distinct";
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
/// The `concat` terminal.
pub(super) const CONCAT: &str = "concat";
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
/// The `in` terminal.
pub(super) const IN: &str = "in";
/// The `not` terminal.
pub(super) const NOT: &str = "not";
/// The `starts_with` terminal.
pub(super) const STARTS_WITH: &str = "starts_with";
/// The `ends_with` terminal.
pub(super) const ENDS_WITH: &str = "ends_with";
/// The `glob` wildcard comparison terminal.
pub(super) const GLOB: &str = "glob";
/// The `len` scalar string-length function.
pub(super) const LEN: &str = "len";
/// The `count_matches` non-overlapping regex match count function.
pub(super) const COUNT_MATCHES: &str = "count_matches";
/// The `distinct_matches` distinct non-overlapping regex match count function.
pub(super) const DISTINCT_MATCHES: &str = "distinct_matches";
/// The `leading_gap` whitespace boundary slice function.
pub(super) const LEADING_GAP: &str = "leading_gap";
/// The `trailing_gap` whitespace boundary slice function.
pub(super) const TRAILING_GAP: &str = "trailing_gap";
/// The `ancestor_count` AST ancestor-kind depth metric function.
pub(super) const ANCESTOR_COUNT: &str = "ancestor_count";
/// The `child_count` AST direct-child-kind count function.
pub(super) const CHILD_COUNT: &str = "child_count";
/// The `lower` scalar lowercase string transform function.
pub(super) const LOWER: &str = "lower";
/// The `natural_key` scalar natural-sort key transform function.
pub(super) const NATURAL_KEY: &str = "natural_key";
/// The `first_in_file` file-preorder stream function.
pub(super) const FIRST_IN_FILE: &str = "first_in_file";
/// The `prev_in_file` file-preorder stream function.
pub(super) const PREV_IN_FILE: &str = "prev_in_file";
/// The `prior_count_in_file` file-preorder stream function.
pub(super) const PRIOR_COUNT_IN_FILE: &str = "prior_count_in_file";
/// The `count_in_file` file-preorder stream function.
pub(super) const COUNT_IN_FILE: &str = "count_in_file";
/// The `attributes` terminal.
pub(super) const ATTRIBUTES: &str = "attributes";
/// The `expression_key` terminal.
pub(super) const EXPRESSION_KEY: &str = "expression_key";
/// The `constant_key` terminal.
pub(super) const CONSTANT_KEY: &str = "constant_key";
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
/// The `string_decoded` terminal.
pub(super) const STRING_DECODED: &str = "string_decoded";
/// Static name of a leaf.
pub(super) const STATIC_NAME: &str = "static_name";
/// Import-resolved qualified name (`asyncio.timeout`, `std::mem::drop`, `Object.keys`).
pub(super) const QUALIFIED_NAME: &str = "qualified_name";
/// Significant digits represented exactly.
pub(super) const NUMERIC_EXACT: &str = "numeric_exact";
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
/// Total line count of the current file.
pub(super) const FILE_LINES: &str = "file_lines";
/// Whether the current file has host executable permission (`0` or `1`).
pub(super) const FILE_EXECUTABLE: &str = "file_executable";
/// Logical module path of the current file assigned by host workspace layout.
pub(super) const FILE_MODULE: &str = "file_module";
/// Whether the current file was readable from the host filesystem (`0` or `1`).
pub(super) const FILE_READABLE: &str = "file_readable";
/// Inclusive upper bound of an integer or range.
pub(super) const RANGE_END: &str = "range_end";
/// Sortable key for a signed numeric constant.
pub(super) const NUMERIC_ORDER: &str = "numeric_order";
/// Inclusive lower bound of an integer or range.
pub(super) const RANGE_START: &str = "range_start";

/// Remove a literal suffix.
pub(super) const STRIP_SUFFIX: &str = "strip_suffix";
/// Maximum of a numeric series.
pub(super) const MAX: &str = "max";
/// Ordered window over preceding rows.
pub(super) const PRIOR_MAX: &str = "prior_max";
/// Declaration start of the resolved symbol.
pub(super) const BINDING_ID: &str = "binding_id";
/// Declaration category.
pub(super) const BINDING_KIND: &str = "binding_kind";
/// Resolution state of a reference.
pub(super) const BINDING_STATE: &str = "binding_state";
/// Read or write access at this occurrence.
pub(super) const BINDING_ACCESS: &str = "binding_access";
/// Number of reads of this symbol.
pub(super) const BINDING_READS: &str = "binding_reads";
/// Number of writes to this symbol.
pub(super) const BINDING_WRITES: &str = "binding_writes";
/// Lexical scope identity.
pub(super) const SCOPE_ID: &str = "scope_id";
/// Whether control can reach the block.
pub(super) const FLOW_REACHABLE: &str = "flow_reachable";
/// Whether the block exits implicitly.
pub(super) const FLOW_IMPLICIT_RETURN: &str = "flow_implicit_return";
/// Parse outcome of a pattern literal.
pub(super) const PATTERN_STATUS: &str = "pattern_status";
/// Flags of a pattern literal.
pub(super) const PATTERN_FLAGS: &str = "pattern_flags";
/// Character leaves of a pattern with source ranges.
pub(super) const PATTERN_CHARACTER: &str = "pattern_character";
/// Character classes of a pattern with source ranges.
pub(super) const PATTERN_CLASS: &str = "pattern_class";
/// Number of stable initializer steps to a target.
pub(super) const BINDING_DEPTH: &str = "binding_depth";
/// Number of reads in value position.
pub(super) const BINDING_VALUE_READS: &str = "binding_value_reads";
/// File locations of the declarations of a symbol.
pub(super) const BINDING_DECLARATION: &str = "binding_declaration";
/// Path query scoped to a control flow region.
pub(super) const FLOW_PATH: &str = "flow_path";
/// Adjacent character sequences in a bracket expression.
pub(super) const PATTERN_SEQUENCE: &str = "pattern_sequence";
/// Parser diagnostic ranges for a pattern or its flags.
pub(super) const PATTERN_ISSUE: &str = "pattern_issue";
/// Backreferences and their relation to the capture.
pub(super) const PATTERN_REFERENCE: &str = "pattern_reference";
/// Stable target of an unreassigned declaration.
pub(super) const BINDING_TARGET: &str = "binding_target";
