pub mod candidate_cursor;
pub(crate) mod capture_dictionary;
pub(crate) mod capture_walk;
pub(crate) mod column_access;
pub(crate) mod line_fit;
/// Recorder ownership for measured operations.
pub mod observation;
pub(crate) mod occurrence_sink;
/// Built-in operator behavior and the contract for replacement collections.
pub mod operator_bindings;
/// Share a selected collection across catalog and worker calls.
pub mod operator_selection;
pub(crate) mod ordered_dfs_execution;
pub(crate) mod ordered_dfs_kernel;
pub mod ordered_match_groups;
/// Merge ordered key streams on the worker.
pub mod ordered_match_keys;
pub mod ordered_pair;
pub mod output_binding;
pub mod paired_columns;
/// Choose how an ordered set of fields is projected into a destination.
pub mod projection_binding;
/// Row and column streams supplied to the selected output.
pub mod row_write;
/// Compile the candidate source for each predicate.
pub mod select_execution;
pub(crate) mod span_endpoints;
pub(crate) mod span_interval;
pub mod worklist_columns;
pub(crate) mod worklist_execution;
pub mod worklist_lattice;
pub mod worklist_traversal;
