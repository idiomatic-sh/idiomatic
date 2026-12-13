//! Control the lifetime of file slots and request-wide memoized values.

use crate::prepare::types::PlanNodeId;
use crate::run::types::{FileBuffers, FrameColoring};
use ryo_table::Tables;

/// Control the lifetime of file slots and request-wide memoized values.
pub trait WorkerFrame<S: Tables> {
    /// Seed the request's memo before any kernel reads this node.
    fn seed(&mut self, node: PlanNodeId, value: S::Table);
    /// Install or switch the active [`FrameColoring`] for file-local frame slots.
    /// When an equivalent coloring is already installed, this is a no-op.
    fn set_coloring(&mut self, coloring: FrameColoring);
    /// Release only file-local rows. Worker allocations below soft caps and request-wide constants survive.
    fn ended(&mut self);
    /// Release file-local frame memo, filled relation set, and stop cache without resetting run counters.
    fn clear_file_memo(&mut self);
    /// Release request-wide seeded and constant results, plus per-program node bindings.
    /// Deduplicated `prepared_shapes` and `shape_index` stay cached across requests.
    fn request_ended(&mut self);
    /// Protect carried nodes before deciding any keyed shortcuts.
    fn protect(&mut self, nodes: &[PlanNodeId]);
    /// Release file-local node slots whose static final consumer turn has finished.
    /// Protected nodes and request-wide constants are preserved.
    fn release_frame_nodes(&mut self, nodes: &[PlanNodeId]);
    /// Temporarily isolate restricted results; release temporary tables before restoring the normal frame.
    fn with_restricted_frame<R>(&mut self, visit: impl FnOnce(&mut FileBuffers<S>) -> R) -> R;
}
