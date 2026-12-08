//! Static messages, metric literals, and keyword spellings for typed query checking.

use instrumentation::{CountName, count_literal};

/// Measurement count key recording typed step count in `plan.typing`.
pub(crate) const ROWS_IN: CountName = count_literal(b"rows_in");

/// Valid render contexts admitted by `render-syntax`.
pub(crate) const RENDER_CONTEXTS: &[&str] = &[
    "assignment-target",
    "attribute-receiver",
    "positional-argument",
];

/// Graph root, source, and destination columns differ in kind.
pub(crate) const FAULT_MATCHING_GRAPH_ENTITIES: &str =
    "expected root, source and destination columns of the same kind";
/// Graph root and edge partition key kinds differ.
pub(crate) const FAULT_MATCHING_GRAPH_KEYS: &str =
    "expected matching partition key kinds in roots and edges";
/// Graph edge order column is not numeric.
pub(crate) const FAULT_NUMERIC_GRAPH_ORDER: &str = "expected a numeric edge order column";
/// Worklist state/before/after/lower/upper kinds differ.
pub(crate) const FAULT_MATCHING_STATES: &str =
    "expected state, before, after, lower and upper columns of the same kind";
/// Required argument is missing.
pub(crate) const FAULT_MISSING: &str = "the argument is missing";
/// Expected a single name.
pub(crate) const FAULT_EXPECTED_NAME: &str = "expected one name";
/// Expected a list of names.
pub(crate) const FAULT_EXPECTED_NAMES: &str = "expected a list of names";
/// Expected a relation or step input.
pub(crate) const FAULT_EXPECTED_INPUT: &str = "expected a relation or a step";
/// Expected a map argument.
pub(crate) const FAULT_EXPECTED_MAP: &str = "expected a map";
/// Expected a `[side, column]` pair.
pub(crate) const FAULT_EXPECTED_SIDE_AND_COLUMN: &str = "expected a side and a column";
/// Expected `left` or `right`.
pub(crate) const FAULT_EXPECTED_SIDE: &str = "expected left or right";
/// Right input columns do not match left input columns.
pub(crate) const FAULT_SAME_COLUMNS: &str = "expected the same columns as the left input";
/// Left and right key lists differ in length or are empty.
pub(crate) const FAULT_MATCHING_KEYS: &str =
    "expected as many left keys as right keys, and at least one";
/// Invalid axis direction keyword.
pub(crate) const FAULT_EXPECTED_DIRECTION: &str = "expected parent, child, ancestor, descendant, nearest-ancestor, previous-sibling or next-sibling";
/// Invalid `as-of` bound keyword.
pub(crate) const FAULT_EXPECTED_BOUND: &str = "expected before, at-or-before, after or at-or-after";
/// Invalid `rows` `from` argument.
pub(crate) const FAULT_EXPECTED_ROWS: &str =
    "expected a parameter that holds a list of tables, or a list of rows, each a list of text";
/// Sibling axis over a relation other than native child edges.
pub(crate) const FAULT_SIBLING_OVER_TREE: &str = "a sibling direction walks the relation \"syntax-child\", the edges that keep the children's order";
/// Undeclared parameter.
pub(crate) const FAULT_UNDECLARED: &str = "an undeclared parameter";
/// Invalid `extend` value kind (numbers and parameters only).
pub(crate) const FAULT_NUMBERS_AND_PARAMETERS_ONLY: &str =
    "only numbers and parameters extend a table";
/// Expected a text-typed column.
pub(crate) const FAULT_EXPECTED_TEXT_COLUMN: &str = "expected a column of text";
/// Expected a tables parameter.
pub(crate) const FAULT_EXPECTED_TABLES: &str = "expected a parameter that holds a list of tables";
/// Expected a text-sets parameter.
pub(crate) const FAULT_EXPECTED_TEXT_SETS: &str =
    "expected a parameter that holds a list of sets of text";
/// Operation does not exist.
pub(crate) const FAULT_NO_SUCH_OPERATION: &str = "no such operation";
/// `select` cannot be called as an operator.
pub(crate) const FAULT_NOT_A_CALL: &str = "select is written as a select, not called";

/// Fragment contract failure when the returned step was never produced.
pub(crate) const MSG_RETURNED_STEP_MISSING: &str = "the returned step was not produced";

/// Affix test spelling for regex match test.
pub(crate) const TEST_MATCHES: &str = "matches";

/// Scalar function spelling for `concat`.
pub(crate) const FN_CONCAT: &str = "concat";
/// Scalar function spelling for `pascal`.
pub(crate) const FN_PASCAL: &str = "pascal";
/// Scalar function spelling for `camel`.
pub(crate) const FN_CAMEL: &str = "camel";
/// Scalar function spelling for `snake`.
pub(crate) const FN_SNAKE: &str = "snake";
/// Scalar function spelling for `kebab`.
pub(crate) const FN_KEBAB: &str = "kebab";
/// Scalar function spelling for `lower`.
pub(crate) const FN_LOWER: &str = "lower";

/// Arity phrasing for variadic two-plus argument functions.
pub(crate) const ARITY_AT_LEAST_TWO: &str = "at least two arguments";
/// Arity phrasing for single-argument functions.
pub(crate) const ARITY_ONE: &str = "one argument";

/// List separator for allowed vocabulary words.
pub(crate) const SEP_COMMA_SPACE: &str = ", ";
/// Conjunction separator for join side aliases.
pub(crate) const SEP_AND: &str = " and ";

/// Operator spelling rejected when `select` is called as a function.
pub(crate) const OP_SELECT: &str = "select";
/// Output column appended by `axis`.
pub(crate) const COL_RELATED: &str = "related";
/// Node identifier column required by `axis` on `from` and `domain`.
pub(crate) const COL_ID: &str = "id";
/// Parent endpoint column required by `axis` on `relation`.
pub(crate) const COL_PARENT: &str = "parent";
/// Child endpoint column required by `axis` on `relation`.
pub(crate) const COL_CHILD: &str = "child";

/// Relation signature type spelling for node cells.
pub(crate) const TYPE_NODE: &str = "node";
/// Relation signature type spelling for text cells.
pub(crate) const TYPE_TEXT: &str = "text";
/// Relation signature type spelling for symbol cells.
pub(crate) const TYPE_SYMBOL: &str = "symbol";
/// Relation signature type spelling for file cells.
pub(crate) const TYPE_FILE: &str = "file";
/// Relation signature type spelling for span cells.
pub(crate) const TYPE_SPAN: &str = "span";
/// Relation signature type spelling for integer cells.
pub(crate) const TYPE_INTEGER: &str = "integer";
/// Relation signature type spelling for numeric cells.
pub(crate) const TYPE_NUMBER: &str = "number";
/// Relation signature type spelling for boolean flag cells.
pub(crate) const TYPE_FLAG: &str = "flag";

/// Indefinite article before vowel-leading column names.
pub(crate) const ARTICLE_AN: &str = "an";
/// Indefinite article before consonant-leading column names.
pub(crate) const ARTICLE_A: &str = "a";
