//! Engine construction inputs.

/// Preparation inputs supplied at the engine boundary.
#[derive(Debug)]
pub struct CostInputs<C, P, I> {
    /// Compaction policy applied to the ordered instructions.
    pub compactor: C,
    /// Price assigned to each witness family.
    pub price: P,
    /// Recorder for this preparation pass.
    pub instruments: I,
}
