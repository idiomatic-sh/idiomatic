//! Reachability and sharing of scheduled screen instructions.

use crate::screen::concepts::compile::types::WitnessProgram;
use ryo_table::table::types::Count;

/// Remove unreachable work and remap all surviving witness references.
pub trait CompactServicePort: Send + Sync {
    /// Rebuild the reachable program using the cost of each original need.
    fn compact(&self, program: &mut WitnessProgram, costs: &[Count]);
}
