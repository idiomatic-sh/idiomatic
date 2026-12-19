//! Reachability compaction, associative need grouping, and lazy neighbor edge extraction.
use super::interface::CompactServicePort;
use super::types::CompactArena;
use super::types::LazyEdges;
use super::types::ReachableCompactor;
use crate::screen::concepts::compile::constants::{DOMAIN_ANY, DOMAIN_EMPTY, NEED_ANY, NEED_EMPTY};
use crate::screen::concepts::compile::types::{
    ConjunctionKind, DomainId, NeedId, ReachMode, ScreenDomain, ScreenNeed, StepDirection,
    SyntaxOnlyFlag, WitnessEdge, WitnessProgram,
};
use crate::screen::concepts::word_patterns::types::PatternValidity;
use crate::screen::types::ScreenPoint;
use instrumentation::Instruments;
use rustc_hash::FxHashMap;
use ryo_table::table::types::Count;

mod factor;
mod syntax_bounds;

/// Sentinel count marking an instruction not yet copied during compaction.
const UNSEEN_INDEX: usize = usize::MAX;

impl<T> From<Vec<T>> for CompactArena<T> {
    /// Initializes a compaction arena over `old`.
    fn from(old: Vec<T>) -> Self {
        let len = old.len();
        Self {
            old,
            remap: vec![Count::from(UNSEEN_INDEX); len],
            kept: Vec::new(),
        }
    }
}

impl<T> CompactArena<T> {
    /// Appends `value` as the compacted representation of `old_idx` and returns its new index.
    fn keep(&mut self, old_idx: Count, value: T) -> Count {
        let next_idx = Count::from(self.kept.len());
        if let Some(slot) = self.remap.get_mut(usize::from(old_idx)) {
            *slot = next_idx;
        }
        self.kept.push(value);
        next_idx
    }
}

impl ReachableCompactor<'_> {
    /// Compacts one file need and returns its new [`NeedId`].
    fn compact_need(&mut self, old: NeedId) -> NeedId {
        if let Some(&mapped) = self.needs.remap.get(old.0)
            && usize::from(mapped) != UNSEEN_INDEX
        {
            return NeedId(usize::from(mapped));
        }
        let Some(slot_ref) = self.needs.old.get_mut(old.0) else {
            return NEED_ANY;
        };
        let mut value = core::mem::replace(slot_ref, ScreenNeed::Any);
        match &mut value {
            ScreenNeed::InvalidPattern(pat_slot) => {
                let valid = self
                    .patterns
                    .get(pat_slot.0)
                    .is_some_and(|pat| PatternValidity::from(pat) == PatternValidity::Valid);
                let resolved = if valid { NEED_EMPTY } else { NEED_ANY };
                if let Some(entry) = self.needs.remap.get_mut(old.0) {
                    *entry = Count::from(resolved.0);
                }
                return resolved;
            }
            ScreenNeed::Some(domain) => *domain = self.compact_domain(*domain),
            ScreenNeed::Both { left, right } | ScreenNeed::Either { left, right } => {
                *left = self.compact_need(*left);
                *right = self.compact_need(*right);
            }
            ScreenNeed::Terms { terms, .. } => {
                for item in terms.iter_mut() {
                    *item = self.compact_need(*item);
                }
            }
            ScreenNeed::Any
            | ScreenNeed::Empty
            | ScreenNeed::PathMatches { .. }
            | ScreenNeed::SyntaxMatches { .. }
            | ScreenNeed::SourceBytesMatch { .. }
            | ScreenNeed::RowExists(_)
            | ScreenNeed::FactColumnMatches { .. }
            | ScreenNeed::FactColumnScalar { .. } => {}
        }
        if let Some(mapped) = self.simplify_need(old, &value) {
            if let Some(entry) = self.needs.remap.get_mut(old.0) {
                *entry = Count::from(mapped.0);
            }
            return mapped;
        }
        if let Some(&existing) = self.need_dedup.get(&value) {
            if let Some(entry) = self.needs.remap.get_mut(old.0) {
                *entry = Count::from(existing.0);
            }
            return existing;
        }
        self.need_origins.push(Count::from(old.0));
        let kept = NeedId(usize::from(
            self.needs.keep(Count::from(old.0), value.clone()),
        ));
        let _old = self.need_dedup.insert(value, kept);
        kept
    }

    /// Applies algebraic identities to avoid storing redundant file needs.
    fn simplify_need(&mut self, old: NeedId, value: &ScreenNeed) -> Option<NeedId> {
        match *value {
            ScreenNeed::Any if old != NEED_ANY => Some(NEED_ANY),
            ScreenNeed::Empty if old != NEED_EMPTY => Some(NEED_EMPTY),
            ScreenNeed::Some(domain) if domain == DOMAIN_ANY => Some(NEED_ANY),
            ScreenNeed::Some(domain) if domain == DOMAIN_EMPTY => Some(NEED_EMPTY),
            ScreenNeed::Some(domain) => {
                if self.some_by_domain.len() <= domain.0 {
                    self.some_by_domain
                        .resize(domain.0 + 1_usize, Count::from(UNSEEN_INDEX));
                }
                if let Some(entry) = self.some_by_domain.get_mut(domain.0) {
                    if usize::from(*entry) != UNSEEN_INDEX {
                        return Some(NeedId(usize::from(*entry)));
                    }
                    *entry = Count::from(self.needs.kept.len());
                }
                None
            }
            ScreenNeed::Both { left, right } if left == NEED_EMPTY || right == NEED_EMPTY => {
                Some(NEED_EMPTY)
            }
            ScreenNeed::Both { left, right } if left == NEED_ANY || left == right => Some(right),
            ScreenNeed::Both { left, right } if right == NEED_ANY => Some(left),
            ScreenNeed::Either { left, right } if left == NEED_ANY || right == NEED_ANY => {
                Some(NEED_ANY)
            }
            ScreenNeed::Either { left, right } if left == NEED_EMPTY || left == right => {
                Some(right)
            }
            ScreenNeed::Either { left, right } if right == NEED_EMPTY => Some(left),
            ScreenNeed::Any
            | ScreenNeed::Empty
            | ScreenNeed::Both { .. }
            | ScreenNeed::Either { .. }
            | ScreenNeed::Terms { .. }
            | ScreenNeed::PathMatches { .. }
            | ScreenNeed::SyntaxMatches { .. }
            | ScreenNeed::SourceBytesMatch { .. }
            | ScreenNeed::RowExists(_)
            | ScreenNeed::FactColumnMatches { .. }
            | ScreenNeed::FactColumnScalar { .. }
            | ScreenNeed::InvalidPattern(_) => None,
        }
    }

    /// Compacts one node domain and returns its new [`DomainId`].
    fn compact_domain(&mut self, old: DomainId) -> DomainId {
        if let Some(&mapped) = self.domains.remap.get(old.0)
            && usize::from(mapped) != UNSEEN_INDEX
        {
            return DomainId(usize::from(mapped));
        }
        let Some(slot_ref) = self.domains.old.get_mut(old.0) else {
            return DOMAIN_ANY;
        };
        let mut value = core::mem::replace(slot_ref, ScreenDomain::Any);
        match &mut value {
            ScreenDomain::Both { left, right } | ScreenDomain::Either { left, right } => {
                *left = self.compact_domain(*left);
                *right = self.compact_domain(*right);
            }
            ScreenDomain::Parents(inner)
            | ScreenDomain::Children(inner)
            | ScreenDomain::Ancestors(inner)
            | ScreenDomain::Descendants(inner)
            | ScreenDomain::SameSpan(inner) => {
                *inner = self.compact_domain(*inner);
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
        let alias = match value {
            ScreenDomain::Any if old != DOMAIN_ANY => Some(DOMAIN_ANY),
            ScreenDomain::Empty if old != DOMAIN_EMPTY => Some(DOMAIN_EMPTY),
            ScreenDomain::Both { left, right } if left == DOMAIN_EMPTY || right == DOMAIN_EMPTY => {
                Some(DOMAIN_EMPTY)
            }
            ScreenDomain::Both { left, right } if left == DOMAIN_ANY || left == right => {
                Some(right)
            }
            ScreenDomain::Both { left, right } if right == DOMAIN_ANY => Some(left),
            ScreenDomain::Either { left, right } if left == DOMAIN_ANY || right == DOMAIN_ANY => {
                Some(DOMAIN_ANY)
            }
            ScreenDomain::Either { left, right } if left == DOMAIN_EMPTY || left == right => {
                Some(right)
            }
            ScreenDomain::Either { left, right } if right == DOMAIN_EMPTY => Some(left),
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
            | ScreenDomain::FactScalar { .. }
            | ScreenDomain::Both { .. }
            | ScreenDomain::Either { .. }
            | ScreenDomain::Parents(_)
            | ScreenDomain::Children(_)
            | ScreenDomain::Ancestors(_)
            | ScreenDomain::Descendants(_)
            | ScreenDomain::SameSpan(_) => None,
        };
        if let Some(mapped) = alias {
            if let Some(entry) = self.domains.remap.get_mut(old.0) {
                *entry = Count::from(mapped.0);
            }
            return mapped;
        }
        if let Some(&existing) = self.domain_dedup.get(&value) {
            if let Some(entry) = self.domains.remap.get_mut(old.0) {
                *entry = Count::from(existing.0);
            }
            return existing;
        }
        let kept = DomainId(usize::from(
            self.domains.keep(Count::from(old.0), value.clone()),
        ));
        let _old = self.domain_dedup.insert(value, kept);
        kept
    }
}

/// Folds single-use associative `Both` and `Either` chains into ordered short-circuit `Terms`.
fn group_associative_needs(state: &mut WitnessProgram, costs: &[Count]) {
    let fact_popularity = factor::compute_fact_popularity(state);
    let mut readers = vec![0_u32; state.needs.len()];
    let mut bump = |id: NeedId| {
        if let Some(cnt) = readers.get_mut(id.0) {
            *cnt = cnt.saturating_add(1_u32);
        }
    };
    for need in &state.needs {
        if let ScreenNeed::Both { left, right } | ScreenNeed::Either { left, right } = *need {
            bump(left);
            bump(right);
        }
    }
    for &root in &state.roots {
        bump(root);
    }
    for cert in &state.exact {
        bump(cert.guard);
    }
    let mut work = Vec::new();
    let mut flat = Vec::new();
    for root_idx in (0_usize..state.needs.len()).rev() {
        let Some(current) = state.needs.get(root_idx) else {
            continue;
        };
        let (kind, left, right) = match *current {
            ScreenNeed::Both { left, right } => (ConjunctionKind::All, left, right),
            ScreenNeed::Either { left, right } => (ConjunctionKind::Any, left, right),
            ScreenNeed::Any
            | ScreenNeed::Empty
            | ScreenNeed::Some(_)
            | ScreenNeed::Terms { .. }
            | ScreenNeed::PathMatches { .. }
            | ScreenNeed::SyntaxMatches { .. }
            | ScreenNeed::SourceBytesMatch { .. }
            | ScreenNeed::RowExists(_)
            | ScreenNeed::FactColumnMatches { .. }
            | ScreenNeed::FactColumnScalar { .. }
            | ScreenNeed::InvalidPattern(_) => continue,
        };
        work.extend([right, left]);
        while let Some(item) = work.pop() {
            let same = readers.get(item.0).copied() == Some(1_u32)
                && state.needs.get(item.0).is_some_and(|node| {
                    matches!(
                        (node, kind),
                        (ScreenNeed::Both { .. }, ConjunctionKind::All)
                            | (ScreenNeed::Either { .. }, ConjunctionKind::Any)
                    )
                });
            if same
                && let Some(slot) = state.needs.get_mut(item.0)
                && let ScreenNeed::Both {
                    left: cl,
                    right: cr,
                }
                | ScreenNeed::Either {
                    left: cl,
                    right: cr,
                } = core::mem::replace(slot, ScreenNeed::Any)
            {
                work.extend([cr, cl]);
            } else {
                flat.push(item);
            }
        }
        if flat.len() > 2_usize {
            flat.sort_unstable_by_key(|item| {
                (
                    costs.get(item.0).copied().map_or(0_usize, usize::from),
                    factor::fact_tie_rank(state, &fact_popularity, *item),
                    item.0,
                )
            });
            flat.dedup();
            if let Some(slot) = state.needs.get_mut(root_idx) {
                *slot = ScreenNeed::Terms {
                    kind,
                    terms: flat.clone().into_boxed_slice(),
                };
            }
        } else {
            factor::order_binary_need(state, costs, &fact_popularity, root_idx, &flat);
        }
        flat.clear();
    }
}

/// Compiles lazy neighbor edge descriptors for `Both(candidates, Parents/Children)`.
#[must_use = "Store the compiled edge descriptors on WitnessProgram."]
fn compile_lazy_edges(domains: &[ScreenDomain]) -> Vec<Option<WitnessEdge>> {
    let mut edges = vec![None; domains.len()];
    for (idx, domain) in domains.iter().enumerate() {
        let ScreenDomain::Both { left, right } = *domain else {
            continue;
        };
        let is_axis = |id: DomainId| {
            matches!(
                domains.get(id.0),
                Some(
                    ScreenDomain::Parents(_)
                        | ScreenDomain::Children(_)
                        | ScreenDomain::Ancestors(_)
                        | ScreenDomain::Descendants(_)
                )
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
            Some(ScreenDomain::Ancestors(targets)) => Some(WitnessEdge {
                candidates,
                targets: *targets,
                direction: StepDirection::ToChild,
                reach: ReachMode::Transitive,
            }),
            Some(ScreenDomain::Descendants(targets)) => Some(WitnessEdge {
                candidates,
                targets: *targets,
                direction: StepDirection::ToParent,
                reach: ReachMode::Transitive,
            }),
            Some(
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
                | ScreenDomain::FactScalar { .. }
                | ScreenDomain::Both { .. }
                | ScreenDomain::Either { .. }
                | ScreenDomain::SameSpan(_),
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
#[must_use = "Store syntax-only flags on WitnessProgram for pre-fill scheduling."]
fn compute_syntax_only(domains: &[ScreenDomain]) -> Vec<SyntaxOnlyFlag> {
    let mut flags = vec![SyntaxOnlyFlag::SyntaxOnly; domains.len()];
    for (idx, domain) in domains.iter().enumerate() {
        let reads = |id: DomainId| flags.get(id.0).copied() == Some(SyntaxOnlyFlag::ReadsFacts);
        let reads_facts = match domain {
            ScreenDomain::Fact { .. }
            | ScreenDomain::FactMatching { .. }
            | ScreenDomain::FactScalar { .. } => true,
            ScreenDomain::Both { left, right } | ScreenDomain::Either { left, right } => {
                reads(*left) || reads(*right)
            }
            ScreenDomain::Parents(inner)
            | ScreenDomain::Children(inner)
            | ScreenDomain::Ancestors(inner)
            | ScreenDomain::Descendants(inner)
            | ScreenDomain::SameSpan(inner) => reads(*inner),
            ScreenDomain::Any
            | ScreenDomain::Empty
            | ScreenDomain::HasParent
            | ScreenDomain::Kind(_)
            | ScreenDomain::Field(_)
            | ScreenDomain::Text(_)
            | ScreenDomain::NonEmptyText
            | ScreenDomain::TextMatching { .. } => false,
        };
        if reads_facts && let Some(slot) = flags.get_mut(idx) {
            *slot = SyntaxOnlyFlag::ReadsFacts;
        }
    }
    flags
}

/// Compacts reachable instructions, folds associative terms, and extracts lazy neighbor edges.
fn compact_and_optimize(state: &mut WitnessProgram, need_costs: &[Count]) {
    let old_domains = core::mem::take(&mut state.domains);
    let old_needs = core::mem::take(&mut state.needs);
    let mut compactor = ReachableCompactor {
        patterns: &state.patterns,
        domains: CompactArena::from(old_domains),
        needs: CompactArena::from(old_needs),
        some_by_domain: Vec::new(),
        domain_dedup: FxHashMap::default(),
        need_dedup: FxHashMap::default(),
        need_origins: Vec::new(),
    };
    let _any_d = compactor
        .domains
        .keep(Count::from(DOMAIN_ANY.0), ScreenDomain::Any);
    let _empty_d = compactor
        .domains
        .keep(Count::from(DOMAIN_EMPTY.0), ScreenDomain::Empty);
    let _any_n = compactor
        .needs
        .keep(Count::from(NEED_ANY.0), ScreenNeed::Any);
    compactor.need_origins.push(Count::from(NEED_ANY.0));
    let _empty_n = compactor
        .needs
        .keep(Count::from(NEED_EMPTY.0), ScreenNeed::Empty);
    compactor.need_origins.push(Count::from(NEED_EMPTY.0));

    for cert in &mut state.exact {
        cert.nodes = compactor.compact_domain(cert.nodes);
        cert.guard = compactor.compact_need(cert.guard);
    }
    for root in &mut state.roots {
        *root = compactor.compact_need(*root);
    }
    let mut compact_costs: Vec<Count> = compactor
        .need_origins
        .iter()
        .map(|&orig| {
            need_costs
                .get(usize::from(orig))
                .copied()
                .unwrap_or(Count::from(0_usize))
        })
        .collect();
    state.domains = compactor.domains.kept;
    state.needs = compactor.needs.kept;
    factor::factor_disjunction_common_conjuncts(state, &mut compact_costs);
    group_associative_needs(state, &compact_costs);
    syntax_bounds::derive_root_syntax_bounds(state);
    state.edges = LazyEdges::from(state.domains.as_slice()).0;
    state.syntax_only = compute_syntax_only(&state.domains);
}

/// Compact the reachable portion of a scheduled witness program.
#[derive(Clone, Debug)]
pub(super) struct CompactService<I> {
    /// Recorder shared with the pricing service.
    instruments: I,
}

impl<I> CompactService<I>
where
    I: Instruments,
{
    /// Bind the recorder at screen construction.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I> CompactServicePort for CompactService<I>
where
    I: Instruments,
{
    fn compact(&self, program: &mut WitnessProgram, costs: &[Count]) {
        self.instruments
            .measure(ScreenPoint::PrepareCompact.into(), || {
                compact_and_optimize(program, costs);
            });
    }
}

impl From<&[ScreenDomain]> for LazyEdges {
    fn from(domains: &[ScreenDomain]) -> Self {
        Self(compile_lazy_edges(domains))
    }
}
