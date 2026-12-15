//! Admitted-binding descriptors, crossing domain-step extraction, word-intern analysis, and exact-certificate finalization.

use super::interface::RootsServicePort;
use crate::screen::concepts::compile::types::{
    DomainId, NeedId, RootCertificate, ScreenDomain, ScreenNeed, WitnessProgram,
};
use crate::screen::types::{ScreenCount, ScreenPoint};
use instrumentation::{CountAmount, Instruments, MeasurementCount};
use rustc_hash::FxHashSet;
use ryo_operators::{RuleOrdinal, StepNumber};
use ryo_plan::{
    lower::types::BindingNumber,
    partition::types::{CrossingBound, NodeDemand},
};

/// Memoized traversal state for pattern-word interning analysis across domains and needs.
#[derive(Clone, Copy, PartialEq, Eq)]
enum InternNeedState {
    /// Not yet visited.
    Unvisited,
    /// Currently on recursion stack (cycle guard).
    Visiting,
    /// Does not require interning unseen file tokens.
    FindOnly,
    /// Requires interning unseen file tokens (`TextMatching` / `SyntaxMatches`).
    NeedsIntern,
}

/// Reports whether `domain_id` transitively evaluates `ScreenDomain::TextMatching`.
fn domain_needs_word_intern(
    program: &WitnessProgram,
    domain_id: DomainId,
    memo: &mut [InternNeedState],
) -> InternNeedState {
    if let Some(&state) = memo.get(domain_id.0)
        && state != InternNeedState::Unvisited
    {
        return state;
    }
    if let Some(slot) = memo.get_mut(domain_id.0) {
        *slot = InternNeedState::Visiting;
    }
    let result = if let Some(Some(edge)) = program.edges.get(domain_id.0).copied() {
        let lhs = domain_needs_word_intern(program, edge.candidates, memo);
        let rhs = domain_needs_word_intern(program, edge.targets, memo);
        if lhs == InternNeedState::NeedsIntern || rhs == InternNeedState::NeedsIntern {
            InternNeedState::NeedsIntern
        } else {
            InternNeedState::FindOnly
        }
    } else {
        match program.domains.get(domain_id.0) {
            Some(ScreenDomain::TextMatching { .. }) => InternNeedState::NeedsIntern,
            Some(ScreenDomain::Text(spelling)) if spelling.0.is_empty() => {
                InternNeedState::NeedsIntern
            }
            Some(ScreenDomain::Both { left, right } | ScreenDomain::Either { left, right }) => {
                let lhs = domain_needs_word_intern(program, *left, memo);
                let rhs = domain_needs_word_intern(program, *right, memo);
                if lhs == InternNeedState::NeedsIntern || rhs == InternNeedState::NeedsIntern {
                    InternNeedState::NeedsIntern
                } else {
                    InternNeedState::FindOnly
                }
            }
            Some(ScreenDomain::Parents(inner) | ScreenDomain::Children(inner)) => {
                domain_needs_word_intern(program, *inner, memo)
            }
            Some(
                ScreenDomain::Any
                | ScreenDomain::Empty
                | ScreenDomain::HasParent
                | ScreenDomain::Kind(_)
                | ScreenDomain::Field(_)
                | ScreenDomain::Text(_)
                | ScreenDomain::Fact { .. }
                | ScreenDomain::FactMatching { .. }
                | ScreenDomain::FactScalar { .. },
            )
            | None => InternNeedState::FindOnly,
        }
    };
    if let Some(slot) = memo.get_mut(domain_id.0) {
        *slot = result;
    }
    result
}

/// Reports whether `need_id` transitively evaluates `ScreenNeed::SyntaxMatches` or `ScreenDomain::TextMatching`.
fn need_needs_word_intern(
    program: &WitnessProgram,
    need_id: NeedId,
    domain_memo: &mut [InternNeedState],
    need_memo: &mut [InternNeedState],
) -> InternNeedState {
    if let Some(&state) = need_memo.get(need_id.0)
        && state != InternNeedState::Unvisited
    {
        return state;
    }
    if let Some(slot) = need_memo.get_mut(need_id.0) {
        *slot = InternNeedState::Visiting;
    }
    let result = match program.needs.get(need_id.0) {
        Some(ScreenNeed::SyntaxMatches { .. }) => InternNeedState::NeedsIntern,
        Some(ScreenNeed::Some(domain)) => domain_needs_word_intern(program, *domain, domain_memo),
        Some(ScreenNeed::Both { left, right } | ScreenNeed::Either { left, right }) => {
            let lhs = need_needs_word_intern(program, *left, domain_memo, need_memo);
            let rhs = need_needs_word_intern(program, *right, domain_memo, need_memo);
            if lhs == InternNeedState::NeedsIntern || rhs == InternNeedState::NeedsIntern {
                InternNeedState::NeedsIntern
            } else {
                InternNeedState::FindOnly
            }
        }
        Some(ScreenNeed::Terms { terms, .. }) => {
            if terms.iter().any(|&term| {
                need_needs_word_intern(program, term, domain_memo, need_memo)
                    == InternNeedState::NeedsIntern
            }) {
                InternNeedState::NeedsIntern
            } else {
                InternNeedState::FindOnly
            }
        }
        Some(
            ScreenNeed::Any
            | ScreenNeed::Empty
            | ScreenNeed::PathMatches { .. }
            | ScreenNeed::RowExists(_)
            | ScreenNeed::FactColumnMatches { .. }
            | ScreenNeed::FactColumnScalar { .. }
            | ScreenNeed::InvalidPattern(_),
        )
        | None => InternNeedState::FindOnly,
    };
    if let Some(slot) = need_memo.get_mut(need_id.0) {
        *slot = result;
    }
    result
}

/// Collects bindings whose compiled witness roots, domain roots, or exact certificates evaluate
/// pattern predicates (`TextMatching`/`SyntaxMatches`) requiring interned file position words.
#[must_use = "Store collected word_intern_bindings on Screens to choose FindOnly vs Intern projection."]
pub(crate) fn collect_word_intern_bindings(
    program: &WitnessProgram,
    bindings: &[AdmittedBinding],
) -> FxHashSet<BindingNumber> {
    let has_pattern_need = program.domains.iter().any(|domain| {
        matches!(domain, ScreenDomain::TextMatching { .. })
            || matches!(domain, ScreenDomain::Text(spelling) if spelling.0.is_empty())
    }) || program
        .needs
        .iter()
        .any(|need| matches!(need, ScreenNeed::SyntaxMatches { .. }));
    if !has_pattern_need {
        return FxHashSet::default();
    }
    let mut domain_memo = vec![InternNeedState::Unvisited; program.domains.len()];
    let mut need_memo = vec![InternNeedState::Unvisited; program.needs.len()];
    let mut out = FxHashSet::default();
    for admitted in bindings {
        let binding = admitted.binding;
        let Some(plan) = program.by_binding.get(&binding) else {
            continue;
        };
        let roots_need = plan.roots.iter().any(|root_idx| {
            program.roots.get(root_idx.0).is_some_and(|&need_id| {
                need_needs_word_intern(program, need_id, &mut domain_memo, &mut need_memo)
                    == InternNeedState::NeedsIntern
            })
        });
        let domain_roots_need = !roots_need
            && plan.domain_roots.iter().any(|dr| {
                program.roots.get(dr.root.0).is_some_and(|&need_id| {
                    need_needs_word_intern(program, need_id, &mut domain_memo, &mut need_memo)
                        == InternNeedState::NeedsIntern
                })
            });
        let exact_need = !roots_need
            && !domain_roots_need
            && plan.roots.iter().any(|root_idx| {
                match program
                    .exact
                    .binary_search_by_key(root_idx, |cert| cert.root)
                {
                    Ok(pos) => program.exact.get(pos).is_some_and(|cert| {
                        need_needs_word_intern(
                            program,
                            cert.guard,
                            &mut domain_memo,
                            &mut need_memo,
                        ) == InternNeedState::NeedsIntern
                            || domain_needs_word_intern(program, cert.nodes, &mut domain_memo)
                                == InternNeedState::NeedsIntern
                    }),
                    Err(_) => false,
                }
            });
        if roots_need || domain_roots_need || exact_need {
            let _inserted = out.insert(binding);
        }
    }
    out
}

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

/// Finalizes the exact certificates attached to the compiled roots.
#[derive(Debug)]
pub(super) struct RootsService<I> {
    /// Measures certificate finalization with the screen service's instrument kit.
    instruments: I,
}

impl<I: Instruments> RootsService<I> {
    /// Bind the screen service's instruments once at construction.
    #[must_use = "Store the certificate finalizer in the screen service."]
    pub(super) fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> RootsServicePort for RootsService<I> {
    fn finalize(&self, certificates: &mut Vec<RootCertificate>) {
        let start = self.instruments.enter(ScreenPoint::PrepareProof.into());
        certificates.sort_unstable_by_key(|cert| cert.root);
        certificates.dedup_by_key(|cert| cert.root);
        self.instruments.leave(
            start,
            &[MeasurementCount {
                name: ScreenCount::RowsOut.into(),
                value: CountAmount::from(u64::try_from(certificates.len()).unwrap_or(u64::MAX)),
            }],
        );
    }
}
