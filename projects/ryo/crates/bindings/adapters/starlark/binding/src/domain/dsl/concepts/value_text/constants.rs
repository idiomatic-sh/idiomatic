//! Static Starlark keyword names, display labels, and builder diagnostics.

use super::super::ir_ids::types::StarAttr;

/// Global singleton name for `select`.
pub(crate) const GLOBAL_SELECT: &str = "select";

/// Display names for `RyoValue`.
pub(crate) const DISP_SELECT: &str = "select";
/// Static constant `DISP_LANG`.
pub(crate) const DISP_LANG: &str = "ryo.lang_scope";
/// Static constant `DISP_GLOB`.
pub(crate) const DISP_GLOB: &str = "ryo.glob_selector";
/// Static constant `DISP_SELECTOR`.
pub(crate) const DISP_SELECTOR: &str = "ryo.selector";
/// Static constant `DISP_BRANCH`.
pub(crate) const DISP_BRANCH: &str = "ryo.branch";
/// Static constant `DISP_REACHABLE`.
pub(crate) const DISP_REACHABLE: &str = "ryo.reachable";
/// Static constant `DISP_PROP`.
pub(crate) const DISP_PROP: &str = "ryo.prop";
/// Static constant `DISP_EXPR`.
pub(crate) const DISP_EXPR: &str = "ryo.expr";
/// Static constant `DISP_MODIFIER`.
pub(crate) const DISP_MODIFIER: &str = "ryo.modifier";
/// Static constant `DISP_SERIES`.
pub(crate) const DISP_SERIES: &str = "ryo.series";
/// Static constant `DISP_COND`.
pub(crate) const DISP_COND: &str = "ryo.cond";
/// Static constant `DISP_QUERY`.
pub(crate) const DISP_QUERY: &str = "ryo.query";
/// Static constant `DISP_SUPPRESS`.
pub(crate) const DISP_SUPPRESS: &str = "ryo.suppress";
/// Static constant `DISP_FLOW_STEP_OP`.
pub(crate) const DISP_FLOW_STEP_OP: &str = "ryo.flow_step_op";
/// Static constant `DISP_FLOW_SELECTOR`.
pub(crate) const DISP_FLOW_SELECTOR: &str = "ryo.flow_selector";
/// Static constant `DISP_CALLABLE`.
pub(crate) const DISP_CALLABLE: &str = "ryo.callable";

/// Keyword and parameter names.
pub(crate) const KW_KIND: StarAttr<'static> = StarAttr("kind");
/// Static constant `KW_NAME`.
pub(crate) const KW_NAME: StarAttr<'static> = StarAttr("name");
/// Static constant `KW_LANGUAGE`.
pub(crate) const KW_LANGUAGE: StarAttr<'static> = StarAttr("language");
/// Static constant `KW_PROP`.
pub(crate) const KW_PROP: StarAttr<'static> = StarAttr("prop");
/// Static constant `KW_THROUGH`.
pub(crate) const KW_THROUGH: StarAttr<'static> = StarAttr("through");
/// Static constant `KW_OUTSIDE`.
pub(crate) const KW_OUTSIDE: StarAttr<'static> = StarAttr("outside");
/// Static constant `KW_INSIDE`.
pub(crate) const KW_INSIDE: StarAttr<'static> = StarAttr("inside");
/// Static constant `KW_PATTERN`.
pub(crate) const KW_PATTERN: StarAttr<'static> = StarAttr("pattern");
/// Static constant `KW_EXCLUDE`.
pub(crate) const KW_EXCLUDE: StarAttr<'static> = StarAttr("exclude");
/// Static constant `KW_EXECUTABLE`.
pub(crate) const KW_EXECUTABLE: StarAttr<'static> = StarAttr("executable");
/// Static constant `KW_READABLE`.
pub(crate) const KW_READABLE: StarAttr<'static> = StarAttr("readable");
/// Static constant `KW_MODULE`.
pub(crate) const KW_MODULE: StarAttr<'static> = StarAttr("module");
/// Static constant `KW_PATH_MATCHES`.
pub(crate) const KW_PATH_MATCHES: StarAttr<'static> = StarAttr("path_matches");
/// Static constant `KW_PATH_EXCLUDES`.
pub(crate) const KW_PATH_EXCLUDES: StarAttr<'static> = StarAttr("path_excludes");
/// Static constant `KW_PATH_PREFIXES`.
pub(crate) const KW_PATH_PREFIXES: StarAttr<'static> = StarAttr("path_prefixes");
/// Static constant `KW_PATH_SUFFIXES`.
pub(crate) const KW_PATH_SUFFIXES: StarAttr<'static> = StarAttr("path_suffixes");
/// Static constant `KW_MATCH`.
pub(crate) const KW_MATCH: StarAttr<'static> = StarAttr("match");
/// Static constant `KW_UNLESS`.
pub(crate) const KW_UNLESS: StarAttr<'static> = StarAttr("unless");
/// Static constant `KW_SUPPRESS`.
pub(crate) const KW_SUPPRESS: StarAttr<'static> = StarAttr("suppress");
/// Static constant `KW_VALUE`.
pub(crate) const KW_VALUE: StarAttr<'static> = StarAttr("value");
/// Static constant `KW_OTHER`.
pub(crate) const KW_OTHER: StarAttr<'static> = StarAttr("other");
/// Static constant `KW_ON`.
pub(crate) const KW_ON: StarAttr<'static> = StarAttr("on");
/// Static constant `KW_BY`.
pub(crate) const KW_BY: StarAttr<'static> = StarAttr("by");
/// Static constant `KW_THRESHOLD`.
pub(crate) const KW_THRESHOLD: StarAttr<'static> = StarAttr("threshold");
/// Static constant `KW_DISTINCT`.
pub(crate) const KW_DISTINCT: StarAttr<'static> = StarAttr("distinct");
/// Static constant `KW_BRANCH`.
pub(crate) const KW_BRANCH: StarAttr<'static> = StarAttr("branch");
/// Static constant `KW_VAR`.
pub(crate) const KW_VAR: StarAttr<'static> = StarAttr("var");
/// Static constant `KW_KEY`.
pub(crate) const KW_KEY: StarAttr<'static> = StarAttr("key");
/// Static constant `KW_START`.
pub(crate) const KW_START: StarAttr<'static> = StarAttr("start");
/// Static constant `KW_END`.
pub(crate) const KW_END: StarAttr<'static> = StarAttr("end");
/// Static constant `KW_FROM`.
pub(crate) const KW_FROM: StarAttr<'static> = StarAttr("from_");
/// Static constant `KW_TO`.
pub(crate) const KW_TO: StarAttr<'static> = StarAttr("to");
/// Static constant `KW_FIRST`.
pub(crate) const KW_FIRST: StarAttr<'static> = StarAttr("first");
/// Static constant `KW_SECOND`.
pub(crate) const KW_SECOND: StarAttr<'static> = StarAttr("second");
/// Static constant `KW_EXPR`.
pub(crate) const KW_EXPR: StarAttr<'static> = StarAttr("expr");
/// Static constant `KW_PREFIX`.
pub(crate) const KW_PREFIX: StarAttr<'static> = StarAttr("prefix");
/// Static constant `KW_SUFFIX`.
pub(crate) const KW_SUFFIX: StarAttr<'static> = StarAttr("suffix");
/// Static constant `KW_KINDS`.
pub(crate) const KW_KINDS: StarAttr<'static> = StarAttr("kinds");
/// Static constant `KW_LHS`.
pub(crate) const KW_LHS: StarAttr<'static> = StarAttr("lhs");
/// Static constant `KW_RHS`.
pub(crate) const KW_RHS: StarAttr<'static> = StarAttr("rhs");
/// Static constant `KW_ORDER`.
pub(crate) const KW_ORDER: StarAttr<'static> = StarAttr("order");
/// Static constant `KW_VALUES`.
pub(crate) const KW_VALUES: StarAttr<'static> = StarAttr("values");
/// Static constant `KW_SERIES`.
pub(crate) const KW_SERIES: StarAttr<'static> = StarAttr("series");
/// Static constant `KW_TARGETS`.
pub(crate) const KW_TARGETS: StarAttr<'static> = StarAttr("targets");
/// Static constant `KW_CHILD`.
pub(crate) const KW_CHILD: StarAttr<'static> = StarAttr("child");
/// Static constant `KW_PARENT`.
pub(crate) const KW_PARENT: StarAttr<'static> = StarAttr("parent");
/// Static constant `KW_STEP_INDEX`.
pub(crate) const KW_STEP_INDEX: StarAttr<'static> = StarAttr("step_index");
/// Static constant `KW_OPERATOR`.
pub(crate) const KW_OPERATOR: StarAttr<'static> = StarAttr("operator");
/// Static constant `KW_OPERATORS`.
pub(crate) const KW_OPERATORS: StarAttr<'static> = StarAttr("operators");
/// Static constant `KW_SELECTION`.
pub(crate) const KW_SELECTION: StarAttr<'static> = StarAttr("selection");
/// Static constant `KW_TEST`.
pub(crate) const KW_TEST: StarAttr<'static> = StarAttr("test");
/// Static constant `KW_SELECTORS`.
pub(crate) const KW_SELECTORS: StarAttr<'static> = StarAttr("selectors");
/// Static constant `KW_SELECTOR`.
pub(crate) const KW_SELECTOR: StarAttr<'static> = StarAttr("selector");
/// Static constant `KW_OWNER`.
pub(crate) const KW_OWNER: StarAttr<'static> = StarAttr("owner");
/// Static constant `KW_RULES`.
pub(crate) const KW_RULES: StarAttr<'static> = StarAttr("rules");
/// Static constant `KW_DIRECTIVE`.
pub(crate) const KW_DIRECTIVE: StarAttr<'static> = StarAttr("directive");
/// Static constant `KW_ENTRY`.
pub(crate) const KW_ENTRY: StarAttr<'static> = StarAttr("entry");
/// Static constant `KW_ARG`.
pub(crate) const KW_ARG: StarAttr<'static> = StarAttr("arg");
/// Static constant `KW_SCOPE`.
pub(crate) const KW_SCOPE: StarAttr<'static> = StarAttr("scope");
/// Static constant `KW_COUNT`.
pub(crate) const KW_COUNT: &str = "count";
/// Static constant `KW_TEXT`.
pub(crate) const KW_TEXT: &str = "text";
/// Static constant `KW_OP`.
pub(crate) const KW_OP: &str = "op";
/// Static constant `KW_TAG`.
pub(crate) const KW_TAG: &str = "tag";
/// Static constant `KW_ALL`.
pub(crate) const KW_ALL: &str = "all";
/// Static constant `KW_FINDING`.
pub(crate) const KW_FINDING: &str = "finding";
/// Static constant `KW_WILDCARD`.
pub(crate) const KW_WILDCARD: &str = "*";

/// Context labels for argument diagnostics.
pub(crate) const CTX_QUERY: StarAttr<'static> = StarAttr("query");
/// Static constant `CTX_MODIFIER`.
pub(crate) const CTX_MODIFIER: StarAttr<'static> = StarAttr("modifier");
/// Static constant `CTX_BRANCH`.
pub(crate) const CTX_BRANCH: StarAttr<'static> = StarAttr("branch");
/// Static constant `CTX_FIELD`.
pub(crate) const CTX_FIELD: StarAttr<'static> = StarAttr("field");
/// Static constant `CTX_AFTER_SAME`.
pub(crate) const CTX_AFTER_SAME: StarAttr<'static> = StarAttr("after_same");
/// Static constant `CTX_BEFORE_SAME`.
pub(crate) const CTX_BEFORE_SAME: StarAttr<'static> = StarAttr("before_same");
/// Static constant `CTX_NOT`.
pub(crate) const CTX_NOT: StarAttr<'static> = StarAttr("not_");
/// Static constant `CTX_TEXT_SET`.
pub(crate) const CTX_TEXT_SET: StarAttr<'static> = StarAttr("text_set");
/// Static constant `CTX_TUPLE_SET`.
pub(crate) const CTX_TUPLE_SET: StarAttr<'static> = StarAttr("tuple_set");
/// Static constant `CTX_THROUGH_KIND`.
pub(crate) const CTX_THROUGH_KIND: StarAttr<'static> = StarAttr("through kind");
/// Static constant `CTX_WRAPPER_KIND`.
pub(crate) const CTX_WRAPPER_KIND: StarAttr<'static> = StarAttr("wrapper kind");
/// Static constant `CTX_WRAPPER_TEXT`.
pub(crate) const CTX_WRAPPER_TEXT: StarAttr<'static> = StarAttr("wrapper text");
/// Static constant `CTX_WRAPPER_OP`.
pub(crate) const CTX_WRAPPER_OP: StarAttr<'static> = StarAttr("wrapper op");
/// Static constant `CTX_WRAPPER_TAG`.
pub(crate) const CTX_WRAPPER_TAG: StarAttr<'static> = StarAttr("wrapper tag");
/// Static constant `CTX_COUNT`.
pub(crate) const CTX_COUNT: StarAttr<'static> = StarAttr("count");
/// Static constant `CTX_SPAN`.
pub(crate) const CTX_SPAN: StarAttr<'static> = StarAttr("span");
/// Static constant `CTX_WITH_FIELDS`.
pub(crate) const CTX_WITH_FIELDS: StarAttr<'static> = StarAttr("with_fields");
/// Static constant `CTX_SUPPRESS`.
pub(crate) const CTX_SUPPRESS: StarAttr<'static> = StarAttr("suppress");
/// Static constant `CTX_SELECT_LANG`.
pub(crate) const CTX_SELECT_LANG: StarAttr<'static> = StarAttr("select.lang");
/// Static constant `CTX_SELECT_GLOB`.
pub(crate) const CTX_SELECT_GLOB: StarAttr<'static> = StarAttr("select.glob");
/// Static constant `CTX_SELECT_CONTENTS`.
pub(crate) const CTX_SELECT_CONTENTS: StarAttr<'static> = StarAttr("select.contents");
/// Static constant `CTX_SELECT_LINE`.
pub(crate) const CTX_SELECT_LINE: StarAttr<'static> = StarAttr("select.line");
/// Static constant `CTX_SELECT_AST`.
pub(crate) const CTX_SELECT_AST: StarAttr<'static> = StarAttr("select.ast");
/// Static constant `CTX_GLOB_AST`.
pub(crate) const CTX_GLOB_AST: StarAttr<'static> = StarAttr("glob.ast");
/// Static constant `CTX_GLOB_CONTENTS`.
pub(crate) const CTX_GLOB_CONTENTS: StarAttr<'static> = StarAttr("glob.contents");
/// Static constant `CTX_GLOB_LINE`.
pub(crate) const CTX_GLOB_LINE: StarAttr<'static> = StarAttr("glob.line");
/// Static constant `CTX_GLOB_HAS_NO`.
pub(crate) const CTX_GLOB_HAS_NO: StarAttr<'static> = StarAttr("glob.has/no");
/// Static constant `CTX_GLOB_COMPANION`.
pub(crate) const CTX_GLOB_COMPANION: StarAttr<'static> = StarAttr("glob companion");
/// Static constant `CTX_CROSS_HAS`.
pub(crate) const CTX_CROSS_HAS: StarAttr<'static> = StarAttr("has(other, on = ...)");
/// Static constant `CTX_CROSS_NO`.
pub(crate) const CTX_CROSS_NO: StarAttr<'static> = StarAttr("no(other, on = ...)");
/// Static constant `CTX_COUNT_BY`.
pub(crate) const CTX_COUNT_BY: StarAttr<'static> = StarAttr("count(pred, by = ...)");
/// Static constant `CTX_REACHABLE`.
pub(crate) const CTX_REACHABLE: StarAttr<'static> = StarAttr("reachable");
/// Static constant `CTX_REACHABLE_COUNT`.
pub(crate) const CTX_REACHABLE_COUNT: StarAttr<'static> = StarAttr("reachable.count");
/// Static constant `CTX_SCALAR_PRED`.
pub(crate) const CTX_SCALAR_PRED: StarAttr<'static> = StarAttr("scalar predicate");
/// Static constant `CTX_NAV`.
pub(crate) const CTX_NAV: StarAttr<'static> = StarAttr("navigation");
/// Static constant `CTX_HAS`.
pub(crate) const CTX_HAS: StarAttr<'static> = StarAttr("has");
/// Static constant `CTX_NO`.
pub(crate) const CTX_NO: StarAttr<'static> = StarAttr("no");
/// Static constant `CTX_IS_FIRST`.
pub(crate) const CTX_IS_FIRST: StarAttr<'static> = StarAttr("is_first");
/// Static constant `CTX_IS_LAST`.
pub(crate) const CTX_IS_LAST: StarAttr<'static> = StarAttr("is_last");
/// Static constant `CTX_IS_ONLY`.
pub(crate) const CTX_IS_ONLY: StarAttr<'static> = StarAttr("is_only");
/// Static constant `CTX_FLOW_VOID`.
pub(crate) const CTX_FLOW_VOID: StarAttr<'static> = StarAttr("flow_void");
/// Static constant `CTX_EMIT`.
pub(crate) const CTX_EMIT: StarAttr<'static> = StarAttr("emit");
/// Static constant `CTX_EMIT_LINE`.
pub(crate) const CTX_EMIT_LINE: StarAttr<'static> = StarAttr("emit_line");
/// Static constant `CTX_EMIT_FIRST`.
pub(crate) const CTX_EMIT_FIRST: StarAttr<'static> = StarAttr("emit_first");
/// Static constant `CTX_KEYED`.
pub(crate) const CTX_KEYED: StarAttr<'static> = StarAttr("keyed");
/// Static constant `CTX_CYCLES`.
pub(crate) const CTX_CYCLES: StarAttr<'static> = StarAttr("cycles");
/// Static constant `CTX_LAST`.
pub(crate) const CTX_LAST: StarAttr<'static> = StarAttr("last");
/// Static constant `CTX_SCALAR_XFORM`.
pub(crate) const CTX_SCALAR_XFORM: StarAttr<'static> = StarAttr("scalar transform");
/// Static constant `CTX_BETWEEN`.
pub(crate) const CTX_BETWEEN: StarAttr<'static> = StarAttr("between");
/// Static constant `CTX_LEADING_GAP`.
pub(crate) const CTX_LEADING_GAP: StarAttr<'static> = StarAttr("leading_gap");
/// Static constant `CTX_TRAILING_GAP`.
pub(crate) const CTX_TRAILING_GAP: StarAttr<'static> = StarAttr("trailing_gap");
/// Static constant `CTX_CHAR_LEN`.
pub(crate) const CTX_CHAR_LEN: StarAttr<'static> = StarAttr("char_len");
/// Static constant `CTX_LOWER`.
pub(crate) const CTX_LOWER: StarAttr<'static> = StarAttr("lower");
/// Static constant `CTX_NATURAL_KEY`.
pub(crate) const CTX_NATURAL_KEY: StarAttr<'static> = StarAttr("natural_key");
/// Static constant `CTX_FIRST_IN_FILE`.
pub(crate) const CTX_FIRST_IN_FILE: StarAttr<'static> = StarAttr("first_in_file");
/// Static constant `CTX_PREV_IN_FILE`.
pub(crate) const CTX_PREV_IN_FILE: StarAttr<'static> = StarAttr("prev_in_file");
/// Static constant `CTX_PRIOR_COUNT_IN_FILE`.
pub(crate) const CTX_PRIOR_COUNT_IN_FILE: StarAttr<'static> = StarAttr("prior_count_in_file");
/// Static constant `CTX_COUNT_IN_FILE`.
pub(crate) const CTX_COUNT_IN_FILE: StarAttr<'static> = StarAttr("count_in_file");
/// Static constant `CTX_COUNT_MATCHES`.
pub(crate) const CTX_COUNT_MATCHES: StarAttr<'static> = StarAttr("count_matches");
/// Static constant `CTX_DISTINCT_MATCHES`.
pub(crate) const CTX_DISTINCT_MATCHES: StarAttr<'static> = StarAttr("distinct_matches");
/// Static constant `CTX_STRIP_PREFIX`.
pub(crate) const CTX_STRIP_PREFIX: StarAttr<'static> = StarAttr("strip_prefix");
/// Static constant `CTX_STRIP_SUFFIX`.
pub(crate) const CTX_STRIP_SUFFIX: StarAttr<'static> = StarAttr("strip_suffix");
/// Static constant `CTX_ANCESTOR_COUNT`.
pub(crate) const CTX_ANCESTOR_COUNT: StarAttr<'static> = StarAttr("ancestor_count");
/// Static constant `CTX_CHILD_COUNT`.
pub(crate) const CTX_CHILD_COUNT: StarAttr<'static> = StarAttr("child_count");
/// Static constant `CTX_SERIES_START`.
pub(crate) const CTX_SERIES_START: StarAttr<'static> = StarAttr("series_start");
/// Static constant `CTX_SERIES_COL`.
pub(crate) const CTX_SERIES_COL: StarAttr<'static> = StarAttr("series_col");
/// Static constant `CTX_SERIES_VALUE`.
pub(crate) const CTX_SERIES_VALUE: StarAttr<'static> = StarAttr("series_value");
/// Static constant `CTX_SERIES_DIFF`.
pub(crate) const CTX_SERIES_DIFF: StarAttr<'static> = StarAttr("series_diff");
/// Static constant `CTX_SERIES_PRIOR_MAX`.
pub(crate) const CTX_SERIES_PRIOR_MAX: StarAttr<'static> = StarAttr("series_prior_max");
/// Static constant `CTX_MAXIMUM`.
pub(crate) const CTX_MAXIMUM: StarAttr<'static> = StarAttr("maximum");
/// Static constant `CTX_DISTINCT_COUNT`.
pub(crate) const CTX_DISTINCT_COUNT: StarAttr<'static> = StarAttr("distinct_count");
/// Static constant `CTX_PATH_BEFORE`.
pub(crate) const CTX_PATH_BEFORE: StarAttr<'static> = StarAttr("path_before");
/// Static constant `CTX_FLOW_STEP_OP`.
pub(crate) const CTX_FLOW_STEP_OP: StarAttr<'static> = StarAttr("flow_step_op");
/// Static constant `CTX_FLOW_SELECTOR`.
pub(crate) const CTX_FLOW_SELECTOR: StarAttr<'static> = StarAttr("flow_selector");
/// Static constant `CTX_PATH_COUNT`.
pub(crate) const CTX_PATH_COUNT: StarAttr<'static> = StarAttr("path_count");
/// Static constant `CTX_KEY_BY`.
pub(crate) const CTX_KEY_BY: StarAttr<'static> = StarAttr("key_by");
/// Static constant `CTX_SUPPRESS_COMMENTS`.
pub(crate) const CTX_SUPPRESS_COMMENTS: StarAttr<'static> = StarAttr("suppress_comments");
/// Static constant `CTX_AUDIT_COMMENTS`.
pub(crate) const CTX_AUDIT_COMMENTS: StarAttr<'static> = StarAttr("audit_comments");
/// Static constant `CTX_SUPPRESS_SCOPED`.
pub(crate) const CTX_SUPPRESS_SCOPED: StarAttr<'static> = StarAttr("suppress_scoped");
/// Static constant `CTX_FLOW_SEL_MODE`.
pub(crate) const CTX_FLOW_SEL_MODE: &str = "flow_selector selection";
/// Static constant `CTX_SUPPRESS_SCOPE`.
pub(crate) const CTX_SUPPRESS_SCOPE: &str = "suppress_scoped scope";

/// Static constant `CTX_SEP`.
pub(crate) const CTX_SEP: &str = ": ";
/// Static constant `ERR_TOO_MANY_POS`.
pub(crate) const ERR_TOO_MANY_POS: &str = "too many positional arguments";
/// Static constant `ERR_UNEXPECTED_KWARGS`.
pub(crate) const ERR_UNEXPECTED_KWARGS: &str = "unexpected keyword arguments";
/// Static constant `ERR_DUPLICATE_ARG`.
pub(crate) const ERR_DUPLICATE_ARG: &str = "duplicate argument";
/// Static constant `ERR_MISSING_ARG`.
pub(crate) const ERR_MISSING_ARG: &str = "missing required argument";
/// Static constant `ERR_EXPECTED_STR`.
pub(crate) const ERR_EXPECTED_STR: &str = "expected string";
/// Static constant `ERR_LIST_NON_EMPTY`.
pub(crate) const ERR_LIST_NON_EMPTY: &str = "list must be non-empty";
/// Static constant `ERR_EXPECTED_STR_OR_LIST`.
pub(crate) const ERR_EXPECTED_STR_OR_LIST: &str = "expected string or list of strings";
/// Static constant `ERR_EXPECTED_INT`.
pub(crate) const ERR_EXPECTED_INT: &str = "expected integer";
/// Static constant `ERR_EXPECTED_NON_NEG_INT`.
pub(crate) const ERR_EXPECTED_NON_NEG_INT: &str = "expected non-negative integer";
/// Static constant `ERR_EXPECTED_RYO_VAL`.
pub(crate) const ERR_EXPECTED_RYO_VAL: &str = "expected Ryo builder value";
/// Static constant `ERR_EXPECTED_HANDLE`.
pub(crate) const ERR_EXPECTED_HANDLE: &str = "expected Selector or Branch handle";
/// Static constant `ERR_EXPECTED_SELECTOR`.
pub(crate) const ERR_EXPECTED_SELECTOR: &str = "expected Selector";
/// Static constant `ERR_EXPECTED_SINGLE_SELECTOR`.
pub(crate) const ERR_EXPECTED_SINGLE_SELECTOR: &str = "expected single-file Selector";
/// Static constant `ERR_EXPECTED_BRANCH`.
pub(crate) const ERR_EXPECTED_BRANCH: &str = "expected Branch";
/// Static constant `ERR_BLANK_LANG`.
pub(crate) const ERR_BLANK_LANG: &str = "select.lang requires a non-empty trimmed language name";
/// Static constant `ERR_KIND_ARG`.
pub(crate) const ERR_KIND_ARG: &str = "kind expects string, list of strings, or not_(...)";
/// Static constant `ERR_KIND_MODIFIER`.
pub(crate) const ERR_KIND_MODIFIER: &str = "only not_(...) is valid as a kind modifier";
/// Static constant `ERR_KIND_NOT_STR`.
pub(crate) const ERR_KIND_NOT_STR: &str =
    "not_(...) kind selector requires string or list of strings";
/// Static constant `ERR_BOUND_ONLY_SPAN`.
pub(crate) const ERR_BOUND_ONLY_SPAN: &str =
    "line_start/next_line attributes are valid only inside .span(start, end)";
/// Static constant `ERR_EXPECTED_PROP_OR_EXPR`.
pub(crate) const ERR_EXPECTED_PROP_OR_EXPR: &str =
    "expected property reference or scalar expression";
/// Static constant `ERR_EXPECTED_EXPR_ARG`.
pub(crate) const ERR_EXPECTED_EXPR_ARG: &str =
    "expected property reference, expression, string, integer, list, or tuple";
/// Static constant `ERR_TUPLE_MIN_TWO`.
pub(crate) const ERR_TUPLE_MIN_TWO: &str = "tuple expression requires at least 2 elements";
/// Static constant `ERR_EXPR_LIST_NON_EMPTY`.
pub(crate) const ERR_EXPR_LIST_NON_EMPTY: &str = "expression list must be non-empty";
/// Static constant `ERR_MOD_ORDERED_LIST`.
pub(crate) const ERR_MOD_ORDERED_LIST: &str =
    "ordered modifier (gt/ge/lt/le) does not accept a list";
/// Static constant `ERR_NOT_LIST_NON_EMPTY`.
pub(crate) const ERR_NOT_LIST_NON_EMPTY: &str = "not_([...]) list must be non-empty";
/// Static constant `ERR_MOD_OPERAND`.
pub(crate) const ERR_MOD_OPERAND: &str =
    "modifier expects string, integer, list of strings, property ref, or expression";
/// Static constant `ERR_UNKNOWN_PRED`.
pub(crate) const ERR_UNKNOWN_PRED: &str = "unknown predicate";
/// Static constant `ERR_UNSUPPORTED_RYO_PRED`.
pub(crate) const ERR_UNSUPPORTED_RYO_PRED: &str = "unsupported Ryo value for predicate";
/// Static constant `ERR_UNSUPPORTED_PRED_VAL`.
pub(crate) const ERR_UNSUPPORTED_PRED_VAL: &str = "unsupported predicate value";
/// Static constant `ERR_THROUGH_FIELD`.
pub(crate) const ERR_THROUGH_FIELD: &str = "through wrapper field must be string or None";
/// Static constant `ERR_THROUGH_TUPLE`.
pub(crate) const ERR_THROUGH_TUPLE: &str =
    "through tuple must be (kind, field) or (kind, field, tests)";
/// Static constant `ERR_THROUGH_LIST_NON_EMPTY`.
pub(crate) const ERR_THROUGH_LIST_NON_EMPTY: &str = "through list must be non-empty";
/// Static constant `ERR_THROUGH_LIST_ENTRY`.
pub(crate) const ERR_THROUGH_LIST_ENTRY: &str =
    "through list entries must be kind string or (kind, field[, dict]) tuple";
/// Static constant `ERR_THROUGH_ARG`.
pub(crate) const ERR_THROUGH_ARG: &str =
    "through expects (kind, field), kind string, or list of wrapper specs";
/// Static constant `ERR_WRAPPER_TUPLE_LEN`.
pub(crate) const ERR_WRAPPER_TUPLE_LEN: &str = "wrapper branch tuple must have 2 or 3 elements";
/// Static constant `ERR_WRAPPER_FIELD`.
pub(crate) const ERR_WRAPPER_FIELD: &str = "wrapper field must be string or None";
/// Static constant `ERR_WRAPPER_TESTS_DICT`.
pub(crate) const ERR_WRAPPER_TESTS_DICT: &str = "wrapper tests third tuple element must be a dict";
/// Static constant `ERR_UNSUPPORTED_WRAPPER_TEST`.
pub(crate) const ERR_UNSUPPORTED_WRAPPER_TEST: &str = "unsupported wrapper test";
/// Static constant `ERR_THROUGH_AND_OUTSIDE`.
pub(crate) const ERR_THROUGH_AND_OUTSIDE: &str =
    "navigation step cannot specify both through and outside";
/// Static constant `ERR_LINE_OUTSIDE_INSIDE`.
pub(crate) const ERR_LINE_OUTSIDE_INSIDE: &str =
    "select.line accepts at most one of outside or inside";
/// Static constant `ERR_COUNT_NON_NEG`.
pub(crate) const ERR_COUNT_NON_NEG: &str = "count expects a non-negative integer";
/// Static constant `ERR_STAGE1_COUNT_ARG`.
pub(crate) const ERR_STAGE1_COUNT_ARG: &str =
    ".count(branch, n) expects an integer or integer comparator modifier";
/// Static constant `ERR_COUNT_GT_NON_NEG`.
pub(crate) const ERR_COUNT_GT_NON_NEG: &str = "gt(n) in .count requires n >= 0";
/// Static constant `ERR_COUNT_GE_POS`.
pub(crate) const ERR_COUNT_GE_POS: &str = "ge(n) in .count requires n >= 1";
/// Static constant `ERR_COUNT_GE_RANGE`.
pub(crate) const ERR_COUNT_GE_RANGE: &str = "ge(n) count out of range";
/// Static constant `ERR_STAGE1_COUNT_MOD`.
pub(crate) const ERR_STAGE1_COUNT_MOD: &str =
    ".count supports exact n, gt(n), ge(n>=1), lt(1), le(0), or not_(0)";
/// Static constant `ERR_COUNT_PRED_ARG`.
pub(crate) const ERR_COUNT_PRED_ARG: &str =
    ".count(...) expects a non-negative integer or integer comparator modifier";
/// Static constant `ERR_COUNT_REQUIRES_BY`.
pub(crate) const ERR_COUNT_REQUIRES_BY: &str =
    ".count() on select.glob requires keyword argument `by = ...`";
/// Static constant `ERR_BY_NON_EMPTY`.
pub(crate) const ERR_BY_NON_EMPTY: &str =
    "`by = ...` requires at least one grouping property or expression";
/// Static constant `ERR_SPAN_PROP_REF`.
pub(crate) const ERR_SPAN_PROP_REF: &str =
    ".span() property ref must be .start, .end, .line_start, or .next_line";
/// Static constant `ERR_SPAN_ARG`.
pub(crate) const ERR_SPAN_ARG: &str =
    ".span() expects Selector/Branch handles or .start/.end/.line_start/.next_line";
/// Static constant `ERR_ON_LIST_NON_EMPTY`.
pub(crate) const ERR_ON_LIST_NON_EMPTY: &str = "on = [...] match keys must be non-empty";
/// Static constant `ERR_ON_LIST_ENTRY`.
pub(crate) const ERR_ON_LIST_ENTRY: &str =
    "on list elements must be property names or (left_expr, right_expr) pairs";
/// Static constant `ERR_ON_ARG`.
pub(crate) const ERR_ON_ARG: &str =
    "on = ... requires a property name, (left, right) pair, or non-empty list";
/// Static constant `ERR_JOIN_PAIR_TUPLE`.
pub(crate) const ERR_JOIN_PAIR_TUPLE: &str = "key tuple must be a 2-element (left, right) pair";
/// Static constant `ERR_ORDERED_NO_LIST`.
pub(crate) const ERR_ORDERED_NO_LIST: &str = "ordered modifier does not accept a list";
/// Static constant `ERR_PATTERN_STR_OR_NOT`.
pub(crate) const ERR_PATTERN_STR_OR_NOT: &str = "expected string or not_(string)";
/// Static constant `ERR_PATTERN_ONLY_NOT`.
pub(crate) const ERR_PATTERN_ONLY_NOT: &str =
    "only not_(...) is valid for pattern/affix/glob checks";
/// Static constant `ERR_PATTERN_NOT_STR`.
pub(crate) const ERR_PATTERN_NOT_STR: &str = "not_(...) pattern/affix/glob check requires a string";
/// Static constant `ERR_PATTERN_DYN_OR_NOT`.
pub(crate) const ERR_PATTERN_DYN_OR_NOT: &str = "expected string, expression, or not_(...)";
/// Static constant `ERR_PATTERN_NOT_DYN`.
pub(crate) const ERR_PATTERN_NOT_DYN: &str =
    "not_(...) starts_with/ends_with requires a string or scalar expression";
/// Static constant `ERR_SELECTOR_LIST_NON_EMPTY`.
pub(crate) const ERR_SELECTOR_LIST_NON_EMPTY: &str = "selector list must be non-empty";
/// Static constant `ERR_SUPPRESS_ARG`.
pub(crate) const ERR_SUPPRESS_ARG: &str =
    "suppress expects suppress_comments(...), suppress_scoped(...), or audit_comments(...)";
/// Static constant `ERR_KIND_REQUIRED`.
pub(crate) const ERR_KIND_REQUIRED: &str = "contains/ancestor/nearest requires a kind argument";
/// Static constant `ERR_CONCAT_MIN_TWO`.
pub(crate) const ERR_CONCAT_MIN_TWO: &str = "concat requires at least 2 text arguments";
/// Static constant `ERR_EXPECTED_SERIES`.
pub(crate) const ERR_EXPECTED_SERIES: &str = "expected series value";
/// Static constant `ERR_FLOW_SEL_OPS_ITEM`.
pub(crate) const ERR_FLOW_SEL_OPS_ITEM: &str =
    "flow_selector operators must be flow_step_op(...) values";
/// Static constant `ERR_FLOW_SEL_OPS_LIST`.
pub(crate) const ERR_FLOW_SEL_OPS_LIST: &str = "flow_selector operators must be a list";
/// Static constant `ERR_FLOW_SEL_MODE_VAL`.
pub(crate) const ERR_FLOW_SEL_MODE_VAL: &str = "expected \"all\" or non-negative integer";
/// Static constant `ERR_PATH_COUNT_LIST`.
pub(crate) const ERR_PATH_COUNT_LIST: &str =
    "path_count selectors must be a list of flow_selector(...) values";
/// Static constant `ERR_PATH_COUNT_NON_EMPTY`.
pub(crate) const ERR_PATH_COUNT_NON_EMPTY: &str = "path_count selectors list must be non-empty";
/// Static constant `ERR_PATH_COUNT_ITEM`.
pub(crate) const ERR_PATH_COUNT_ITEM: &str =
    "path_count selectors must be flow_selector(...) values";
/// Static constant `ERR_KEYED_SINGLE`.
pub(crate) const ERR_KEYED_SINGLE: &str = "keyed expects a single-file Selector";
/// Static constant `ERR_SUPPRESS_SCOPE_VAL`.
pub(crate) const ERR_SUPPRESS_SCOPE_VAL: &str = "expected \"finding\" or Selector/Branch handle";
/// Static constant `ERR_EXPECTED_BOOL_OR_NONE`.
pub(crate) const ERR_EXPECTED_BOOL_OR_NONE: &str = "expected bool or None";
/// Static constant `ERR_PATH_MATCHES_MOD`.
pub(crate) const ERR_PATH_MATCHES_MOD: &str = "path_matches modifier must be not_(...)";
/// Static constant `ERR_PATH_MATCHES_NOT_STR`.
pub(crate) const ERR_PATH_MATCHES_NOT_STR: &str =
    "not_(...) in path_matches requires string or list of strings";
/// Static constant `ERR_PATH_MATCHES_ARG`.
pub(crate) const ERR_PATH_MATCHES_ARG: &str =
    "path_matches expects regex string, not_(...), or list";
/// Static constant `ERR_UNKNOWN_GLOB_OPT`.
pub(crate) const ERR_UNKNOWN_GLOB_OPT: &str = "unknown select.glob option";
/// Static constant `ERR_GLOB_MIX_DIR_FILE`.
pub(crate) const ERR_GLOB_MIX_DIR_FILE: &str =
    "select.glob cannot mix trailing-'/' directory globs with file globs";
/// Static constant `ERR_CROSS_HAS_REQUIRES_ON`.
pub(crate) const ERR_CROSS_HAS_REQUIRES_ON: &str = "cross-file .has(other, on = ...) requires keyword argument `on = ...` (Cartesian products are forbidden)";
/// Static constant `ERR_CROSS_NO_REQUIRES_ON`.
pub(crate) const ERR_CROSS_NO_REQUIRES_ON: &str = "cross-file .no(other, on = ...) requires keyword argument `on = ...` (Cartesian products are forbidden)";
/// Static constant `ERR_DIR_CHAIN_AST`.
pub(crate) const ERR_DIR_CHAIN_AST: &str = "cannot chain .ast() onto a trailing-'/' directory glob";
/// Static constant `ERR_DIR_CHAIN_CONTENTS`.
pub(crate) const ERR_DIR_CHAIN_CONTENTS: &str =
    "cannot chain .contents() onto a trailing-'/' directory glob";
/// Static constant `ERR_DIR_CHAIN_LINE`.
pub(crate) const ERR_DIR_CHAIN_LINE: &str =
    "cannot chain .line() onto a trailing-'/' directory glob";
/// Static constant `ERR_DIR_HAS_NO_EMPTY`.
pub(crate) const ERR_DIR_HAS_NO_EMPTY: &str =
    "directory .has()/.no() requires at least one filename";
/// Static constant `ERR_GLOB_HAS_NO_DIR`.
pub(crate) const ERR_GLOB_HAS_NO_DIR: &str =
    ".has(filename)/.no(filename) on select.glob requires a trailing-'/' directory pattern";
/// Static constant `ERR_UNEXPECTED_GLOB_METHOD`.
pub(crate) const ERR_UNEXPECTED_GLOB_METHOD: &str = "unexpected glob method";
/// Static constant `ERR_HAS_EMPTY`.
pub(crate) const ERR_HAS_EMPTY: &str =
    ".has() requires at least one branch, condition, or selector with `on = ...`";
/// Static constant `ERR_HAS_ITEM`.
pub(crate) const ERR_HAS_ITEM: &str = ".has() expects Branch values or predicate conditions";
/// Static constant `ERR_NO_EMPTY`.
pub(crate) const ERR_NO_EMPTY: &str =
    ".no() requires at least one branch or selector with `on = ...`";
/// Static constant `ERR_NO_FIRST_LAST`.
pub(crate) const ERR_NO_FIRST_LAST: &str = ".no() cannot wrap a branch with .first() or .last()";
/// Static constant `ERR_COUNT_FIRST_LAST`.
pub(crate) const ERR_COUNT_FIRST_LAST: &str =
    ".count() cannot wrap a branch with .first() or .last()";
/// Static constant `ERR_CHAIN_ON_CROSS`.
pub(crate) const ERR_CHAIN_ON_CROSS: &str =
    "cannot chain single-file operations onto a cross-file selector";
/// Static constant `ERR_LINE_NAV_AXIS`.
pub(crate) const ERR_LINE_NAV_AXIS: &str =
    "line selectors support only .prev(...) and .next(...) navigation";
/// Static constant `ERR_LINE_NAV_PATH`.
pub(crate) const ERR_LINE_NAV_PATH: &str =
    "line .prev/.next does not support through/outside paths";
/// Static constant `ERR_LINE_NAV_KIND`.
pub(crate) const ERR_LINE_NAV_KIND: &str =
    "line navigation (.prev/.next) does not accept AST node kind filters";
/// Static constant `ERR_CYCLES_FROM`.
pub(crate) const ERR_CYCLES_FROM: &str = ".cycles() requires keyword argument `from_ = ...`";
/// Static constant `ERR_CYCLES_TO`.
pub(crate) const ERR_CYCLES_TO: &str = ".cycles() requires keyword argument `to = ...`";
/// Static constant `ERR_REACHABLE_FROM`.
pub(crate) const ERR_REACHABLE_FROM: &str = ".reachable() requires keyword argument `from_ = ...`";
/// Static constant `ERR_REACHABLE_TO`.
pub(crate) const ERR_REACHABLE_TO: &str = ".reachable() requires keyword argument `to = ...`";
/// Static constant `ERR_DIR_UNSUPPORTED_FILTER`.
pub(crate) const ERR_DIR_UNSUPPORTED_FILTER: &str =
    "directory companion .has()/.no() does not support executable, readable, or module filters";
/// Static constant `ERR_NUM_ON_TEXT_PROP`.
pub(crate) const ERR_NUM_ON_TEXT_PROP: &str =
    "numeric comparison is invalid on a text syntax property";
/// Static constant `ERR_EXPR_AS_INLINE`.
pub(crate) const ERR_EXPR_AS_INLINE: &str =
    "expression or tuple value cannot lower as an inline fact test";
/// Static constant `ERR_LINE_FORBIDDEN_PRED`.
pub(crate) const ERR_LINE_FORBIDDEN_PRED: &str =
    "line anchor does not support tag or operator predicates";
/// Static constant `ERR_AFFIX_VALUE`.
pub(crate) const ERR_AFFIX_VALUE: &str =
    "starts_with/ends_with/matches requires string, list of strings, or not_(...)";
/// Static constant `ERR_CONTENTS_AFFIX`.
pub(crate) const ERR_CONTENTS_AFFIX: &str =
    "select.contents starts_with/ends_with/matches requires string, list, or not_(...)";
/// Static constant `ERR_CAPTURE_STR`.
pub(crate) const ERR_CAPTURE_STR: &str = "capture predicate requires a regex string";
/// Static constant `ERR_TAG_VALUE`.
pub(crate) const ERR_TAG_VALUE: &str = "tag predicate requires string or list of strings";
/// Static constant `ERR_LINE_POS_INT`.
pub(crate) const ERR_LINE_POS_INT: &str = "line predicate requires a positive integer";
/// Static constant `ERR_LINE_HEAD_BOOL`.
pub(crate) const ERR_LINE_HEAD_BOOL: &str = "line_head predicate requires True";
/// Static constant `ERR_CONTENTS_FORBIDDEN_PRED`.
pub(crate) const ERR_CONTENTS_FORBIDDEN_PRED: &str =
    "select.contents does not support op, tag, line, or line_head predicates";
/// Static constant `ERR_MATERIALIZE_STACK`.
pub(crate) const ERR_MATERIALIZE_STACK: &str = "selector materialization stack invariant violated";
/// Static constant `ERR_INVALID_ARG_IDX`.
pub(crate) const ERR_INVALID_ARG_IDX: &str = "argument index out of bounds in unpacked call input";
/// Static constant `ERR_MISSING_ARITH_OPERAND`.
pub(crate) const ERR_MISSING_ARITH_OPERAND: &str =
    "missing operand for scalar binary arithmetic operation";
