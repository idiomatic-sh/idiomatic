//! Recursive family-cost scheduling for a compiled witness program.

use super::types::{TestPrice, WitnessFamily};
use crate::screen::concepts::compile::types::{
    DomainId, NeedId, ScreenDomain, ScreenNeed, WitnessFact, WitnessProgramState,
};
use ryo_table::Count;

/// Scored term used when ordering `ScreenNeed::Terms` without bare tuples.
#[derive(Clone, Copy, Debug)]
struct ScoredNeed {
    /// Price assigned to `id`.
    cost: Count,
    /// Need identifier being ordered.
    id: NeedId,
}

/// Classifies the witness family of a single node domain instruction.
#[must_use = "Use the family classification to price a domain instruction."]
pub(crate) fn domain_family(domain: &ScreenDomain, facts: &[WitnessFact]) -> WitnessFamily {
    match *domain {
        ScreenDomain::Any
        | ScreenDomain::Empty
        | ScreenDomain::Both { .. }
        | ScreenDomain::Either { .. } => WitnessFamily::Logic,
        ScreenDomain::Kind(_) | ScreenDomain::HasParent => WitnessFamily::Shape,
        ScreenDomain::Text(_) | ScreenDomain::TextMatching { .. } => WitnessFamily::Text,
        ScreenDomain::Parents(_) => WitnessFamily::Parent,
        ScreenDomain::Children(_) => WitnessFamily::Child,
        ScreenDomain::Fact { slot, .. } | ScreenDomain::FactMatching { slot, .. } => facts
            .get(slot.0)
            .map_or(WitnessFamily::Fact, |fact| fact.family),
    }
}

/// Classifies the witness family of a single file need instruction.
#[must_use = "Use the family classification to price a file need instruction."]
pub(crate) fn need_family(
    need: &ScreenNeed,
    domains: &[ScreenDomain],
    facts: &[WitnessFact],
) -> WitnessFamily {
    match *need {
        ScreenNeed::PathMatches { .. } => WitnessFamily::Filename,
        ScreenNeed::SyntaxMatches { .. } => WitnessFamily::Text,
        ScreenNeed::RowExists(slot) | ScreenNeed::FactColumnMatches { slot, .. } => facts
            .get(slot.0)
            .map_or(WitnessFamily::Fact, |fact| fact.family),
        ScreenNeed::Some(domain) => domains
            .get(domain.0)
            .map_or(WitnessFamily::Logic, |item| domain_family(item, facts)),
        ScreenNeed::Any
        | ScreenNeed::Empty
        | ScreenNeed::Both { .. }
        | ScreenNeed::Either { .. }
        | ScreenNeed::Terms { .. }
        | ScreenNeed::InvalidPattern(_) => WitnessFamily::Logic,
    }
}

/// Recursive cost-ordering pass swapping expensive operands behind cheaper ones.
struct CostScheduler<'a, F> {
    /// Program state being ordered in place.
    state: &'a mut WitnessProgramState,
    /// Pricing callback supplied by `Price`.
    price: F,
    /// Memoized prices per domain index.
    domain_prices: Vec<Option<TestPrice>>,
    /// Memoized prices per need index.
    need_prices: Vec<Option<TestPrice>>,
}

impl<F> CostScheduler<'_, F>
where
    F: Fn(WitnessFamily) -> Count,
{
    /// Orders and prices a file need instruction recursively.
    fn schedule_need(&mut self, id: NeedId) -> TestPrice {
        if let Some(Some(cached)) = self.need_prices.get(id.0) {
            return *cached;
        }
        let Some(need) = self.state.needs.get(id.0).cloned() else {
            return TestPrice::default();
        };
        let family = need_family(&need, &self.state.domains, &self.state.facts);
        let mut total = TestPrice::of_family(family, (self.price)(family));
        match need {
            ScreenNeed::Both { left, right } | ScreenNeed::Either { left, right } => {
                let left_p = self.schedule_need(left);
                let right_p = self.schedule_need(right);
                total = total.combined(left_p).combined(right_p);
                if usize::from(left_p.cost) > usize::from(right_p.cost)
                    && let Some(
                        ScreenNeed::Both {
                            left: lhs,
                            right: rhs,
                        }
                        | ScreenNeed::Either {
                            left: lhs,
                            right: rhs,
                        },
                    ) = self.state.needs.get_mut(id.0)
                {
                    core::mem::swap(lhs, rhs);
                }
            }
            ScreenNeed::Terms { terms, .. } => {
                let mut scored = Vec::with_capacity(terms.len());
                for item in terms {
                    let item_p = self.schedule_need(item);
                    total = total.combined(item_p);
                    scored.push(ScoredNeed {
                        cost: item_p.cost,
                        id: item,
                    });
                }
                scored.sort_unstable_by_key(|entry| (usize::from(entry.cost), entry.id.0));
                if let Some(ScreenNeed::Terms { terms: target, .. }) =
                    self.state.needs.get_mut(id.0)
                {
                    *target = scored.into_iter().map(|entry| entry.id).collect();
                }
            }
            ScreenNeed::Some(domain) => total = total.combined(self.schedule_domain(domain)),
            ScreenNeed::Any
            | ScreenNeed::Empty
            | ScreenNeed::PathMatches { .. }
            | ScreenNeed::SyntaxMatches { .. }
            | ScreenNeed::RowExists(_)
            | ScreenNeed::FactColumnMatches { .. }
            | ScreenNeed::InvalidPattern(_) => {}
        }
        if let Some(slot) = self.need_prices.get_mut(id.0) {
            *slot = Some(total);
        }
        total
    }

    /// Orders and prices a node domain instruction recursively.
    fn schedule_domain(&mut self, id: DomainId) -> TestPrice {
        if let Some(Some(cached)) = self.domain_prices.get(id.0) {
            return *cached;
        }
        let Some(domain) = self.state.domains.get(id.0).cloned() else {
            return TestPrice::default();
        };
        let family = domain_family(&domain, &self.state.facts);
        let mut total = TestPrice::of_family(family, (self.price)(family));
        match domain {
            ScreenDomain::Both { left, right } | ScreenDomain::Either { left, right } => {
                let left_p = self.schedule_domain(left);
                let right_p = self.schedule_domain(right);
                total = total.combined(left_p).combined(right_p);
                if usize::from(left_p.cost) > usize::from(right_p.cost)
                    && let Some(
                        ScreenDomain::Both {
                            left: lhs,
                            right: rhs,
                        }
                        | ScreenDomain::Either {
                            left: lhs,
                            right: rhs,
                        },
                    ) = self.state.domains.get_mut(id.0)
                {
                    core::mem::swap(lhs, rhs);
                }
            }
            ScreenDomain::Parents(inner) | ScreenDomain::Children(inner) => {
                total = total.combined(self.schedule_domain(inner));
            }
            ScreenDomain::Any
            | ScreenDomain::Empty
            | ScreenDomain::HasParent
            | ScreenDomain::Kind(_)
            | ScreenDomain::Text(_)
            | ScreenDomain::TextMatching { .. }
            | ScreenDomain::Fact { .. }
            | ScreenDomain::FactMatching { .. } => {}
        }
        if let Some(slot) = self.domain_prices.get_mut(id.0) {
            *slot = Some(total);
        }
        total
    }
}

/// Visits exact outputs first, then positive roots, ordering tests and returning per-need costs.
#[must_use = "Pass the returned per-need cost table into compaction and associative grouping."]
pub(crate) fn schedule_program(
    state: &mut WitnessProgramState,
    price: impl Fn(WitnessFamily) -> Count,
) -> Vec<Count> {
    let domain_len = state.domains.len();
    let need_len = state.needs.len();
    let exact_nodes: Vec<DomainId> = state.exact.iter().map(|cert| cert.nodes).collect();
    let exact_guards: Vec<NeedId> = state.exact.iter().map(|cert| cert.guard).collect();
    let roots_snapshot = state.roots.clone();

    let mut scheduler = CostScheduler {
        state,
        price,
        domain_prices: vec![None; domain_len],
        need_prices: vec![None; need_len],
    };
    for node in exact_nodes {
        let _price = scheduler.schedule_domain(node);
    }
    for guard in exact_guards {
        let _price = scheduler.schedule_need(guard);
    }
    for root in roots_snapshot {
        let _price = scheduler.schedule_need(root);
    }
    scheduler
        .need_prices
        .into_iter()
        .map(|entry| entry.map_or(Count::from(0_usize), |val| val.cost))
        .collect()
}
