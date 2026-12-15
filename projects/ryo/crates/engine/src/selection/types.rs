//! Engine construction inputs.

/// Policies for evaluating witness programs after filling the required facts.
#[derive(Debug)]
pub struct WitnessRunInputs<G, I> {
    /// Pre-witness guards decide which bindings still require evaluation.
    pub guards: G,
    /// Recorder for evaluating facts and witnesses.
    pub instruments: I,
}
