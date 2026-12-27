//! Constants for the `sqlparser` syntax-tree adapter.

/// Leading UTF-8 byte order mark stripped before tokenization.
pub(super) const BOM: char = '\u{feff}';

/// Base-10 decimal radix reported for SQL numeric literals.
pub(super) const SQL_DECIMAL_RADIX: i64 = 10;

/// Initial stack capacity for preorder traversal.
pub(super) const WALK_STACK_INIT_CAP: usize = 64;

/// Maximum retained node vector capacity in worker storage across files.
pub(super) const SOFT_CAP_NODES: usize = 8_192;

/// Maximum retained lexeme vector capacity in worker storage across files.
pub(super) const SOFT_CAP_LEXEMES: usize = 32_768;

/// Maximum retained decoded text buffer capacity in worker storage across files (`32 KiB`).
pub(super) const SOFT_CAP_TEXT_BYTES: usize = 32 * 1024;

/// Maximum retained line-start table capacity in worker storage across files.
pub(super) const SOFT_CAP_LINES: usize = 4_096;

/// Prefix length of SQL double-dash single-line comments (`--`).
pub(super) const DASH_COMMENT_PREFIX_LEN: usize = 2;

/// Delimiter length of SQL block comments (`/*` and `*/`).
pub(super) const BLOCK_COMMENT_DELIM_LEN: usize = 2;

/// SQL double-dash line comment prefix.
pub(super) const DASH_COMMENT_PREFIX: &str = "--";

/// Empty text sentinel for unqualified names.
pub(super) const EMPTY_TEXT: &str = "";

/// Dotted identifier separator.
pub(super) const DOT_SEP: &str = ".";

/// Wildcard star spelling.
pub(super) const STAR_TEXT: &str = "*";

/// Qualified wildcard suffix `.*`.
pub(super) const DOT_STAR_SUFFIX: &str = ".*";

/// SQL single-quote escape pair `''`.
pub(super) const ESCAPED_SINGLE_QUOTE: &str = "''";

/// SQL single-quote text.
pub(super) const SINGLE_QUOTE_TEXT: &str = "'";

/// SQL double-quote escape pair `""`.
pub(super) const ESCAPED_DOUBLE_QUOTE: &str = "\"\"";

/// SQL double-quote text.
pub(super) const DOUBLE_QUOTE_TEXT: &str = "\"";

/// SQL backtick escape pair.
pub(super) const ESCAPED_BACKTICK: &str = "``";

/// SQL backtick text.
pub(super) const BACKTICK_TEXT: &str = "`";

/// SQL dollar-quote prefix `$$`.
pub(super) const DOLLAR_QUOTE_PREFIX: &str = "$$";

/// Lowercase raw string prefix `r'`.
pub(super) const RAW_LOWER_PREFIX: &str = "r'";

/// Uppercase raw string prefix `R'`.
pub(super) const RAW_UPPER_PREFIX: &str = "R'";

/// SQL keyword texts matched during AST span anchoring.
pub(super) const KW_WHERE: &str = "where";
/// SQL `FROM` keyword.
pub(super) const KW_FROM: &str = "from";
/// SQL `AS` keyword.
pub(super) const KW_AS: &str = "as";
/// SQL `HAVING` keyword.
pub(super) const KW_HAVING: &str = "having";
/// SQL `GROUP` keyword.
pub(super) const KW_GROUP: &str = "group";
/// SQL `ORDER` keyword.
pub(super) const KW_ORDER: &str = "order";
/// SQL `LIMIT` keyword.
pub(super) const KW_LIMIT: &str = "limit";
/// SQL `OFFSET` keyword.
pub(super) const KW_OFFSET: &str = "offset";
/// SQL `ON` keyword.
pub(super) const KW_ON: &str = "on";
/// SQL `USING` keyword.
pub(super) const KW_USING: &str = "using";
/// SQL `WHEN` keyword.
pub(super) const KW_WHEN: &str = "when";
/// SQL `ELSE` keyword.
pub(super) const KW_ELSE: &str = "else";
/// SQL `CAST` keyword.
pub(super) const KW_CAST: &str = "cast";
/// SQL `OVER` keyword.
pub(super) const KW_OVER: &str = "over";
/// SQL `JOIN` keyword.
pub(super) const KW_JOIN: &str = "join";
/// SQL `APPLY` keyword.
pub(super) const KW_APPLY: &str = "apply";
/// SQL `INNER` keyword.
pub(super) const KW_INNER: &str = "inner";
/// SQL `LEFT` keyword.
pub(super) const KW_LEFT: &str = "left";
/// SQL `RIGHT` keyword.
pub(super) const KW_RIGHT: &str = "right";
/// SQL `FULL` keyword.
pub(super) const KW_FULL: &str = "full";
/// SQL `OUTER` keyword.
pub(super) const KW_OUTER: &str = "outer";
/// SQL `CROSS` keyword.
pub(super) const KW_CROSS: &str = "cross";
/// SQL `NATURAL` keyword.
pub(super) const KW_NATURAL: &str = "natural";
/// SQL `SEMI` keyword.
pub(super) const KW_SEMI: &str = "semi";
/// SQL `ANTI` keyword.
pub(super) const KW_ANTI: &str = "anti";
/// SQL `STRAIGHT_JOIN` keyword.
pub(super) const KW_STRAIGHT_JOIN: &str = "straight_join";
/// SQL `GLOBAL` keyword.
pub(super) const KW_GLOBAL: &str = "global";
/// SQL `ASOF` keyword.
pub(super) const KW_ASOF: &str = "asof";
/// SQL `ASC` keyword.
pub(super) const KW_ASC: &str = "asc";
/// SQL `DESC` keyword.
pub(super) const KW_DESC: &str = "desc";
/// SQL `NULLS` keyword.
pub(super) const KW_NULLS: &str = "nulls";
/// SQL `FIRST` keyword.
pub(super) const KW_FIRST: &str = "first";
/// SQL `LAST` keyword.
pub(super) const KW_LAST: &str = "last";
/// SQL `CREATE` keyword.
pub(super) const KW_CREATE: &str = "create";
/// SQL `ALTER` keyword.
pub(super) const KW_ALTER: &str = "alter";
/// SQL `VALUES` keyword.
pub(super) const KW_VALUES: &str = "values";
/// SQL `VALUE` keyword.
pub(super) const KW_VALUE: &str = "value";
/// SQL `FETCH` keyword.
pub(super) const KW_FETCH: &str = "fetch";
/// SQL `EXISTS` keyword.
pub(super) const KW_EXISTS: &str = "exists";
/// SQL `NOT` keyword.
pub(super) const KW_NOT: &str = "not";
/// SQL `IS` keyword.
pub(super) const KW_IS: &str = "is";
/// SQL `NULL` keyword.
pub(super) const KW_NULL: &str = "null";
/// SQL `TRUE` keyword.
pub(super) const KW_TRUE: &str = "true";
/// SQL `FALSE` keyword.
pub(super) const KW_FALSE: &str = "false";
/// SQL `UNKNOWN` keyword.
pub(super) const KW_UNKNOWN: &str = "unknown";
/// SQL `TRY_CAST` keyword.
pub(super) const KW_TRY_CAST: &str = "try_cast";
/// SQL `SAFE_CAST` keyword.
pub(super) const KW_SAFE_CAST: &str = "safe_cast";

/// Canonical SQL set-operation names.
pub(super) const SET_UNION: &str = "union";
/// Canonical `UNION ALL` name.
pub(super) const SET_UNION_ALL: &str = "union-all";
/// Canonical `UNION DISTINCT` name.
pub(super) const SET_UNION_DISTINCT: &str = "union-distinct";
/// Canonical `INTERSECT` name.
pub(super) const SET_INTERSECT: &str = "intersect";
/// Canonical `INTERSECT ALL` name.
pub(super) const SET_INTERSECT_ALL: &str = "intersect-all";
/// Canonical `INTERSECT DISTINCT` name.
pub(super) const SET_INTERSECT_DISTINCT: &str = "intersect-distinct";
/// Canonical `EXCEPT` name.
pub(super) const SET_EXCEPT: &str = "except";
/// Canonical `EXCEPT ALL` name.
pub(super) const SET_EXCEPT_ALL: &str = "except-all";
/// Canonical `EXCEPT DISTINCT` name.
pub(super) const SET_EXCEPT_DISTINCT: &str = "except-distinct";

/// Canonical SQL join kind names.
pub(super) const JOIN_BARE: &str = "bare";
/// Canonical `INNER JOIN` name.
pub(super) const JOIN_INNER: &str = "inner";
/// Canonical `LEFT JOIN` name.
pub(super) const JOIN_LEFT: &str = "left";
/// Canonical `LEFT OUTER JOIN` name.
pub(super) const JOIN_LEFT_OUTER: &str = "left-outer";
/// Canonical `RIGHT JOIN` name.
pub(super) const JOIN_RIGHT: &str = "right";
/// Canonical `RIGHT OUTER JOIN` name.
pub(super) const JOIN_RIGHT_OUTER: &str = "right-outer";
/// Canonical `FULL OUTER JOIN` name.
pub(super) const JOIN_FULL_OUTER: &str = "full-outer";
/// Canonical `CROSS JOIN` name.
pub(super) const JOIN_CROSS: &str = "cross";
/// Canonical `NATURAL JOIN` name.
pub(super) const JOIN_NATURAL: &str = "natural";
/// Canonical `SEMI JOIN` name.
pub(super) const JOIN_SEMI: &str = "semi";
/// Canonical `ANTI JOIN` name.
pub(super) const JOIN_ANTI: &str = "anti";
/// Canonical `CROSS APPLY` name.
pub(super) const JOIN_CROSS_APPLY: &str = "cross-apply";
/// Canonical `OUTER APPLY` name.
pub(super) const JOIN_OUTER_APPLY: &str = "outer-apply";
/// Canonical `ASOF JOIN` name.
pub(super) const JOIN_ASOF: &str = "asof";
/// Canonical `STRAIGHT_JOIN` name.
pub(super) const JOIN_STRAIGHT: &str = "straight";
/// Canonical `ARRAY JOIN` name.
pub(super) const JOIN_ARRAY: &str = "array";

/// Canonical SQL predicate, cast, and literal names.
pub(super) const PRED_IS_NULL: &str = "is-null";
/// Canonical `IS NOT NULL` name.
pub(super) const PRED_IS_NOT_NULL: &str = "is-not-null";
/// Canonical `TRY_CAST` name.
pub(super) const CAST_TRY: &str = "try-cast";
/// Canonical `SAFE_CAST` name.
pub(super) const CAST_SAFE: &str = "safe-cast";
/// Canonical `::` cast name.
pub(super) const CAST_DOUBLE_COLON: &str = "::";
/// Canonical boolean `true` spelling.
pub(super) const LIT_TRUE: &str = "true";
/// Canonical boolean `false` spelling.
pub(super) const LIT_FALSE: &str = "false";
/// Canonical `null` spelling.
pub(super) const LIT_NULL: &str = "null";

/// Lexical binding kind label for a SQL Common Table Expression (`WITH`).
pub(super) const BINDING_KIND_CTE: &str = "cte";
/// Lexical binding kind label for an explicit SQL `FROM`/`JOIN` table alias.
pub(super) const BINDING_KIND_TABLE_ALIAS: &str = "table-alias";
/// Lexical binding kind label for an unaliased SQL `FROM`/`JOIN` table source.
pub(super) const BINDING_KIND_TABLE: &str = "table";
