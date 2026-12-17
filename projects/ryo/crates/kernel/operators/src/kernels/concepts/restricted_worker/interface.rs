//! The output writers available to a restricted probe.
use crate::run::concepts::writers::interface::WritersServicePort;

/// Borrow the worker's writers without requiring its execution graph.
pub trait RestrictedWorkerServicePort {
    /// Writer policy retained by this worker.
    type Writers: WritersServicePort;
    /// Borrow the same policy for all tables created during the probe.
    fn writers(&self) -> &Self::Writers;
}
