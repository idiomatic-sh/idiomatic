//! Classify candidates and derive coverage from planned rules.

use super::types::ClassifiedCandidates;
use crate::load::concepts::catalog_parse::types::RuleOrderEntry;
use crate::load::errors::RuleRefusal;
use crate::load::types::Admission;
use crate::load::types::CompactCatalog;
use crate::load::types::CompactPlannedRule;
use crate::load::types::RuleCoverage;
use ryo_operators::prepare::types::HostedNumber;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::prepare::types::StepScope;
use ryo_plan::expansion::types::PlanEmit;
use ryo_plan::lower::types::Plan;
use ryo_relations::description::types::HostedRelation;
use std::collections::HashMap;

/// Classify candidates and derive coverage from planned rules.
pub trait AdmissionServicePort: Send + Sync {
    /// Keep pre-refusals in order and create a dense batch for shared preparation.
    fn classify_load_candidates(
        &self,
        plan: &Plan,
        order: &[RuleOrderEntry],
        pre_refused: &HashMap<RuleOrdinal, RuleRefusal>,
    ) -> ClassifiedCandidates;
    /// Decide which execution layouts are safe for a particular rule.
    fn compute_admission(
        &self,
        catalog: &CompactCatalog,
        planned: &CompactPlannedRule,
        referenced_hosts: &[HostedNumber],
        hosted: &[HostedRelation],
    ) -> Admission;
    /// Compute reachability and negative dependencies for the selected step scopes.
    fn compute_coverage(
        &self,
        catalog: &CompactCatalog,
        planned: &CompactPlannedRule,
        emit_info: &PlanEmit,
        scopes: &[StepScope],
    ) -> RuleCoverage;
}
