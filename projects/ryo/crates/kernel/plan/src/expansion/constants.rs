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

/// Stable point for the recorded `lower_select_condition` workload.
pub(crate) const POINT_LOWER_SELECT_CONDITION: &str =
    "ryo_plan::expansion::concepts::filters::service::lower_select_condition";

/// Keep the recorded fragment binding point stable across the concept rename.
pub(crate) const POINT_BUILD_FRAGMENT_SCOPE: &str =
    "ryo_plan::expansion::concepts::statements::service::build_fragment_scope";
