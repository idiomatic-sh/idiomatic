//! Fixed-price witness ordering service, family classification, and recursive cost scheduling.

use super::interface::Price;
use super::types::{FamilyMask, TestPrice, WitnessFamily};
use crate::screen::concepts::compact::service::WitnessCompactor;
use crate::screen::concepts::compile::types::{
    DomainId, NeedId, ScreenDomain, ScreenNeed, WitnessFact, WitnessProgram,
};
use crate::screen::types::ScreenPoint;
use instrumentation::Instruments;
use ryo_table::table::types::Count;

impl TestPrice {
    /// Constructs a price for a single family with its assigned cost.
    #[must_use = "Use the constructed TestPrice to compare and order witness branches."]
    pub(crate) const fn of_family(family: WitnessFamily, cost: Count) -> Self {
        Self {
            mask: family_bit(family),
            cost,
        }
    }

    /// Combines two branch prices by unioning masks and taking the maximum cost.
    #[must_use = "Use the combined TestPrice to propagate parent expression cost."]
    pub(crate) fn combined(self, other: Self) -> Self {
        let left_cost = usize::from(self.cost);
        let right_cost = usize::from(other.cost);
        Self {
            mask: FamilyMask(self.mask.0 | other.mask.0),
            cost: Count::from(left_cost.max(right_cost)),
        }
    }
}

/// Returns the one-bit mask representing `family`.
#[must_use = "Use the bitmask to record reached witness families."]
pub(crate) const fn family_bit(family: WitnessFamily) -> FamilyMask {
    let shift: u8 = match family {
        WitnessFamily::Logic => 0_u8,
        WitnessFamily::Shape => 1_u8,
        WitnessFamily::Text => 2_u8,
        WitnessFamily::Fact => 3_u8,
        WitnessFamily::Parent => 4_u8,
        WitnessFamily::Child => 5_u8,
        WitnessFamily::Exclusion => 6_u8,
        WitnessFamily::Row => 7_u8,
        WitnessFamily::Schedule => 8_u8,
        WitnessFamily::Count => 9_u8,
        WitnessFamily::Sets => 10_u8,
        WitnessFamily::Filename => 11_u8,
        WitnessFamily::Project => 12_u8,
    };
    FamilyMask(1_u16 << shift)
}

/// Default fixed cost per witness family, matching build 139's cost order.
#[must_use = "Pass the default family cost to WitnessProgram::arrange_by."]
pub(crate) fn default_family_cost(family: WitnessFamily) -> Count {
    let rank: usize = match family {
        WitnessFamily::Logic => 0_usize,
        WitnessFamily::Shape => 1_usize,
        WitnessFamily::Filename => 2_usize,
        WitnessFamily::Project => 3_usize,
        WitnessFamily::Text => 4_usize,
        WitnessFamily::Parent | WitnessFamily::Child => 5_usize,
        WitnessFamily::Row => 6_usize,
        WitnessFamily::Exclusion => 7_usize,
        WitnessFamily::Sets => 8_usize,
        WitnessFamily::Count => 9_usize,
        WitnessFamily::Fact => 10_usize,
        WitnessFamily::Schedule => 11_usize,
    };
    Count::from(rank)
}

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
        ScreenDomain::Kind(_) | ScreenDomain::Field(_) | ScreenDomain::HasParent => {
            WitnessFamily::Shape
        }
        ScreenDomain::Text(_) | ScreenDomain::TextMatching { .. } => WitnessFamily::Text,
        ScreenDomain::Parents(_) => WitnessFamily::Parent,
        ScreenDomain::Children(_) => WitnessFamily::Child,
        ScreenDomain::Fact { slot, .. }
        | ScreenDomain::FactMatching { slot, .. }
        | ScreenDomain::FactScalar { slot, .. } => facts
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
        ScreenNeed::RowExists(slot)
        | ScreenNeed::FactColumnMatches { slot, .. }
        | ScreenNeed::FactColumnScalar { slot, .. } => facts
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
    state: &'a mut WitnessProgram,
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
            | ScreenNeed::FactColumnScalar { .. }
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
            | ScreenDomain::Field(_)
            | ScreenDomain::Text(_)
            | ScreenDomain::TextMatching { .. }
            | ScreenDomain::Fact { .. }
            | ScreenDomain::FactMatching { .. }
            | ScreenDomain::FactScalar { .. } => {}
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
    state: &mut WitnessProgram,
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

/// Default [`Price`] service applying build 139's fixed cost per witness family.
#[derive(Clone, Debug)]
pub struct PriceService<I> {
    /// Reachability pass applied after scheduling.
    compactor: WitnessCompactor<I>,
    /// Measuring adapter injected at composition time.
    instruments: I,
}

impl<I> PriceService<I>
where
    I: Instruments,
{
    /// Builds the fixed-price cost-ordering service with its measuring kit.
    #[must_use = "Constructing PriceService has no effect unless handed to ScreenService or Price::arrange is called."]
    pub fn new(instruments: I) -> Self {
        Self {
            compactor: WitnessCompactor::new(instruments.clone()),
            instruments,
        }
    }
}

impl<I> Price for PriceService<I>
where
    I: Instruments,
{
    fn arrange(&self, program: &mut WitnessProgram) {
        let start = self.instruments.enter(ScreenPoint::PrepareArrange.into());
        let costs = schedule_program(program, default_family_cost);
        self.compactor.compact(program, &costs);
        self.instruments.leave(start, &[]);
    }
}
