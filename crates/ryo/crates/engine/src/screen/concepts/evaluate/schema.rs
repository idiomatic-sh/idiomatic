//! Core memoized witness domain and need evaluation over `ScreenFile`.

use super::types::{
    BitHit, DomainMemoAnswer, FactSlotStatus, NeedMemoAnswer, WitnessBitMask, WitnessEvalState,
};
use crate::screen::concepts::compile::types::{
    ConjunctionKind, DOMAIN_ANY, DOMAIN_EMPTY, DomainId, NEED_ANY, NEED_EMPTY, NeedId, PatternSlot,
    Polarity, ReachMode, ScreenDomain, ScreenNeed, StepDirection, WitnessEdge, WitnessProgram,
};
use crate::screen::concepts::probe::service::{
    eval_fact_column_need, eval_fact_domain, for_each_position, match_bytes_direct,
    match_word_cached, probe_fact_exists,
};
use crate::screen::interface::ScreenFile;
use crate::screen::types::PositionWords;
use ryo_symbols::{TextBytes, TextLookup};
use ryo_table::Position;
use ryo_tree::TreeRead as _;

/// Evaluates a compiled lazy neighbor [`WitnessEdge`] into a filtered bitset.
fn eval_lazy_edge<F>(
    program: &WitnessProgram,
    edge: WitnessEdge,
    file: &F,
    eval: &mut WitnessEvalState,
) -> DomainMemoAnswer
where
    F: ScreenFile,
{
    let DomainMemoAnswer::Nodes(candidates) = eval_domain(program, edge.candidates, file, eval)
    else {
        return DomainMemoAnswer::Unconstrained;
    };
    if candidates.has_any() == BitHit::Absent {
        return DomainMemoAnswer::Nodes(WitnessBitMask::default());
    }
    let targets = eval_domain(program, edge.targets, file, eval);
    let tree = file.tree();
    let mut out = WitnessBitMask::default();
    let target_hit = |pos: Position| match &targets {
        DomainMemoAnswer::Unconstrained | DomainMemoAnswer::Pending => true,
        DomainMemoAnswer::Nodes(set) => set.contains_position(pos) == BitHit::Present,
    };
    for_each_position(&candidates, |pos| {
        let matched = match (edge.direction, edge.reach) {
            (StepDirection::ToChild, ReachMode::Direct) => {
                tree.children_of(pos).iter().copied().any(target_hit)
            }
            (StepDirection::ToParent, ReachMode::Direct) => {
                let parent = tree.parent_of(pos);
                parent != pos && target_hit(parent)
            }
        };
        if matched {
            out.insert_position(pos);
        }
    });
    DomainMemoAnswer::Nodes(out)
}

/// Evaluates one [`ScreenDomain`] with per-file memoization.
#[must_use = "Inspect the DomainMemoAnswer to check emptiness or extract certified nodes."]
pub(crate) fn eval_domain<F>(
    program: &WitnessProgram,
    id: DomainId,
    file: &F,
    eval: &mut WitnessEvalState,
) -> DomainMemoAnswer
where
    F: ScreenFile,
{
    if id == DOMAIN_ANY {
        return DomainMemoAnswer::Unconstrained;
    }
    if id == DOMAIN_EMPTY {
        return DomainMemoAnswer::Nodes(WitnessBitMask::default());
    }
    if let Some(cached) = eval.domain_answers.get(id.0)
        && !matches!(cached, DomainMemoAnswer::Pending)
    {
        return cached.clone();
    }
    let result = if let Some(Some(edge)) = program.as_ref().edges.get(id.0).copied() {
        eval_lazy_edge(program, edge, file, eval)
    } else if let Some(domain) = program.as_ref().domains.get(id.0).cloned() {
        compute_domain(program, &domain, file, eval)
    } else {
        DomainMemoAnswer::Unconstrained
    };
    if let Some(slot) = eval.domain_answers.get_mut(id.0) {
        *slot = result.clone();
    }
    result
}

/// Evaluates `ScreenDomain::Parents` or `ScreenDomain::Children`.
fn eval_neighbors<F>(
    program: &WitnessProgram,
    inner: DomainId,
    direction: StepDirection,
    file: &F,
    eval: &mut WitnessEvalState,
) -> DomainMemoAnswer
where
    F: ScreenFile,
{
    let DomainMemoAnswer::Nodes(mask) = eval_domain(program, inner, file, eval) else {
        return DomainMemoAnswer::Unconstrained;
    };
    let tree = file.tree();
    let mut out = WitnessBitMask::default();
    match direction {
        StepDirection::ToParent => for_each_position(&mask, |pos| {
            let parent = tree.parent_of(pos);
            if parent != pos {
                out.insert_position(parent);
            }
        }),
        StepDirection::ToChild => for_each_position(&mask, |pos| {
            for &child in tree.children_of(pos) {
                out.insert_position(child);
            }
        }),
    }
    DomainMemoAnswer::Nodes(out)
}

/// Computes the uncached [`DomainMemoAnswer`] for `domain`.
fn compute_domain<F>(
    program: &WitnessProgram,
    domain: &ScreenDomain,
    file: &F,
    eval: &mut WitnessEvalState,
) -> DomainMemoAnswer
where
    F: ScreenFile,
{
    let tree = file.tree();
    match domain {
        ScreenDomain::Any => DomainMemoAnswer::Unconstrained,
        ScreenDomain::Empty => DomainMemoAnswer::Nodes(WitnessBitMask::default()),
        ScreenDomain::HasParent => {
            let mut mask = WitnessBitMask::default();
            for raw in 0_usize..usize::from(tree.element_count()) {
                if let Ok(pos_u32) = u32::try_from(raw) {
                    let pos = Position::from(pos_u32);
                    if tree.parent_of(pos) != pos {
                        mask.insert_position(pos);
                    }
                }
            }
            DomainMemoAnswer::Nodes(mask)
        }
        ScreenDomain::Kind(kind) => {
            let mut mask = WitnessBitMask::default();
            for &pos in tree.ids_of_kind(*kind) {
                mask.insert_position(pos);
            }
            DomainMemoAnswer::Nodes(mask)
        }
        ScreenDomain::Text(spelling) => match file.words() {
            PositionWords::NotProjected => DomainMemoAnswer::Unconstrained,
            PositionWords::Projected(words) => {
                match file.find(TextBytes::from(spelling.0.as_bytes())) {
                    TextLookup::Found(word_id) => {
                        DomainMemoAnswer::Nodes(eval.literal_positions.positions_of(word_id, words))
                    }
                    TextLookup::Missing => DomainMemoAnswer::Nodes(WitnessBitMask::default()),
                }
            }
        },
        ScreenDomain::TextMatching { pattern, polarity } => match file.words() {
            PositionWords::NotProjected => DomainMemoAnswer::Unconstrained,
            PositionWords::Projected(words) => {
                let mut mask = WitnessBitMask::default();
                for (idx, &word) in words.iter().enumerate() {
                    if match_word_cached(program, *pattern, word, *polarity, file, eval)
                        == BitHit::Present
                        && let Ok(pos_u32) = u32::try_from(idx)
                    {
                        mask.insert_position(Position::from(pos_u32));
                    }
                }
                DomainMemoAnswer::Nodes(mask)
            }
        },
        ScreenDomain::Fact { .. } | ScreenDomain::FactMatching { .. } => {
            eval_fact_domain(program, domain, file, eval)
        }
        ScreenDomain::Both { left, right } => {
            let lhs = eval_domain(program, *left, file, eval);
            if let DomainMemoAnswer::Nodes(mask) = &lhs
                && mask.has_any() == BitHit::Absent
            {
                return DomainMemoAnswer::Nodes(WitnessBitMask::default());
            }
            match (lhs, eval_domain(program, *right, file, eval)) {
                (DomainMemoAnswer::Nodes(l_mask), DomainMemoAnswer::Nodes(r_mask)) => {
                    DomainMemoAnswer::Nodes(l_mask.intersect(&r_mask))
                }
                (
                    DomainMemoAnswer::Nodes(mask),
                    DomainMemoAnswer::Unconstrained | DomainMemoAnswer::Pending,
                )
                | (
                    DomainMemoAnswer::Unconstrained | DomainMemoAnswer::Pending,
                    DomainMemoAnswer::Nodes(mask),
                ) => DomainMemoAnswer::Nodes(mask),
                (
                    DomainMemoAnswer::Unconstrained | DomainMemoAnswer::Pending,
                    DomainMemoAnswer::Unconstrained | DomainMemoAnswer::Pending,
                ) => DomainMemoAnswer::Unconstrained,
            }
        }
        ScreenDomain::Either { left, right } => match (
            eval_domain(program, *left, file, eval),
            eval_domain(program, *right, file, eval),
        ) {
            (DomainMemoAnswer::Nodes(l_mask), DomainMemoAnswer::Nodes(r_mask)) => {
                DomainMemoAnswer::Nodes(l_mask.unite(&r_mask))
            }
            (
                DomainMemoAnswer::Nodes(_)
                | DomainMemoAnswer::Unconstrained
                | DomainMemoAnswer::Pending,
                _,
            ) => DomainMemoAnswer::Unconstrained,
        },
        ScreenDomain::Parents(inner) => {
            eval_neighbors(program, *inner, StepDirection::ToParent, file, eval)
        }
        ScreenDomain::Children(inner) => {
            eval_neighbors(program, *inner, StepDirection::ToChild, file, eval)
        }
    }
}

/// Evaluates `ScreenNeed::SyntaxMatches` using the lazy distinct-word scanner and tagged cache.
fn eval_syntax_matches<F>(
    program: &WitnessProgram,
    pattern: PatternSlot,
    polarity: Polarity,
    file: &F,
    eval: &mut WitnessEvalState,
) -> NeedMemoAnswer
where
    F: ScreenFile,
{
    let PositionWords::Projected(words) = file.words() else {
        return NeedMemoAnswer::MayHold;
    };
    let existing = eval.distinct_words.unique.clone();
    for word in existing {
        if match_word_cached(program, pattern, word, polarity, file, eval) == BitHit::Present {
            return NeedMemoAnswer::MayHold;
        }
    }
    while let Some(word) = eval.distinct_words.next_distinct(words) {
        if match_word_cached(program, pattern, word, polarity, file, eval) == BitHit::Present {
            return NeedMemoAnswer::MayHold;
        }
    }
    NeedMemoAnswer::Empty
}

/// Evaluates one [`ScreenNeed`] with per-file memoization and short-circuiting.
#[must_use = "Inspect NeedMemoAnswer to decide whether a witness root is proved empty."]
pub(crate) fn eval_need<F>(
    program: &WitnessProgram,
    id: NeedId,
    file: &F,
    eval: &mut WitnessEvalState,
) -> NeedMemoAnswer
where
    F: ScreenFile,
{
    if id == NEED_ANY {
        return NeedMemoAnswer::MayHold;
    }
    if id == NEED_EMPTY {
        return NeedMemoAnswer::Empty;
    }
    if let Some(&cached) = eval.need_answers.get(id.0)
        && cached != NeedMemoAnswer::Pending
    {
        return cached;
    }
    let Some(need) = program.as_ref().needs.get(id.0).cloned() else {
        return NeedMemoAnswer::MayHold;
    };
    let answer = match need {
        ScreenNeed::Any | ScreenNeed::InvalidPattern(_) => NeedMemoAnswer::MayHold,
        ScreenNeed::Empty => NeedMemoAnswer::Empty,
        ScreenNeed::Some(domain) => match eval_domain(program, domain, file, eval) {
            DomainMemoAnswer::Nodes(mask) if mask.has_any() == BitHit::Absent => {
                NeedMemoAnswer::Empty
            }
            DomainMemoAnswer::Nodes(_)
            | DomainMemoAnswer::Unconstrained
            | DomainMemoAnswer::Pending => NeedMemoAnswer::MayHold,
        },
        ScreenNeed::Both { left, right } => {
            if eval_need(program, left, file, eval) == NeedMemoAnswer::Empty {
                NeedMemoAnswer::Empty
            } else {
                eval_need(program, right, file, eval)
            }
        }
        ScreenNeed::Either { left, right } => {
            if eval_need(program, left, file, eval) == NeedMemoAnswer::MayHold {
                NeedMemoAnswer::MayHold
            } else {
                eval_need(program, right, file, eval)
            }
        }
        ScreenNeed::Terms { kind, terms } => {
            let (short, default_ans) = match kind {
                ConjunctionKind::All => (NeedMemoAnswer::Empty, NeedMemoAnswer::MayHold),
                ConjunctionKind::Any => (NeedMemoAnswer::MayHold, NeedMemoAnswer::Empty),
            };
            let mut result = default_ans;
            for term in terms {
                if eval_need(program, term, file, eval) == short {
                    result = short;
                    break;
                }
            }
            result
        }
        ScreenNeed::PathMatches { pattern, polarity } => {
            let path: &str = file.path().into();
            if match_bytes_direct(program, pattern, TextBytes::from(path.as_bytes()), polarity)
                == BitHit::Present
            {
                NeedMemoAnswer::MayHold
            } else {
                NeedMemoAnswer::Empty
            }
        }
        ScreenNeed::SyntaxMatches { pattern, polarity } => {
            eval_syntax_matches(program, pattern, polarity, file, eval)
        }
        ScreenNeed::RowExists(slot) => match probe_fact_exists(program, slot, file, eval) {
            FactSlotStatus::Empty => NeedMemoAnswer::Empty,
            FactSlotStatus::Occupied | FactSlotStatus::Unknown | FactSlotStatus::Unread => {
                NeedMemoAnswer::MayHold
            }
        },
        ScreenNeed::FactColumnMatches {
            slot,
            column,
            pattern,
            polarity,
        } => eval_fact_column_need(program, slot, column, pattern, polarity, file, eval),
    };
    if let Some(entry) = eval.need_answers.get_mut(id.0) {
        *entry = answer;
    }
    answer
}
