//! Implementation of `Conditions`.

use super::interface::Conditions;
use super::types::PlatformCondition;

/// Stateless service implementing `Conditions`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ConditionsService;

impl Conditions for ConditionsService {
    fn unconditional(&self) -> PlatformCondition {
        PlatformCondition::default()
    }
}
