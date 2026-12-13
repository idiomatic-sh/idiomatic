//! Interface for marking expanded steps in place.

use crate::expansion::types::Steps;

/// Runs the marking passes over one pack's expanded steps.
pub trait PassesServicePort: Send + Sync {
    /// Marks one pack's expanded steps in place.
    fn mark(&self, steps: &mut Steps);
}
