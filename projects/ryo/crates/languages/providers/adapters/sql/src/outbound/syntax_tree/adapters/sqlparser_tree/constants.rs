//! Constants for the `sqlparser` syntax-tree adapter.

/// Behavioral identity digest encoding parser dialect/settings for warm-cache isolation.
pub(super) const PROVIDER_IDENTITY: &str = "sql:sqlparser_tree";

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
/// SQL `FORMAT` keyword inside `CAST(... FORMAT ...)`.
pub(super) const KW_FORMAT: &str = "format";

/// SQL multi-word `DataType` continuation keywords after `::`.
pub(super) const KW_PRECISION: &str = "precision";
/// SQL `VARYING` type tail keyword.
pub(super) const KW_VARYING: &str = "varying";
/// SQL `WITH` type tail keyword.
pub(super) const KW_WITH: &str = "with";
/// SQL `WITHOUT` type tail keyword.
pub(super) const KW_WITHOUT: &str = "without";
/// SQL `TIME` type tail keyword.
pub(super) const KW_TIME: &str = "time";
/// SQL `ZONE` type tail keyword.
pub(super) const KW_ZONE: &str = "zone";
/// SQL `LOCAL` type tail keyword.
pub(super) const KW_LOCAL: &str = "local";
/// SQL `ARRAY` type tail keyword.
pub(super) const KW_ARRAY: &str = "array";
/// SQL `UNSIGNED` type tail keyword.
pub(super) const KW_UNSIGNED: &str = "unsigned";
/// SQL `SIGNED` type tail keyword.
pub(super) const KW_SIGNED: &str = "signed";
/// SQL `CHARACTER` type tail keyword.
pub(super) const KW_CHARACTER: &str = "character";
/// SQL `SET` type tail / statement keyword.
pub(super) const KW_SET: &str = "SET";
/// SQL `INT` type tail keyword.
pub(super) const KW_INT: &str = "int";
/// SQL `INTEGER` type tail keyword.
pub(super) const KW_INTEGER: &str = "integer";

/// Uppercase SQL statement prefix keywords anchored on `OtherStmt` productions.
pub(super) const STMT_KW_EXPLAIN: &str = "EXPLAIN";
/// `DESCRIBE` statement prefix.
pub(super) const STMT_KW_DESCRIBE: &str = "DESCRIBE";
/// `DESC` statement prefix.
pub(super) const STMT_KW_DESC: &str = "DESC";
/// `CREATE` statement prefix.
pub(super) const STMT_KW_CREATE: &str = "CREATE";
/// `ALTER` statement prefix.
pub(super) const STMT_KW_ALTER: &str = "ALTER";
/// `DROP` statement prefix.
pub(super) const STMT_KW_DROP: &str = "DROP";
/// `MERGE` statement prefix.
pub(super) const STMT_KW_MERGE: &str = "MERGE";
/// `DECLARE` statement prefix.
pub(super) const STMT_KW_DECLARE: &str = "DECLARE";
/// `COPY` statement prefix.
pub(super) const STMT_KW_COPY: &str = "COPY";
/// `INSERT` statement prefix.
pub(super) const STMT_KW_INSERT: &str = "INSERT";
/// `CACHE` statement prefix.
pub(super) const STMT_KW_CACHE: &str = "CACHE";
/// `UNLOAD` statement prefix.
pub(super) const STMT_KW_UNLOAD: &str = "UNLOAD";
/// `EXPORT` statement prefix.
pub(super) const STMT_KW_EXPORT: &str = "EXPORT";
/// `ANALYZE` statement prefix.
pub(super) const STMT_KW_ANALYZE: &str = "ANALYZE";
/// `TRUNCATE` statement prefix.
pub(super) const STMT_KW_TRUNCATE: &str = "TRUNCATE";
/// `ATTACH` statement prefix.
pub(super) const STMT_KW_ATTACH: &str = "ATTACH";
/// `OPTIMIZE` statement prefix.
pub(super) const STMT_KW_OPTIMIZE: &str = "OPTIMIZE";
/// `LOAD` statement prefix.
pub(super) const STMT_KW_LOAD: &str = "LOAD";
/// `PREPARE` statement prefix.
pub(super) const STMT_KW_PREPARE: &str = "PREPARE";
/// `EXECUTE` statement prefix.
pub(super) const STMT_KW_EXECUTE: &str = "EXECUTE";
/// `ASSERT` statement prefix.
pub(super) const STMT_KW_ASSERT: &str = "ASSERT";
/// `CALL` statement prefix.
pub(super) const STMT_KW_CALL: &str = "CALL";
/// `SHOW` statement prefix.
pub(super) const STMT_KW_SHOW: &str = "SHOW";
/// `CASE` statement prefix.
pub(super) const STMT_KW_CASE: &str = "CASE";
/// `IF` statement prefix.
pub(super) const STMT_KW_IF: &str = "IF";
/// `WHILE` statement prefix.
pub(super) const STMT_KW_WHILE: &str = "WHILE";
/// `BEGIN` statement prefix.
pub(super) const STMT_KW_BEGIN: &str = "BEGIN";
/// `START` statement prefix.
pub(super) const STMT_KW_START: &str = "START";
/// `RAISE` statement prefix.
pub(super) const STMT_KW_RAISE: &str = "RAISE";
/// `RAISERROR` statement prefix.
pub(super) const STMT_KW_RAISERROR: &str = "RAISERROR";
/// `THROW` statement prefix.
pub(super) const STMT_KW_THROW: &str = "THROW";
/// `PRINT` statement prefix.
pub(super) const STMT_KW_PRINT: &str = "PRINT";
/// `WAITFOR` statement prefix.
pub(super) const STMT_KW_WAITFOR: &str = "WAITFOR";
/// `RETURN` statement prefix.
pub(super) const STMT_KW_RETURN: &str = "RETURN";
/// `COMMENT` statement prefix.
pub(super) const STMT_KW_COMMENT: &str = "COMMENT";
/// `UNCACHE` statement prefix.
pub(super) const STMT_KW_UNCACHE: &str = "UNCACHE";
/// `PRAGMA` statement prefix.
pub(super) const STMT_KW_PRAGMA: &str = "PRAGMA";
/// `PUT` statement prefix.
pub(super) const STMT_KW_PUT: &str = "PUT";
/// `INSTALL` statement prefix.
pub(super) const STMT_KW_INSTALL: &str = "INSTALL";
/// `DETACH` statement prefix.
pub(super) const STMT_KW_DETACH: &str = "DETACH";
/// `FETCH` statement prefix.
pub(super) const STMT_KW_FETCH: &str = "FETCH";
/// `DEALLOCATE` statement prefix.
pub(super) const STMT_KW_DEALLOCATE: &str = "DEALLOCATE";
/// `SAVEPOINT` statement prefix.
pub(super) const STMT_KW_SAVEPOINT: &str = "SAVEPOINT";
/// `RELEASE` statement prefix.
pub(super) const STMT_KW_RELEASE: &str = "RELEASE";
/// `LISTEN` statement prefix.
pub(super) const STMT_KW_LISTEN: &str = "LISTEN";
/// `UNLISTEN` statement prefix.
pub(super) const STMT_KW_UNLISTEN: &str = "UNLISTEN";
/// `NOTIFY` statement prefix.
pub(super) const STMT_KW_NOTIFY: &str = "NOTIFY";
/// `ROLLBACK` statement prefix.
pub(super) const STMT_KW_ROLLBACK: &str = "ROLLBACK";
/// `END` statement prefix.
pub(super) const STMT_KW_END: &str = "END";
/// `COMMIT` statement prefix.
pub(super) const STMT_KW_COMMIT: &str = "COMMIT";
/// `MSCK` statement prefix.
pub(super) const STMT_KW_MSCK: &str = "MSCK";
/// `OPEN` statement prefix.
pub(super) const STMT_KW_OPEN: &str = "OPEN";
/// `CLOSE` statement prefix.
pub(super) const STMT_KW_CLOSE: &str = "CLOSE";
/// `FLUSH` statement prefix.
pub(super) const STMT_KW_FLUSH: &str = "FLUSH";
/// `DISCARD` statement prefix.
pub(super) const STMT_KW_DISCARD: &str = "DISCARD";
/// `USE` statement prefix.
pub(super) const STMT_KW_USE: &str = "USE";
/// `GRANT` statement prefix.
pub(super) const STMT_KW_GRANT: &str = "GRANT";
/// `DENY` statement prefix.
pub(super) const STMT_KW_DENY: &str = "DENY";
/// `REVOKE` statement prefix.
pub(super) const STMT_KW_REVOKE: &str = "REVOKE";
/// `KILL` statement prefix.
pub(super) const STMT_KW_KILL: &str = "KILL";
/// `LOCK` statement prefix.
pub(super) const STMT_KW_LOCK: &str = "LOCK";
/// `UNLOCK` statement prefix.
pub(super) const STMT_KW_UNLOCK: &str = "UNLOCK";
/// `RENAME` statement prefix.
pub(super) const STMT_KW_RENAME: &str = "RENAME";
/// `LIST` statement prefix.
pub(super) const STMT_KW_LIST: &str = "LIST";
/// `REMOVE` statement prefix.
pub(super) const STMT_KW_REMOVE: &str = "REMOVE";
/// `VACUUM` statement prefix.
pub(super) const STMT_KW_VACUUM: &str = "VACUUM";
/// `RESET` statement prefix.
pub(super) const STMT_KW_RESET: &str = "RESET";
/// `REFRESH` statement prefix.
pub(super) const STMT_KW_REFRESH: &str = "REFRESH";

/// Canonical SQL `DataType` formatting fragments.
pub(super) const FMT_COMMA_SPACE: &str = ", ";
/// Single space separator for SQL data types.
pub(super) const FMT_SPACE: &str = " ";
/// `ARRAY` type spelling.
pub(super) const FMT_ARRAY: &str = "ARRAY";
/// Empty square brackets `[]`.
pub(super) const FMT_BRACKETS: &str = "[]";
/// Opening square bracket `[`.
pub(super) const FMT_LBRACKET: &str = "[";
/// Closing square bracket `]`.
pub(super) const FMT_RBRACKET: &str = "]";
/// Closing angle bracket `>`.
pub(super) const FMT_RANGLE: &str = ">";
/// Closing parenthesis `)`.
pub(super) const FMT_RPAREN: &str = ")";
/// `ARRAY<` prefix.
pub(super) const FMT_ARRAY_LANGLE: &str = "ARRAY<";
/// `Array(` prefix.
pub(super) const FMT_ARRAY_TITLE_LPAREN: &str = "Array(";
/// `ARRAY(` prefix.
pub(super) const FMT_ARRAY_LPAREN: &str = "ARRAY(";
/// ` NOT NULL)` suffix.
pub(super) const FMT_NOT_NULL_RPAREN: &str = " NOT NULL)";
/// ` ARRAY` suffix.
pub(super) const FMT_SPACE_ARRAY: &str = " ARRAY";
/// ` ARRAY[` prefix.
pub(super) const FMT_SPACE_ARRAY_LBRACKET: &str = " ARRAY[";
/// `ENUM` prefix.
pub(super) const FMT_ENUM: &str = "ENUM";
/// `Map(` prefix.
pub(super) const FMT_MAP_TITLE_LPAREN: &str = "Map(";
/// `MAP(` prefix.
pub(super) const FMT_MAP_LPAREN: &str = "MAP(";
/// `MAP<` prefix.
pub(super) const FMT_MAP_LANGLE: &str = "MAP<";
/// `STRUCT` spelling.
pub(super) const FMT_STRUCT: &str = "STRUCT";
/// `STRUCT(` prefix.
pub(super) const FMT_STRUCT_LPAREN: &str = "STRUCT(";
/// `STRUCT<` prefix.
pub(super) const FMT_STRUCT_LANGLE: &str = "STRUCT<";
/// `Tuple(` prefix.
pub(super) const FMT_TUPLE_LPAREN: &str = "Tuple(";
/// `UNION(` prefix.
pub(super) const FMT_UNION_LPAREN: &str = "UNION(";
/// `TABLE(` prefix.
pub(super) const FMT_TABLE_LPAREN: &str = "TABLE(";
/// ` TABLE (` infix.
pub(super) const FMT_SPACE_TABLE_LPAREN: &str = " TABLE (";
/// `TABLE` spelling.
pub(super) const FMT_TABLE: &str = "TABLE";
/// `Nested(` prefix.
pub(super) const FMT_NESTED_LPAREN: &str = "Nested(";
/// `OBJECT(` prefix.
pub(super) const FMT_OBJECT_LPAREN: &str = "OBJECT(";
/// ` OPTIONS(` prefix.
pub(super) const FMT_OPTIONS_LPAREN: &str = " OPTIONS(";
/// ` ZEROFILL` suffix.
pub(super) const FMT_ZEROFILL: &str = " ZEROFILL";
/// ` COLLATE ` infix.
pub(super) const FMT_COLLATE: &str = " COLLATE ";
/// `Nullable(` prefix.
pub(super) const FMT_NULLABLE_LPAREN: &str = "Nullable(";
/// `LowCardinality(` prefix.
pub(super) const FMT_LOW_CARD_LPAREN: &str = "LowCardinality(";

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
