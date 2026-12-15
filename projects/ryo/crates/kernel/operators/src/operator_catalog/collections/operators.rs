//! Every executable operator and its typed dispatch.
/// Shared typed contract and local implementation macro for each executable item.
#[macro_use]
pub mod interface;
/// `antijoin`: the rows of the left input whose key no row of the right input has.
pub mod antijoin;
/// Find the nearest right-hand row meeting each left time bound.
pub mod as_of;
/// Follow the directed tree relation and keep relatives in the requested domain.
pub mod axis;
/// Read the base relation supplied by the plan.
pub mod base;
/// `capture`: every input row whose text column a pattern matches, with its named captures as columns.
pub mod capture;
/// The input step and endpoint names written in the query.
pub mod closure;
/// The input step and endpoint names written in the query.
pub mod cycles;
/// Inputs and operand ordering for set difference or intersection.
pub mod difference;
/// `extend`: every input row with constant columns added.
pub mod extend;
/// `fits-rendered`: the rows whose texts, rendered with literals between them, fit on one line.
pub mod fits_rendered;
/// The input steps read by this call, in written order.
pub mod follow;
/// `group-count`: one row per key, with how many rows (or distinct values of a column) it has.
pub mod group_count;
/// Partition keys and result names for distinct-value digests.
pub mod group_digest;
/// The input steps read by this call, in written order.
pub mod group_max;
/// `group-min` and `group-max`: one row per key, the one with the least (or the greatest) order.
pub mod group_min;
/// `group-ordinal`: every row with its place among the rows of its key, in the order column's order.
pub mod group_ordinal;
/// The input steps read by this call, in written order.
pub mod intersection;
/// Partitioning, comparison order and the output ordinal columns.
pub mod order;
/// `ordered-dfs`: a depth-first walk of an edge relation from each root, in the order column's order.
pub mod ordered_dfs;
/// `ordered-match`: left and right rows of one key paired in the order of their order columns.
pub mod ordered_match;
/// Emit the full dotted text and each of its prefixes.
pub mod prefixes;
/// `project`: the distinct rows of some columns of the input.
pub mod project;
/// Input ranking sets and the output rank column.
pub mod rank;
/// `render-syntax`: every input row with the source text of a node rendered for a context.
pub mod render_syntax;
/// `replace`: every input row with a text column's matches of a pattern replaced.
pub mod replace;
/// `rows`: a constant table.
pub mod rows;
/// Sources, projection and filters of one select.
pub mod select;
/// Find pattern matches inside the source bytes of each row’s span.
pub mod source_matches;
/// `span-between`: every input row with the span from the start of one span to the end of another.
pub mod span_between;
/// `span-bounds`: every input row with the start and the end of one of its spans.
pub mod span_bounds;
/// Classify roots by their subtree structure.
pub mod subtree_class;
/// `union`: the rows of both inputs, each once.
pub mod union;
/// Input text and the output column for each word.
pub mod words;
/// Roots, edges and lattice bounds of a worklist traversal.
pub mod worklist;
