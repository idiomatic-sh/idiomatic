//! Read requested Cargo platform conditions.
use super::types::PlatformCondition;
use crate::domain::paths::types::Asked;
use crate::domain::rust_targets::types::Platform;
use std::collections::BTreeSet;

/// Platform condition policy for project discovery.
pub(crate) trait ConditionsServicePort {
    /// An omitted platform includes every target.
    fn unconditional(&self) -> PlatformCondition;
    /// Take outstanding platforms in stable order, preserving settled answers.
    fn pending(&self, asked: &mut Asked<Platform, PlatformCondition>) -> BTreeSet<Platform>;
}
