//! Shared string literals and numeric bounds for `compare_lowerer`.

/// Synthetic root binding name used when an `extract` clause's root is anonymous and no column binds a slot.
pub(super) const SYNTHETIC_ROOT: &str = "__extract_root";

/// Built-in relation name reserved for file metadata and forbidden as an `extract` target.
pub(super) const RESERVED_FILES_RELATION: &str = "files";

/// Maximum repeated constant literal byte length expanded during HIR constancy analysis.
pub(super) const MAX_CONST_EXPAND_BYTES: usize = 256_usize;

/// Dummy text value used during static validation of declared `text` / `list<text>` parameters.
pub(super) const VALIDATION_DUMMY_TEXT: &str = "__param";

/// Span property and hull function name in Stage-1 `extract` clauses.
pub(super) const SPAN_NAME: &str = "span";

/// Implicit file column name fallback for `emit <alias>`.
pub(super) const FILE_COL_NAME: &str = "file";

/// Stage-2 string concatenation function name.
pub(super) const FN_CONCAT: &str = "concat";

/// Stage-2 regex capture function name.
pub(super) const FN_CAPTURE: &str = "capture";

/// Stage-2 prefix stripping function name.
pub(super) const FN_STRIP_PREFIX: &str = "strip_prefix";

/// Stage-2 suffix stripping function name.
pub(super) const FN_STRIP_SUFFIX: &str = "strip_suffix";

/// Stage-2 lowercase function name.
pub(super) const FN_LOWER: &str = "lower";

/// Stage-2 character length function name.
pub(super) const FN_LEN: &str = "len";

/// Stage-2 natural sort key function name.
pub(super) const FN_NATURAL_KEY: &str = "natural_key";

/// Equality operator spelling.
pub(super) const OP_EQ: &str = "=";

/// Inequality operator spelling.
pub(super) const OP_NE: &str = "!=";

/// Less-than operator spelling.
pub(super) const OP_LT: &str = "<";

/// Less-than-or-equal operator spelling.
pub(super) const OP_LE: &str = "<=";

/// Greater-than operator spelling.
pub(super) const OP_GT: &str = ">";

/// Greater-than-or-equal operator spelling.
pub(super) const OP_GE: &str = ">=";

/// Positive regex match operator spelling.
pub(super) const OP_MATCHES: &str = "matches";

/// Negative regex match operator spelling.
pub(super) const OP_EXCLUDES: &str = "excludes";

/// Positive prefix operator spelling.
pub(super) const OP_STARTS_WITH: &str = crate::pattern_plan::constants::STARTS_WITH;

/// Negative prefix operator spelling.
pub(super) const OP_NOT_STARTS_WITH: &str = "not starts_with";

/// Positive suffix operator spelling.
pub(super) const OP_ENDS_WITH: &str = crate::pattern_plan::constants::ENDS_WITH;

/// Negative suffix operator spelling.
pub(super) const OP_NOT_ENDS_WITH: &str = "not ends_with";

/// Positive glob operator spelling.
pub(super) const OP_GLOB: &str = "glob";

/// Negative glob operator spelling.
pub(super) const OP_NOT_GLOB: &str = "not glob";

/// Set membership operator spelling.
pub(super) const OP_IN: &str = "in";

/// Negated set membership operator spelling.
pub(super) const OP_NOT_IN: &str = "not in";

/// Inline property spelling for `text`.
pub(super) const PROP_TEXT: &str = "text";

/// Inline property spelling for `source`.
pub(super) const PROP_SOURCE: &str = "source";

/// Inline property spelling for `capture`.
pub(super) const PROP_CAPTURE: &str = "capture";

/// Inline property spelling for `op`.
pub(super) const PROP_OP: &str = "op";

/// Inline property spelling for `start_line`.
pub(super) const PROP_START_LINE: &str = crate::pattern_plan::constants::START_LINE;

/// Empty placeholder text used when replacing owned AST nodes during in-place substitution.
pub(super) const EMPTY_TEXT: &str = "";

/// Regex translation for `**/` glob wildcard.
pub(super) const GLOB_ANY_DIR: &str = "(?:.*/)?";

/// Regex translation for `**` glob wildcard.
pub(super) const GLOB_ANY_CHARS: &str = ".*";

/// Regex translation for `*` single-segment glob wildcard.
pub(super) const GLOB_SEG_CHARS: &str = "[^/]*";

/// Regex translation for `?` single-character glob wildcard.
pub(super) const GLOB_SINGLE_CHAR: &str = "[^/]";

/// Non-capturing regex group prefix for glob brace alternatives and glob sets.
pub(super) const GLOB_GROUP_OPEN: &str = "(?:";
