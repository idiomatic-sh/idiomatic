pub(crate) mod antijoin_kernel;
pub(crate) mod as_of_kernel;
pub mod axis;
pub mod axis_binding;
pub(crate) mod axis_kernel;
pub mod axis_plan;
/// Two-source scan dispatch.
pub mod band;
/// Bind the selected two-source scan.
pub mod band_binding;
/// Choose pair algorithms separately from their dispatcher.
pub mod band_path_binding;
/// Available algorithms over one pair of readers.
pub mod band_paths;
pub mod base_kernel;
pub(crate) mod capture_kernel;
pub(crate) mod closure_kernel;
pub mod columns;
pub mod composite_probe;
pub mod composite_probe_binding;
pub(crate) mod cycles_kernel;
pub(crate) mod difference_kernel;
pub mod execute;
pub mod execution_binding;
pub mod execution_policies;
pub(crate) mod extend_kernel;
pub(crate) mod fits_rendered_kernel;
pub mod flat_eval;
pub mod flat_rows;
pub(crate) mod follow_kernel;
pub mod graph_index_binding;
pub(crate) mod graph_output;
pub mod graph_read_binding;
pub mod graph_traversal;
pub(crate) mod group_count_kernel;
pub(crate) mod group_digest_kernel;
pub(crate) mod group_max_kernel;
pub(crate) mod group_min_kernel;
pub(crate) mod group_ordinal_kernel;
pub mod group_worker;
pub(crate) mod intersection_kernel;
pub(in crate::kernels) mod kernel_dispatch;
pub mod kernel_execution;
pub(in crate::kernels) mod kernel_inputs;
pub(crate) mod kernel_projection;
pub mod keyed;
pub(crate) mod order_kernel;
pub(crate) mod ordered_match_kernel;
pub mod ordered_sets;
pub mod ordered_sets_binding;
pub mod paired_binding;
pub mod partition_binding;
pub mod partition_filter;
pub mod partition_probe;
pub mod partitions;
pub(in crate::kernels) mod partner_descent;
pub(in crate::kernels) mod partner_probe;
pub mod physical_bindings;
pub(crate) mod prefixes_kernel;
/// Project distinct fields into a chosen destination.
pub mod project_kernel;
/// Built-in worker projection writer selection.
pub mod project_output;
pub mod projection_writer;
pub(crate) mod rank_kernel;
pub(crate) mod recipe;
pub mod recipe_binding;
pub(crate) mod render_syntax_kernel;
pub(crate) mod replace_kernel;
pub mod restricted;
pub mod restricted_binding;
pub mod restricted_worker;
pub mod rows_kernel;
/// Caller-selected physical scan services.
pub mod scan_bindings;
pub mod seeded_projection;
pub mod seeded_projection_binding;
pub(crate) mod select_kernel;
pub mod select_order;
/// Select the select uniqueness policy.
pub mod select_uniqueness;
/// Choose a candidate access path for a compiled selection.
pub mod selection_access;
/// Bind a selection to its available execution paths.
pub mod selection_binding;
pub(crate) mod selection_compiler;
/// Candidate operations available to a selection.
pub mod selection_paths;
pub mod selection_paths_binding;
/// Project rows from the selected candidate path.
pub mod selection_scan;
pub mod selection_worker;
pub(crate) mod source_matches_kernel;
pub(crate) mod span_between_kernel;
pub(crate) mod span_bounds_kernel;
pub mod step_policies;
pub mod storage;
pub(crate) mod subtree_class_kernel;
pub(crate) mod subtree_signatures;
pub mod traversal;
pub mod traversal_binding;
pub mod unary;
/// Configure the implementation of single-source operations.
pub mod unary_binding;
/// Operations on a constructed single-source scan.
pub mod unary_dispatch;
pub(crate) mod unary_loan;
pub mod union_kernel;
pub(crate) mod words_kernel;
pub mod worklist_kernel;

/// Retained worker policies.
pub mod worker_policies;
