//! Operator and argument spellings read during plan expansion.

/// Refusal label when a `not(...)` filter carries no inner condition.
pub(crate) const MISSING_NEGATED_CONDITION: &str = "a negated condition";
/// Refusal label when an `any(...)` filter carries no alternative branch.
pub(crate) const MISSING_ALTERNATIVE: &str = "an alternative";

/// Operator names recognized by expansion.
pub(crate) const OP_ANTIJOIN: &str = "antijoin";
/// `as-of` operator name.
pub(crate) const OP_AS_OF: &str = "as-of";
/// `axis` operator name.
pub(crate) const OP_AXIS: &str = "axis";
/// `capture` operator name.
pub(crate) const OP_CAPTURE: &str = "capture";
/// `closure` operator name.
pub(crate) const OP_CLOSURE: &str = "closure";
/// `cycles` operator name.
pub(crate) const OP_CYCLES: &str = "cycles";
/// `difference` operator name.
pub(crate) const OP_DIFFERENCE: &str = "difference";
/// `extend` operator name.
pub(crate) const OP_EXTEND: &str = "extend";
/// `fits-rendered` operator name.
pub(crate) const OP_FITS_RENDERED: &str = "fits-rendered";
/// `follow` operator name.
pub(crate) const OP_FOLLOW: &str = "follow";
/// `group-count` operator name.
pub(crate) const OP_GROUP_COUNT: &str = "group-count";
/// `group-digest` operator name.
pub(crate) const OP_GROUP_DIGEST: &str = "group-digest";
/// `group-max` operator name.
pub(crate) const OP_GROUP_MAX: &str = "group-max";
/// `group-min` operator name.
pub(crate) const OP_GROUP_MIN: &str = "group-min";
/// `group-ordinal` operator name.
pub(crate) const OP_GROUP_ORDINAL: &str = "group-ordinal";
/// `intersection` operator name.
pub(crate) const OP_INTERSECTION: &str = "intersection";
/// `join` sugar call name lowered to a two-source `select`.
pub(crate) const OP_JOIN: &str = "join";
/// `order` operator name.
pub(crate) const OP_ORDER: &str = "order";
/// `ordered-dfs` operator name.
pub(crate) const OP_ORDERED_DFS: &str = "ordered-dfs";
/// `ordered-match` operator name.
pub(crate) const OP_ORDERED_MATCH: &str = "ordered-match";
/// `prefixes` operator name.
pub(crate) const OP_PREFIXES: &str = "prefixes";
/// `project` operator name.
pub(crate) const OP_PROJECT: &str = "project";
/// `rank` operator name.
pub(crate) const OP_RANK: &str = "rank";
/// `render-syntax` operator name.
pub(crate) const OP_RENDER_SYNTAX: &str = "render-syntax";
/// `replace` operator name.
pub(crate) const OP_REPLACE: &str = "replace";
/// `rows` operator name.
pub(crate) const OP_ROWS: &str = "rows";
/// `source-matches` operator name.
pub(crate) const OP_SOURCE_MATCHES: &str = "source-matches";
/// `span-between` operator name.
pub(crate) const OP_SPAN_BETWEEN: &str = "span-between";
/// `span-bounds` operator name.
pub(crate) const OP_SPAN_BOUNDS: &str = "span-bounds";
/// `subtree-class` operator name.
pub(crate) const OP_SUBTREE_CLASS: &str = "subtree-class";
/// `union` operator name.
pub(crate) const OP_UNION: &str = "union";
/// `words` operator name.
pub(crate) const OP_WORDS: &str = "words";
/// `worklist` operator name.
pub(crate) const OP_WORKLIST: &str = "worklist";

/// Join alias assigned to the left source of a lowered `join(...)` call.
pub(crate) const JOIN_LEFT_ALIAS: &str = "l";
/// Join alias assigned to the right source of a lowered `join(...)` call.
pub(crate) const JOIN_RIGHT_ALIAS: &str = "r";

/// Bare words treated as literal text constants when written without a source alias in a filter.
pub(crate) const TRUTH_WORDS: &[&str] = &["true", "false"];

/// Argument names that carry a relation or step input (except `from` on `rows`).
pub(crate) const RELATION_ARGUMENTS: &[&str] = &[
    "from", "left", "right", "relation", "domain", "edges", "labels", "leaves", "lattice",
];

/// Argument spellings shared across operator constructors.
pub(crate) const ARG_AFTER: &str = "after";
/// `base-line` argument.
pub(crate) const ARG_BASE_LINE: &str = "base-line";
/// `before` argument.
pub(crate) const ARG_BEFORE: &str = "before";
/// `bound` argument.
pub(crate) const ARG_BOUND: &str = "bound";
/// `by` argument.
pub(crate) const ARG_BY: &str = "by";
/// `capture` argument.
pub(crate) const ARG_CAPTURE: &str = "capture";
/// `capture-line-output` argument.
pub(crate) const ARG_CAPTURE_LINE_OUTPUT: &str = "capture-line-output";
/// `capture-output` argument.
pub(crate) const ARG_CAPTURE_OUTPUT: &str = "capture-output";
/// `capture-text-output` argument.
pub(crate) const ARG_CAPTURE_TEXT_OUTPUT: &str = "capture-text-output";
/// `capture-texts` argument.
pub(crate) const ARG_CAPTURE_TEXTS: &str = "capture-texts";
/// `captures` argument.
pub(crate) const ARG_CAPTURES: &str = "captures";
/// `child` argument.
pub(crate) const ARG_CHILD: &str = "child";
/// `column` argument.
pub(crate) const ARG_COLUMN: &str = "column";
/// `columns` argument.
pub(crate) const ARG_COLUMNS: &str = "columns";
/// `context` argument.
pub(crate) const ARG_CONTEXT: &str = "context";
/// `count` argument.
pub(crate) const ARG_COUNT: &str = "count";
/// `destination` argument.
pub(crate) const ARG_DESTINATION: &str = "destination";
/// `digest` argument.
pub(crate) const ARG_DIGEST: &str = "digest";
/// `direction` argument.
pub(crate) const ARG_DIRECTION: &str = "direction";
/// `distinct` argument.
pub(crate) const ARG_DISTINCT: &str = "distinct";
/// `domain` argument.
pub(crate) const ARG_DOMAIN: &str = "domain";
/// `edge` argument.
pub(crate) const ARG_EDGE: &str = "edge";
/// `edges` argument.
pub(crate) const ARG_EDGES: &str = "edges";
/// `end` argument.
pub(crate) const ARG_END: &str = "end";
/// `end-output` argument.
pub(crate) const ARG_END_OUTPUT: &str = "end-output";
/// `from` argument.
pub(crate) const ARG_FROM: &str = "from";
/// `id` argument.
pub(crate) const ARG_ID: &str = "id";
/// `keys` argument.
pub(crate) const ARG_KEYS: &str = "keys";
/// `label` argument.
pub(crate) const ARG_LABEL: &str = "label";
/// `labels` argument.
pub(crate) const ARG_LABELS: &str = "labels";
/// `lattice` argument.
pub(crate) const ARG_LATTICE: &str = "lattice";
/// `leaf-label` argument.
pub(crate) const ARG_LEAF_LABEL: &str = "leaf-label";
/// `leaves` argument.
pub(crate) const ARG_LEAVES: &str = "leaves";
/// `left` argument.
pub(crate) const ARG_LEFT: &str = "left";
/// `left-on` argument.
pub(crate) const ARG_LEFT_ON: &str = "left-on";
/// `left-order` argument.
pub(crate) const ARG_LEFT_ORDER: &str = "left-order";
/// `line-output` argument.
pub(crate) const ARG_LINE_OUTPUT: &str = "line-output";
/// `literals` argument.
pub(crate) const ARG_LITERALS: &str = "literals";
/// `lower` argument.
pub(crate) const ARG_LOWER: &str = "lower";
/// `max-line` argument.
pub(crate) const ARG_MAX_LINE: &str = "max-line";
/// `node` argument.
pub(crate) const ARG_NODE: &str = "node";
/// `order` argument.
pub(crate) const ARG_ORDER: &str = "order";
/// `output` argument.
pub(crate) const ARG_OUTPUT: &str = "output";
/// `parent` argument.
pub(crate) const ARG_PARENT: &str = "parent";
/// `path` argument.
pub(crate) const ARG_PATH: &str = "path";
/// `pattern` argument.
pub(crate) const ARG_PATTERN: &str = "pattern";
/// `position` argument.
pub(crate) const ARG_POSITION: &str = "position";
/// `rank` argument.
pub(crate) const ARG_RANK: &str = "rank";
/// `relation` argument.
pub(crate) const ARG_RELATION: &str = "relation";
/// `replacement` argument.
pub(crate) const ARG_REPLACEMENT: &str = "replacement";
/// `right` argument.
pub(crate) const ARG_RIGHT: &str = "right";
/// `right-on` argument.
pub(crate) const ARG_RIGHT_ON: &str = "right-on";
/// `right-order` argument.
pub(crate) const ARG_RIGHT_ORDER: &str = "right-order";
/// `root` argument.
pub(crate) const ARG_ROOT: &str = "root";
/// `separator` argument.
pub(crate) const ARG_SEPARATOR: &str = "separator";
/// `sets` argument.
pub(crate) const ARG_SETS: &str = "sets";
/// `source` argument.
pub(crate) const ARG_SOURCE: &str = "source";
/// `span` argument.
pub(crate) const ARG_SPAN: &str = "span";
/// `start` argument.
pub(crate) const ARG_START: &str = "start";
/// `start-output` argument.
pub(crate) const ARG_START_OUTPUT: &str = "start-output";
/// `state` argument.
pub(crate) const ARG_STATE: &str = "state";
/// `step` argument.
pub(crate) const ARG_STEP: &str = "step";
/// `tab-width` argument.
pub(crate) const ARG_TAB_WIDTH: &str = "tab-width";
/// `text` argument.
pub(crate) const ARG_TEXT: &str = "text";
/// `texts` argument.
pub(crate) const ARG_TEXTS: &str = "texts";
/// `upper` argument.
pub(crate) const ARG_UPPER: &str = "upper";
/// `values` argument.
pub(crate) const ARG_VALUES: &str = "values";
/// `word` argument.
pub(crate) const ARG_WORD: &str = "word";

/// Direction keyword spellings.
pub(crate) const DIR_ANCESTOR: &str = "ancestor";
/// `child` direction.
pub(crate) const DIR_CHILD: &str = "child";
/// `deep` direction.
pub(crate) const DIR_DEEP: &str = "deep";
/// `descendant` direction.
pub(crate) const DIR_DESCENDANT: &str = "descendant";
/// `nearest-ancestor` direction.
pub(crate) const DIR_NEAREST_ANCESTOR: &str = "nearest-ancestor";
/// `next-sibling` direction.
pub(crate) const DIR_NEXT_SIBLING: &str = "next-sibling";
/// `parent` direction.
pub(crate) const DIR_PARENT: &str = "parent";
/// `previous-sibling` direction.
pub(crate) const DIR_PREVIOUS_SIBLING: &str = "previous-sibling";

/// `as-of` bound keyword spellings.
pub(crate) const BOUND_AFTER: &str = "after";
/// `at-or-after` bound.
pub(crate) const BOUND_AT_OR_AFTER: &str = "at-or-after";
/// `at-or-before` bound.
pub(crate) const BOUND_AT_OR_BEFORE: &str = "at-or-before";
/// `before` bound.
pub(crate) const BOUND_BEFORE: &str = "before";

/// Ordering comparison spellings.
pub(crate) const ORDER_NUMBER: &str = "number";
/// `text` ordering.
pub(crate) const ORDER_TEXT: &str = "text";
/// `natural` ordering.
pub(crate) const ORDER_NATURAL: &str = "natural";
/// `natural-folded` ordering.
pub(crate) const ORDER_NATURAL_FOLDED: &str = "natural-folded";
/// `asc` sort direction.
pub(crate) const SORT_ASC: &str = "asc";
/// `desc` sort direction.
pub(crate) const SORT_DESC: &str = "desc";

/// Stable point for the recorded `deduplicate_args` workload.
pub(crate) const POINT_DEDUPLICATE_ARGS: &str =
    "ryo_plan::expansion::concepts::arguments::service::deduplicate_args";

/// Stable point for the recorded `take_constant_rows` workload.
pub(crate) const POINT_TAKE_CONSTANT_ROWS: &str =
    "ryo_plan::expansion::concepts::parsers::service::take_constant_rows";

/// Stable point for the recorded `build_operator_call` workload.
pub(crate) const POINT_BUILD_OPERATOR_CALL: &str =
    "ryo_plan::expansion::concepts::operators::service::build_operator_call";

/// Stable point for the recorded `build_text_and_tree_call` workload.
pub(crate) const POINT_BUILD_TEXT_AND_TREE_CALL: &str =
    "ryo_plan::expansion::concepts::text_ops::service::build_text_and_tree_call";

/// Stable point for the recorded `lower_select_condition` workload.
pub(crate) const POINT_LOWER_SELECT_CONDITION: &str =
    "ryo_plan::expansion::concepts::filters::service::lower_select_condition";

/// Keep the recorded fragment binding point stable across the concept rename.
pub(crate) const POINT_BUILD_FRAGMENT_SCOPE: &str =
    "ryo_plan::expansion::concepts::statements::service::build_fragment_scope";
