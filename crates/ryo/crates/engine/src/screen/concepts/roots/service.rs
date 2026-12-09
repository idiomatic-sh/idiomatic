//! Admitted-binding descriptors, crossing domain-step extraction, and exact-certificate finalization.

use crate::screen::concepts::compile::types::WitnessProgram;
use ryo_operators::{RuleOrdinal, StepNumber};
use ryo_plan::{BindingNumber, CrossingBound, NodeDemand};
use ryo_table::Count;

/// One admitted binding prepared for witness compilation.
#[derive(Clone, Copy, Debug)]
pub(crate) struct AdmittedBinding {
    /// Owning rule ordinal.
    pub rule: RuleOrdinal,
    /// Actual binding number.
    pub binding: BindingNumber,
}

/// Collects every `StepNumber` referenced by a [`NodeDemand`] tree.
fn collect_demand_steps(demand: &NodeDemand, out: &mut Vec<StepNumber>) {
    match demand {
        NodeDemand::Column { step, .. } => out.push(*step),
        NodeDemand::Children(inner, _)
        | NodeDemand::Below(inner, _)
        | NodeDemand::Above(inner, _) => collect_demand_steps(inner, out),
        NodeDemand::Union(items) => {
            for item in items {
                collect_demand_steps(item, out);
            }
        }
    }
}

/// Resolves the single file-local origin step of a crossing bound, ignoring `BelowAncestorDomain`.
#[must_use = "Use the resolved StepNumber to build a crossing's dead-origin witness root."]
pub(crate) fn single_domain_step(bound: &CrossingBound) -> Option<StepNumber> {
    let nodes = match bound {
        CrossingBound::KeyedBy { nodes, .. } | CrossingBound::Reachable(nodes) => nodes,
        CrossingBound::All | CrossingBound::BelowAncestorDomain(_) => return None,
    };
    let mut steps = Vec::new();
    collect_demand_steps(nodes, &mut steps);
    steps.sort_unstable();
    steps.dedup();
    if steps.len() == 1_usize {
        steps.first().copied()
    } else {
        None
    }
}

/// Sorts and deduplicates exact root certificates inside `program`, returning the count kept.
#[must_use = "Use the returned certificate count for prepare.proof instrumentation."]
pub(crate) fn finalize_exact_certificates(program: &mut WitnessProgram) -> Count {
    let state = program.as_mut();
    state.exact.sort_unstable_by_key(|cert| cert.root);
    state.exact.dedup_by_key(|cert| cert.root);
    Count::from(state.exact.len())
}
