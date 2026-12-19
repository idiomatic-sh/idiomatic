//! Fixed-price witness ordering service, family classification, and recursive cost scheduling.
use super::interface::CostServicePort;
use super::types::{ClassifiedFamily, FamilyMask, TestPrice, WitnessFamily};
use crate::screen::concepts::compact::interface::CompactServicePort;
use crate::screen::concepts::compile::types::{
    DomainId, NeedId, ScreenDomain, ScreenNeed, WitnessFact, WitnessProgram,
};
use crate::screen::types::ScreenPoint;
use core::ops::BitOr;
use instrumentation::Instruments;
use ryo_table::table::types::Count;

/// Scored term used when ordering `ScreenNeed::Terms` without bare tuples.
#[derive(Clone, Copy, Debug)]
struct ScoredNeed {
    /// Price assigned to `id`.
    cost: Count,
    /// Need identifier being ordered.
    id: NeedId,
}

impl From<(&ScreenDomain, &[WitnessFact])> for ClassifiedFamily {
    fn from((domain, facts): (&ScreenDomain, &[WitnessFact])) -> Self {
        Self(match *domain {
            ScreenDomain::Any
            | ScreenDomain::Empty
            | ScreenDomain::Both { .. }
            | ScreenDomain::Either { .. } => WitnessFamily::Logic,
            ScreenDomain::Kind(_) | ScreenDomain::Field(_) | ScreenDomain::HasParent => {
                WitnessFamily::Shape
            }
            ScreenDomain::Text(_)
            | ScreenDomain::NonEmptyText
            | ScreenDomain::TextMatching { .. } => WitnessFamily::Text,
            ScreenDomain::Parents(_) | ScreenDomain::Ancestors(_) => WitnessFamily::Parent,
            ScreenDomain::Children(_)
            | ScreenDomain::Descendants(_)
            | ScreenDomain::SameSpan(_) => WitnessFamily::Child,
            ScreenDomain::Fact { slot, .. }
            | ScreenDomain::FactMatching { slot, .. }
            | ScreenDomain::FactScalar { slot, .. } => facts
                .get(slot.0)
                .map_or(WitnessFamily::Fact, |fact| fact.family),
        })
    }
}

impl From<(&ScreenNeed, &[ScreenDomain], &[WitnessFact])> for ClassifiedFamily {
    fn from((need, domains, facts): (&ScreenNeed, &[ScreenDomain], &[WitnessFact])) -> Self {
        Self(match *need {
            ScreenNeed::PathMatches { .. } => WitnessFamily::Filename,
            ScreenNeed::SyntaxMatches { .. } => WitnessFamily::Text,
            ScreenNeed::SourceBytesMatch { .. } => WitnessFamily::Sets,
            ScreenNeed::RowExists(slot)
            | ScreenNeed::FactColumnMatches { slot, .. }
            | ScreenNeed::FactColumnScalar { slot, .. } => facts
                .get(slot.0)
                .map_or(WitnessFamily::Fact, |fact| fact.family),
            ScreenNeed::Some(domain) => domains
                .get(domain.0)
                .map_or(WitnessFamily::Logic, |item| Self::from((item, facts)).0),
            ScreenNeed::Any
            | ScreenNeed::Empty
            | ScreenNeed::Both { .. }
            | ScreenNeed::Either { .. }
            | ScreenNeed::Terms { .. }
            | ScreenNeed::InvalidPattern(_) => WitnessFamily::Logic,
        })
    }
}

/// Recursive cost-ordering pass swapping expensive operands behind cheaper ones.
struct CostScheduler<'a> {
    /// Program state being ordered in place.
    state: &'a mut WitnessProgram,
    /// Memoized prices per domain index.
    domain_prices: Vec<Option<TestPrice>>,
    /// Memoized prices per need index.
    need_prices: Vec<Option<TestPrice>>,
}

impl<C, P: Fn(WitnessFamily) -> Count, I> CostService<C, P, I> {
    /// Orders and prices a file need instruction recursively.
    fn schedule_need(&self, schedule: &mut CostScheduler<'_>, id: NeedId) -> TestPrice {
        if let Some(Some(cached)) = schedule.need_prices.get(id.0) {
            return *cached;
        }
        let Some(need) = schedule.state.needs.get(id.0).cloned() else {
            return TestPrice::default();
        };
        let family = ClassifiedFamily::from((
            &need,
            schedule.state.domains.as_slice(),
            schedule.state.facts.as_slice(),
        ))
        .0;
        let mut total = TestPrice {
            mask: FamilyMask::from(family),
            cost: (self.price)(family),
        };
        match need {
            ScreenNeed::Both { left, right } | ScreenNeed::Either { left, right } => {
                let left_p = self.schedule_need(schedule, left);
                let right_p = self.schedule_need(schedule, right);
                total = total | left_p | right_p;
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
                    ) = schedule.state.needs.get_mut(id.0)
                {
                    core::mem::swap(lhs, rhs);
                }
            }
            ScreenNeed::Terms { terms, .. } => {
                let mut scored = Vec::with_capacity(terms.len());
                for item in terms {
                    let item_p = self.schedule_need(schedule, item);
                    total = total | item_p;
                    scored.push(ScoredNeed {
                        cost: item_p.cost,
                        id: item,
                    });
                }
                scored.sort_unstable_by_key(|entry| (usize::from(entry.cost), entry.id.0));
                if let Some(ScreenNeed::Terms { terms: target, .. }) =
                    schedule.state.needs.get_mut(id.0)
                {
                    *target = scored.into_iter().map(|entry| entry.id).collect();
                }
            }
            ScreenNeed::Some(domain) => total = total | self.schedule_domain(schedule, domain),
            ScreenNeed::Any
            | ScreenNeed::Empty
            | ScreenNeed::PathMatches { .. }
            | ScreenNeed::SyntaxMatches { .. }
            | ScreenNeed::SourceBytesMatch { .. }
            | ScreenNeed::RowExists(_)
            | ScreenNeed::FactColumnMatches { .. }
            | ScreenNeed::FactColumnScalar { .. }
            | ScreenNeed::InvalidPattern(_) => {}
        }
        if let Some(slot) = schedule.need_prices.get_mut(id.0) {
            *slot = Some(total);
        }
        total
    }

    /// Orders and prices a node domain instruction recursively.
    fn schedule_domain(&self, schedule: &mut CostScheduler<'_>, id: DomainId) -> TestPrice {
        if let Some(Some(cached)) = schedule.domain_prices.get(id.0) {
            return *cached;
        }
        let Some(domain) = schedule.state.domains.get(id.0).cloned() else {
            return TestPrice::default();
        };
        let family = ClassifiedFamily::from((&domain, schedule.state.facts.as_slice())).0;
        let mut total = TestPrice {
            mask: FamilyMask::from(family),
            cost: (self.price)(family),
        };
        match domain {
            ScreenDomain::Both { left, right } | ScreenDomain::Either { left, right } => {
                let left_p = self.schedule_domain(schedule, left);
                let right_p = self.schedule_domain(schedule, right);
                total = total | left_p | right_p;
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
                    ) = schedule.state.domains.get_mut(id.0)
                {
                    core::mem::swap(lhs, rhs);
                }
            }
            ScreenDomain::Parents(inner)
            | ScreenDomain::Children(inner)
            | ScreenDomain::Ancestors(inner)
            | ScreenDomain::Descendants(inner)
            | ScreenDomain::SameSpan(inner) => {
                total = total | self.schedule_domain(schedule, inner);
            }
            ScreenDomain::Any
            | ScreenDomain::Empty
            | ScreenDomain::HasParent
            | ScreenDomain::Kind(_)
            | ScreenDomain::Field(_)
            | ScreenDomain::Text(_)
            | ScreenDomain::NonEmptyText
            | ScreenDomain::TextMatching { .. }
            | ScreenDomain::Fact { .. }
            | ScreenDomain::FactMatching { .. }
            | ScreenDomain::FactScalar { .. } => {}
        }
        if let Some(slot) = schedule.domain_prices.get_mut(id.0) {
            *slot = Some(total);
        }
        total
    }
    /// Visits exact outputs first, then positive roots, ordering tests and returning per-need costs.
    #[must_use = "Pass the returned per-need cost table into compaction and associative grouping."]
    fn schedule_program(&self, state: &mut WitnessProgram) -> Vec<Count> {
        let domain_len = state.domains.len();
        let need_len = state.needs.len();
        let exact_nodes: Vec<DomainId> = state.exact.iter().map(|cert| cert.nodes).collect();
        let exact_guards: Vec<NeedId> = state.exact.iter().map(|cert| cert.guard).collect();
        let roots_snapshot = state.roots.clone();

        let mut scheduler = CostScheduler {
            state,
            domain_prices: vec![None; domain_len],
            need_prices: vec![None; need_len],
        };
        for node in exact_nodes {
            let _price = self.schedule_domain(&mut scheduler, node);
        }
        for guard in exact_guards {
            let _price = self.schedule_need(&mut scheduler, guard);
        }
        for root in roots_snapshot {
            let _price = self.schedule_need(&mut scheduler, root);
        }
        scheduler
            .need_prices
            .into_iter()
            .map(|entry| entry.map_or(Count::from(0_usize), |val| val.cost))
            .collect()
    }
}
/// Order witness branches and then compact the reachable instructions.
#[derive(Debug)]
pub(super) struct CostService<C, P, I> {
    /// Compaction policy applied to the ordered instructions.
    compactor: C,
    /// Price assigned to each witness family.
    price: P,
    /// Recorder for this preparation pass.
    instruments: I,
}

impl<C, P, I> CostService<C, P, I>
where
    I: Instruments,
{
    /// Bind both ordering choices before a program is prepared.
    pub(super) const fn new(compactor: C, price: P, instruments: I) -> Self {
        Self {
            compactor,
            price,
            instruments,
        }
    }
}

impl<C, P, I> CostServicePort for CostService<C, P, I>
where
    I: Instruments,
    C: CompactServicePort,
    P: Fn(WitnessFamily) -> Count + Send + Sync,
{
    fn arrange(&self, program: &mut WitnessProgram) {
        self.instruments
            .measure(ScreenPoint::PrepareArrange.into(), || {
                let costs = self.schedule_program(program);
                self.compactor.compact(program, &costs);
            });
    }
}

impl BitOr for TestPrice {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self {
        let left_cost = usize::from(self.cost);
        let right_cost = usize::from(rhs.cost);
        Self {
            mask: FamilyMask(self.mask.0 | rhs.mask.0),
            cost: Count::from(left_cost.max(right_cost)),
        }
    }
}

impl From<WitnessFamily> for FamilyMask {
    fn from(family: WitnessFamily) -> Self {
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
}

impl From<WitnessFamily> for Count {
    fn from(family: WitnessFamily) -> Self {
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
}
