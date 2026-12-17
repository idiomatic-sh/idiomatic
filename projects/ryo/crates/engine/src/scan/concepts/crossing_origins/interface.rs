//! Port for registering shared crossing outputs of split bindings.

use super::types::CrossingRegistry;
use ryo_plan::lower::types::BindingNumber;
use ryo_programs::bind::types::BoundPrograms;

/// Registers shared crossing outputs of split bindings.
pub trait CrossingOriginsServicePort: Send + Sync {
    /// Register the shared crossing outputs of a split binding.
    fn register(
        &self,
        registry: &mut CrossingRegistry,
        bound: &BoundPrograms,
        binding: BindingNumber,
    );
}
