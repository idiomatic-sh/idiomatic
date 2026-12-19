//! Mark one expanded pack for execution.
use crate::expansion::types::Steps;
/// Mark one expanded pack for execution.
pub trait PassesServicePort: Send + Sync {
    /// Apply the ordered passes to one pack of expanded steps.
    fn mark(&self, steps: &mut Steps);
}
