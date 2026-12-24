//! Construct the per-file iterative DFS walker.

use super::interface::FileWalkerServicePort;
use super::service::FileWalkerService;
use crate::direct_walk::concepts::walk_visitor::interface::WalkVisitorServicePort;
use instrumentation::Instruments;

/// Bind one visitor and one recorder to the shared production-only walker.
pub fn new(
    visitor: impl WalkVisitorServicePort,
    instruments: impl Instruments,
) -> impl FileWalkerServicePort {
    FileWalkerService::new(visitor, instruments)
}
