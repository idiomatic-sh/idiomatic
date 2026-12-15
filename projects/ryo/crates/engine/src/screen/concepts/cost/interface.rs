//! Swappable witness test-ordering contract.

use crate::screen::concepts::compile::types::WitnessProgram;

/// Orders the tests of a compiled witness program so the cheapest tests run first.
pub trait CostServicePort: Send + Sync {
    /// Orders the tests of one compiled witness program, preserving every test.
    fn arrange(&self, program: &mut WitnessProgram);
}
