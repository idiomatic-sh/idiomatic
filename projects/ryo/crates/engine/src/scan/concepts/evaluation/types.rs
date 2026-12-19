//! Per-file evaluation view types.

use crate::file_visit::types::FileDemand;
use crate::scan::concepts::rule_dispatch::types::RuleLoopContext;
use crate::scan::types::{FileBytes, ScanFile};
use crate::screen::types::Verdict;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Whether the current open file activates more than one prepared group for the language.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum LoadSharing {
    /// Only zero or one prepared group is active for this language.
    Single,
    /// Two or more prepared groups share this language and require cross-group fact cache sync.
    Multiple,
}

/// Whether enabled rules visit each prepared group's bindings in strictly ascending order.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum BindingOrder {
    /// Every group's bindings appear in strictly ascending dense order.
    Canonical,
    /// At least one group's bindings repeat or appear out of dense order.
    NonCanonical,
}

/// Immutable per-file inputs bundled for `EvalSessionWriter::evaluate_file_body`.
pub(super) struct EvalFileView<'a> {
    /// File request being evaluated.
    pub(super) file: &'a ScanFile<'a>,
    /// Pre-resolved file demand.
    pub(super) demand: &'a FileDemand,
    /// Raw source bytes (or empty when unreadable/missing).
    pub(super) source_bytes: FileBytes<'a>,
    /// Screening verdicts in enabled-rule order.
    pub(super) verdicts: &'a [Verdict],
}

/// Crate-internal wrapper for assembling [`RuleLoopContext`] from private evaluation views.
pub(super) struct EvalLoopContext<'v, S: Tables>(pub(super) RuleLoopContext<'v, S>);
