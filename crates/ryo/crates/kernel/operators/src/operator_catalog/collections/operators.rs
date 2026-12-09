//! Every executable operator and its typed dispatch.
/// Shared typed contract and local implementation macro for each executable item.
#[macro_use]
pub(crate) mod interface;
/// `antijoin`: the rows of the left input whose key no row of the right input has.
pub(crate) mod antijoin;
/// Find the nearest right-hand row meeting each left time bound.
pub(crate) mod as_of;
/// Follow the directed tree relation and keep relatives in the requested domain.
pub(crate) mod axis;
/// Read the base relation supplied by the plan.
pub(crate) mod base;
/// `capture`: every input row whose text column a pattern matches, with its named captures as columns.
pub(crate) mod capture;
/// The input step and endpoint names written in the query.
pub(crate) mod closure;
/// The input step and endpoint names written in the query.
pub(crate) mod cycles;
/// Inputs and operand ordering for set difference or intersection.
pub(crate) mod difference;
/// `extend`: every input row with constant columns added.
pub(crate) mod extend;
/// `fits-rendered`: the rows whose texts, rendered with literals between them, fit on one line.
pub(crate) mod fits_rendered;
/// The input steps read by this call, in written order.
pub(crate) mod follow;
/// `group-count`: one row per key, with how many rows (or distinct values of a column) it has.
pub(crate) mod group_count;
/// Partition keys and result names for distinct-value digests.
pub(crate) mod group_digest;
/// The input steps read by this call, in written order.
pub(crate) mod group_max;
/// `group-min` and `group-max`: one row per key, the one with the least (or the greatest) order.
pub(crate) mod group_min;
/// `group-ordinal`: every row with its place among the rows of its key, in the order column's order.
pub(crate) mod group_ordinal;
/// The input steps read by this call, in written order.
pub(crate) mod intersection;
/// Partitioning, comparison order and the output ordinal columns.
pub(crate) mod order;
/// `ordered-dfs`: a depth-first walk of an edge relation from each root, in the order column's order.
pub(crate) mod ordered_dfs;
/// `ordered-match`: left and right rows of one key paired in the order of their order columns.
pub(crate) mod ordered_match;
/// Emit the full dotted text and each of its prefixes.
pub(crate) mod prefixes;
/// `project`: the distinct rows of some columns of the input.
pub(crate) mod project;
/// Input ranking sets and the output rank column.
pub(crate) mod rank;
/// `render-syntax`: every input row with the source text of a node rendered for a context.
pub(crate) mod render_syntax;
/// `replace`: every input row with a text column's matches of a pattern replaced.
pub(crate) mod replace;
/// `rows`: a constant table.
pub(crate) mod rows;
/// Sources, projection and filters of one select.
pub(crate) mod select;
/// Find pattern matches inside the source bytes of each row’s span.
pub(crate) mod source_matches;
/// `span-between`: every input row with the span from the start of one span to the end of another.
pub(crate) mod span_between;
/// `span-bounds`: every input row with the start and the end of one of its spans.
pub(crate) mod span_bounds;
/// Classify roots by their subtree structure.
pub(crate) mod subtree_class;
/// `union`: the rows of both inputs, each once.
pub(crate) mod union;
/// Input text and the output column for each word.
pub(crate) mod words;
/// Roots, edges and lattice bounds of a worklist traversal.
pub(crate) mod worklist;
