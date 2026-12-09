//! Lazy neighbor edge extraction and syntax-only domain classification.

use crate::screen::concepts::compile::types::{
    DomainId, ReachMode, ScreenDomain, StepDirection, SyntaxOnlyFlag, WitnessEdge,
};

/// Compiles lazy neighbor edge descriptors for `Both(candidates, Parents/Children)`.
#[must_use = "Store the compiled edge descriptors on WitnessProgramState."]
pub(crate) fn compile_lazy_edges(domains: &[ScreenDomain]) -> Vec<Option<WitnessEdge>> {
    let mut edges = vec![None; domains.len()];
    for (idx, domain) in domains.iter().enumerate() {
        let ScreenDomain::Both { left, right } = *domain else {
            continue;
        };
        let is_axis = |id: DomainId| {
            matches!(
                domains.get(id.0),
                Some(ScreenDomain::Parents(_) | ScreenDomain::Children(_))
            )
        };
        let (candidates, step_domain) = if is_axis(left) {
            (right, left)
        } else if is_axis(right) {
            (left, right)
        } else {
            continue;
        };
        let edge = match domains.get(step_domain.0) {
            Some(ScreenDomain::Parents(targets)) => Some(WitnessEdge {
                candidates,
                targets: *targets,
                direction: StepDirection::ToChild,
                reach: ReachMode::Direct,
            }),
            Some(ScreenDomain::Children(targets)) => Some(WitnessEdge {
                candidates,
                targets: *targets,
                direction: StepDirection::ToParent,
                reach: ReachMode::Direct,
            }),
            Some(
                ScreenDomain::Any
                | ScreenDomain::Empty
                | ScreenDomain::HasParent
                | ScreenDomain::Kind(_)
                | ScreenDomain::Text(_)
                | ScreenDomain::TextMatching { .. }
                | ScreenDomain::Fact { .. }
                | ScreenDomain::FactMatching { .. }
                | ScreenDomain::Both { .. }
                | ScreenDomain::Either { .. },
            )
            | None => None,
        };
        if let Some(slot) = edges.get_mut(idx) {
            *slot = edge;
        }
    }
    edges
}

/// Computes whether each domain depends solely on syntax or reads filled facts.
#[must_use = "Store syntax-only flags on WitnessProgramState for pre-fill scheduling."]
pub(crate) fn compute_syntax_only(domains: &[ScreenDomain]) -> Vec<SyntaxOnlyFlag> {
    let mut flags = vec![SyntaxOnlyFlag::SyntaxOnly; domains.len()];
    for (idx, domain) in domains.iter().enumerate() {
        let reads = |id: DomainId| flags.get(id.0).copied() == Some(SyntaxOnlyFlag::ReadsFacts);
        let reads_facts = match domain {
            ScreenDomain::Fact { .. } | ScreenDomain::FactMatching { .. } => true,
            ScreenDomain::Both { left, right } | ScreenDomain::Either { left, right } => {
                reads(*left) || reads(*right)
            }
            ScreenDomain::Parents(inner) | ScreenDomain::Children(inner) => reads(*inner),
            ScreenDomain::Any
            | ScreenDomain::Empty
            | ScreenDomain::HasParent
            | ScreenDomain::Kind(_)
            | ScreenDomain::Text(_)
            | ScreenDomain::TextMatching { .. } => false,
        };
        if reads_facts && let Some(slot) = flags.get_mut(idx) {
            *slot = SyntaxOnlyFlag::ReadsFacts;
        }
    }
    flags
}
