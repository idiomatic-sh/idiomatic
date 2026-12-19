//! Boolean disjunction factoring and equal-cost fact-popularity tie-breaking for witness compaction.
use crate::screen::concepts::compile::constants::NEED_ANY;
use crate::screen::concepts::compile::types::{
    ConjunctionKind, DomainId, NeedId, ScreenDomain, ScreenNeed, WitnessProgram,
};
use ryo_table::table::types::Count;
use ryo_tree::tree_read::types::Presence;

/// Maximum depth while flattening top-level conjuncts inside [`factor_disjunction_common_conjuncts`].
const MAX_FACTOR_CONJUNCT_DEPTH: usize = 16_usize;

/// Flattens top-level `Both` and `Terms(All)` conjuncts of `id` into `out` without duplicating ids.
fn collect_top_conjuncts(needs: &[ScreenNeed], id: NeedId, depth: Count, out: &mut Vec<NeedId>) {
    let level = usize::from(depth);
    if level >= MAX_FACTOR_CONJUNCT_DEPTH {
        if !out.contains(&id) {
            out.push(id);
        }
        return;
    }
    match needs.get(id.0) {
        Some(ScreenNeed::Both { left, right }) => {
            let next = Count::from(level.saturating_add(1_usize));
            collect_top_conjuncts(needs, *left, next, out);
            collect_top_conjuncts(needs, *right, next, out);
        }
        Some(ScreenNeed::Terms {
            kind: ConjunctionKind::All,
            terms,
        }) => {
            let next = Count::from(level.saturating_add(1_usize));
            for &term in terms {
                collect_top_conjuncts(needs, term, next, out);
            }
        }
        _ => {
            if !out.contains(&id) {
                out.push(id);
            }
        }
    }
}

/// Pushes a binary `ScreenNeed::Both` chain for `items` (returning `NEED_ANY` when empty).
fn push_both_chain(
    needs: &mut Vec<ScreenNeed>,
    costs: &mut Vec<Count>,
    items: &[NeedId],
) -> NeedId {
    let mut iter = items.iter().copied();
    let Some(mut acc) = iter.next() else {
        return NEED_ANY;
    };
    for next in iter {
        let acc_cost = costs.get(acc.0).copied().map_or(0_usize, usize::from);
        let next_cost = costs.get(next.0).copied().map_or(0_usize, usize::from);
        let (left, right) = if acc_cost > next_cost {
            (next, acc)
        } else {
            (acc, next)
        };
        let id = NeedId(needs.len());
        needs.push(ScreenNeed::Both { left, right });
        costs.push(Count::from(acc_cost.max(next_cost)));
        acc = id;
    }
    acc
}

/// Factors common top-level conjuncts out of `ScreenNeed::Either` nodes (`(A & B) | (A & C)` ->
/// `A & (B | C)` and `A | (A & B)` -> `A`) so shared cheap checks hoist ahead of niche checks.
pub(super) fn factor_disjunction_common_conjuncts(
    state: &mut WitnessProgram,
    costs: &mut Vec<Count>,
) {
    let original_len = state.needs.len();
    let mut left_terms = Vec::new();
    let mut right_terms = Vec::new();
    let mut common = Vec::new();
    let mut left_rem = Vec::new();
    let mut right_rem = Vec::new();
    for idx in 0_usize..original_len {
        let Some(&ScreenNeed::Either { left, right }) = state.needs.get(idx) else {
            continue;
        };
        left_terms.clear();
        right_terms.clear();
        collect_top_conjuncts(&state.needs, left, Count::from(0_usize), &mut left_terms);
        collect_top_conjuncts(&state.needs, right, Count::from(0_usize), &mut right_terms);
        common.clear();
        left_rem.clear();
        for &term in &left_terms {
            if right_terms.contains(&term) {
                common.push(term);
            } else {
                left_rem.push(term);
            }
        }
        if common.is_empty() {
            continue;
        }
        right_rem.clear();
        for &term in &right_terms {
            if !common.contains(&term) {
                right_rem.push(term);
            }
        }
        let tail = if left_rem.is_empty() || right_rem.is_empty() {
            NEED_ANY
        } else {
            let l_id = push_both_chain(&mut state.needs, costs, &left_rem);
            let r_id = push_both_chain(&mut state.needs, costs, &right_rem);
            let l_cost = costs.get(l_id.0).copied().map_or(0_usize, usize::from);
            let r_cost = costs.get(r_id.0).copied().map_or(0_usize, usize::from);
            let (first, second) = if l_cost > r_cost {
                (r_id, l_id)
            } else {
                (l_id, r_id)
            };
            let disj_id = NeedId(state.needs.len());
            state.needs.push(ScreenNeed::Either {
                left: first,
                right: second,
            });
            costs.push(Count::from(l_cost.max(r_cost)));
            disj_id
        };
        if tail != NEED_ANY {
            common.push(tail);
        }
        if common.len() == 1_usize {
            if let Some(&only) = common.first()
                && let Some(only_need) = state.needs.get(only.0).cloned()
            {
                let only_cost = costs.get(only.0).copied().unwrap_or(Count::from(0_usize));
                if let Some(slot) = state.needs.get_mut(idx) {
                    *slot = only_need;
                }
                if let Some(cost_slot) = costs.get_mut(idx) {
                    *cost_slot = only_cost;
                }
            }
        } else if let Some((&last, prefix)) = common.split_last() {
            let prefix_id = push_both_chain(&mut state.needs, costs, prefix);
            let p_cost = costs.get(prefix_id.0).copied().map_or(0_usize, usize::from);
            let l_cost = costs.get(last.0).copied().map_or(0_usize, usize::from);
            let (first, second) = if p_cost > l_cost {
                (last, prefix_id)
            } else {
                (prefix_id, last)
            };
            if let Some(slot) = state.needs.get_mut(idx) {
                *slot = ScreenNeed::Both {
                    left: first,
                    right: second,
                };
            }
            if let Some(cost_slot) = costs.get_mut(idx) {
                *cost_slot = Count::from(p_cost.max(l_cost));
            }
        } else {
            // Unreachable because `common` is non-empty.
        }
    }
}

/// Tie-break key within equal-family cost buckets: lower rarity (more shared across roots)
/// and cheaper fact check kind (`RowExists` < `FactColumnScalar` < `FactColumnMatches` < `Some(Fact)`)
/// are evaluated first.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct FactTieRank {
    /// Rarity of the probed fact relation (`max_count - count`); `0` for non-fact checks.
    rarity: usize,
    /// Relative probe cost within the same relation (`0..=4`).
    probe_kind: u8,
}

/// Per-fact-slot popularity summary across all roots in a [`WitnessProgram`].
pub(super) struct FactPopularity {
    /// Number of witness roots referencing each `FactSlot`.
    counts: Vec<usize>,
    /// Maximum root count across all slots.
    max_count: usize,
}

/// Collects distinct `FactSlot` indices referenced inside `domain` into `seen_slots`.
fn collect_domain_fact_slots(
    state: &WitnessProgram,
    domain: DomainId,
    seen_domains: &mut [Presence],
    seen_slots: &mut [Presence],
) {
    let Some(flag) = seen_domains.get_mut(domain.0) else {
        return;
    };
    if *flag == Presence::Present {
        return;
    }
    *flag = Presence::Present;
    match state.domains.get(domain.0) {
        Some(
            ScreenDomain::Fact { slot, .. }
            | ScreenDomain::FactScalar { slot, .. }
            | ScreenDomain::FactMatching { slot, .. },
        ) => {
            if let Some(slot_flag) = seen_slots.get_mut(slot.0) {
                *slot_flag = Presence::Present;
            }
        }
        Some(ScreenDomain::Both { left, right } | ScreenDomain::Either { left, right }) => {
            collect_domain_fact_slots(state, *left, seen_domains, seen_slots);
            collect_domain_fact_slots(state, *right, seen_domains, seen_slots);
        }
        Some(
            ScreenDomain::Parents(inner)
            | ScreenDomain::Children(inner)
            | ScreenDomain::Ancestors(inner)
            | ScreenDomain::Descendants(inner)
            | ScreenDomain::SameSpan(inner),
        ) => {
            collect_domain_fact_slots(state, *inner, seen_domains, seen_slots);
        }
        Some(
            ScreenDomain::Any
            | ScreenDomain::Empty
            | ScreenDomain::HasParent
            | ScreenDomain::Kind(_)
            | ScreenDomain::Field(_)
            | ScreenDomain::Text(_)
            | ScreenDomain::NonEmptyText
            | ScreenDomain::TextMatching { .. },
        )
        | None => {}
    }
}

/// Collects distinct `FactSlot` indices referenced inside `need` into `seen_slots`.
fn collect_need_fact_slots(
    state: &WitnessProgram,
    need: NeedId,
    seen_needs: &mut [Presence],
    seen_domains: &mut [Presence],
    seen_slots: &mut [Presence],
) {
    let Some(flag) = seen_needs.get_mut(need.0) else {
        return;
    };
    if *flag == Presence::Present {
        return;
    }
    *flag = Presence::Present;
    match state.needs.get(need.0) {
        Some(
            ScreenNeed::RowExists(slot)
            | ScreenNeed::FactColumnScalar { slot, .. }
            | ScreenNeed::FactColumnMatches { slot, .. },
        ) => {
            if let Some(slot_flag) = seen_slots.get_mut(slot.0) {
                *slot_flag = Presence::Present;
            }
        }
        Some(ScreenNeed::Some(domain)) => {
            collect_domain_fact_slots(state, *domain, seen_domains, seen_slots);
        }
        Some(ScreenNeed::Both { left, right } | ScreenNeed::Either { left, right }) => {
            collect_need_fact_slots(state, *left, seen_needs, seen_domains, seen_slots);
            collect_need_fact_slots(state, *right, seen_needs, seen_domains, seen_slots);
        }
        Some(ScreenNeed::Terms { terms, .. }) => {
            for &term in terms {
                collect_need_fact_slots(state, term, seen_needs, seen_domains, seen_slots);
            }
        }
        Some(
            ScreenNeed::Any
            | ScreenNeed::Empty
            | ScreenNeed::PathMatches { .. }
            | ScreenNeed::SyntaxMatches { .. }
            | ScreenNeed::SourceBytesMatch { .. }
            | ScreenNeed::InvalidPattern(_),
        )
        | None => {}
    }
}

/// Counts how many witness roots reference each `FactSlot` so shared relations probe first.
pub(super) fn compute_fact_popularity(state: &WitnessProgram) -> FactPopularity {
    let mut counts = vec![0_usize; state.facts.len()];
    if state.facts.is_empty() {
        return FactPopularity {
            counts,
            max_count: 0_usize,
        };
    }
    let mut seen_needs = vec![Presence::Absent; state.needs.len()];
    let mut seen_domains = vec![Presence::Absent; state.domains.len()];
    let mut seen_slots = vec![Presence::Absent; state.facts.len()];
    for &root in &state.roots {
        seen_needs.fill(Presence::Absent);
        seen_domains.fill(Presence::Absent);
        seen_slots.fill(Presence::Absent);
        collect_need_fact_slots(
            state,
            root,
            &mut seen_needs,
            &mut seen_domains,
            &mut seen_slots,
        );
        for (cnt, &hit) in counts.iter_mut().zip(seen_slots.iter()) {
            if hit == Presence::Present {
                *cnt = cnt.saturating_add(1_usize);
            }
        }
    }
    let max_count = counts.iter().copied().max().unwrap_or(0_usize);
    FactPopularity { counts, max_count }
}

/// Swaps a binary `Both`/`Either` pair at `root_idx` when equal-cost tie-breaking prefers `second`.
pub(super) fn order_binary_need(
    state: &mut WitnessProgram,
    costs: &[Count],
    popularity: &FactPopularity,
    root_idx: usize,
    flat: &[NeedId],
) {
    let [first, second] = flat else {
        return;
    };
    let first_key = (
        costs.get(first.0).copied().map_or(0_usize, usize::from),
        fact_tie_rank(state, popularity, *first),
    );
    let second_key = (
        costs.get(second.0).copied().map_or(0_usize, usize::from),
        fact_tie_rank(state, popularity, *second),
    );
    if first_key > second_key
        && let Some(
            ScreenNeed::Both {
                left: lhs,
                right: rhs,
            }
            | ScreenNeed::Either {
                left: lhs,
                right: rhs,
            },
        ) = state.needs.get_mut(root_idx)
    {
        core::mem::swap(lhs, rhs);
    }
}

/// Computes the secondary tie-break rank for one need inside equal-family cost buckets.
pub(super) fn fact_tie_rank(
    state: &WitnessProgram,
    popularity: &FactPopularity,
    id: NeedId,
) -> FactTieRank {
    let slot_rarity = |slot: usize| {
        let pop = popularity.counts.get(slot).copied().unwrap_or(0_usize);
        popularity.max_count.saturating_sub(pop)
    };
    match state.needs.get(id.0) {
        Some(ScreenNeed::RowExists(slot)) => FactTieRank {
            rarity: slot_rarity(slot.0),
            probe_kind: 0_u8,
        },
        Some(ScreenNeed::FactColumnScalar { slot, .. }) => FactTieRank {
            rarity: slot_rarity(slot.0),
            probe_kind: 1_u8,
        },
        Some(ScreenNeed::FactColumnMatches { slot, .. }) => FactTieRank {
            rarity: slot_rarity(slot.0),
            probe_kind: 2_u8,
        },
        Some(ScreenNeed::Some(domain)) => match state.domains.get(domain.0) {
            Some(
                ScreenDomain::Fact { slot, .. }
                | ScreenDomain::FactScalar { slot, .. }
                | ScreenDomain::FactMatching { slot, .. },
            ) => FactTieRank {
                rarity: slot_rarity(slot.0),
                probe_kind: 3_u8,
            },
            _ => FactTieRank {
                rarity: 0_usize,
                probe_kind: 0_u8,
            },
        },
        Some(ScreenNeed::Either { left, right }) => {
            let l_rank = fact_tie_rank(state, popularity, *left);
            let r_rank = fact_tie_rank(state, popularity, *right);
            FactTieRank {
                rarity: l_rank.rarity.max(r_rank.rarity),
                probe_kind: 4_u8,
            }
        }
        _ => FactTieRank {
            rarity: 0_usize,
            probe_kind: 0_u8,
        },
    }
}
