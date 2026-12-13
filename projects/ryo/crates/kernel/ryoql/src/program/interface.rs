//! Bind references to local step identities.
use super::types::{LetStep, WrittenObservation};
use crate::query_tokens::types::StepName;

/// Bind references to local step identities.
pub(crate) trait StepIdentities: Send + Sync {
    /// Resolve the emit and every observation after assigning local step identities.
    fn assign_root(
        &self,
        steps: &mut [LetStep],
        emit: &mut StepName,
        observations: &mut [WrittenObservation],
    );
    /// Bind steps and the returned step in a module.
    fn assign_fragment(&self, steps: &mut [LetStep], result: &mut StepName);
}
