//! Core memoized witness domain and need evaluation over `ScreenFile`.

use super::types::{
    BitHit, DomainMemoAnswer, DomainPrecision, FactSlotStatus, NeedMemoAnswer, WitnessBitMask,
    WitnessEvalState,
};
use crate::screen::concepts::compile::types::{
    ConjunctionKind, DOMAIN_ANY, DOMAIN_EMPTY, DomainId, NEED_ANY, NEED_EMPTY, NeedId, ReachMode,
    ScreenDomain, ScreenNeed, StepDirection, WitnessEdge, WitnessProgram,
};
use crate::screen::concepts::patterns::service::{
    eval_syntax_matches, eval_text_matching_domain, match_bytes_direct,
};
use crate::screen::concepts::patterns::types::PatternMatch;
use crate::screen::concepts::probe::service::{
    eval_fact_column_need, eval_fact_domain, for_each_position, probe_fact_exists,
};
use crate::screen::interface::ScreenFile;
use crate::screen::types::{PositionWords, ProjectionCoverage};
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
    use DomainMemoAnswer as Ans;
    let Ans::Nodes {
        mask: candidates,
        precision: cand_prec,
    } = eval_domain(program, edge.candidates, file, eval)
    else {
        return Ans::Unconstrained;
    };
    if candidates.has_any() == BitHit::Absent {
        return Ans::Nodes {
            mask: WitnessBitMask::default(),
            precision: cand_prec,
        };
    }
    let targets = eval_domain(program, edge.targets, file, eval);
    let precision = match &targets {
        Ans::Nodes { precision, .. } => cand_prec.combine(*precision),
        Ans::Unconstrained | Ans::Pending => DomainPrecision::Approximate,
    };
    let tree = file.tree();
    let mut out = WitnessBitMask::default();
    let target_hit = |pos: Position| match &targets {
        Ans::Unconstrained | Ans::Pending => true,
        Ans::Nodes { mask: set, .. } => set.contains_position(pos) == BitHit::Present,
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
    Ans::Nodes {
        mask: out,
        precision,
    }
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
        return DomainMemoAnswer::exact(WitnessBitMask::default());
    }
    if let Some(cached) = eval.domain_answers.get(id.0)
        && !matches!(cached, DomainMemoAnswer::Pending)
    {
        return cached.clone();
    }
    let result = if let Some(Some(edge)) = program.as_ref().edges.get(id.0).copied() {
        eval_lazy_edge(program, edge, file, eval)
    } else if let Some(domain) = program.as_ref().domains.get(id.0) {
        compute_domain(program, domain, file, eval)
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
    let DomainMemoAnswer::Nodes { mask, precision } = eval_domain(program, inner, file, eval)
    else {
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
    DomainMemoAnswer::Nodes {
        mask: out,
        precision,
    }
}

/// Evaluates `ScreenDomain::Both` preserving exactness metadata.
fn eval_both_domain<F>(
    program: &WitnessProgram,
    left: DomainId,
    right: DomainId,
    file: &F,
    eval: &mut WitnessEvalState,
) -> DomainMemoAnswer
where
    F: ScreenFile,
{
    use DomainMemoAnswer as Ans;
    let lhs = eval_domain(program, left, file, eval);
    if let Ans::Nodes { mask, .. } = &lhs
        && mask.has_any() == BitHit::Absent
    {
        return Ans::approx(WitnessBitMask::default());
    }
    match (lhs, eval_domain(program, right, file, eval)) {
        (
            Ans::Nodes {
                mask: lm,
                precision: lp,
            },
            Ans::Nodes {
                mask: rm,
                precision: rp,
            },
        ) => Ans::Nodes {
            mask: lm.intersect(&rm),
            precision: lp.combine(rp),
        },
        (Ans::Nodes { mask, .. }, Ans::Unconstrained | Ans::Pending)
        | (Ans::Unconstrained | Ans::Pending, Ans::Nodes { mask, .. }) => Ans::approx(mask),
        (Ans::Unconstrained | Ans::Pending, Ans::Unconstrained | Ans::Pending) => {
            Ans::Unconstrained
        }
    }
}

/// Evaluates `ScreenDomain::Either` preserving exactness metadata.
fn eval_either_domain<F>(
    program: &WitnessProgram,
    left: DomainId,
    right: DomainId,
    file: &F,
    eval: &mut WitnessEvalState,
) -> DomainMemoAnswer
where
    F: ScreenFile,
{
    use DomainMemoAnswer as Ans;
    match (
        eval_domain(program, left, file, eval),
        eval_domain(program, right, file, eval),
    ) {
        (
            Ans::Nodes {
                mask: lm,
                precision: lp,
            },
            Ans::Nodes {
                mask: rm,
                precision: rp,
            },
        ) => Ans::Nodes {
            mask: lm.unite(&rm),
            precision: lp.combine(rp),
        },
        (Ans::Nodes { .. } | Ans::Unconstrained | Ans::Pending, _) => Ans::Unconstrained,
    }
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
        ScreenDomain::Empty => DomainMemoAnswer::exact(WitnessBitMask::default()),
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
            DomainMemoAnswer::exact(mask)
        }
        ScreenDomain::Kind(kind) => {
            if file.complete().kinds != ProjectionCoverage::Complete {
                return DomainMemoAnswer::Unconstrained;
            }
            let mut mask = WitnessBitMask::default();
            for &pos in tree.ids_of_kind(*kind) {
                mask.insert_position(pos);
            }
            DomainMemoAnswer::exact(mask)
        }
        ScreenDomain::Text(spelling) => {
            if file.complete().words != ProjectionCoverage::Complete {
                return DomainMemoAnswer::Unconstrained;
            }
            match file.words() {
                PositionWords::NotProjected => DomainMemoAnswer::Unconstrained,
                PositionWords::Projected(words) => {
                    match file.find(TextBytes::from(spelling.0.as_bytes())) {
                        TextLookup::Found(word_id) => DomainMemoAnswer::exact(
                            eval.literal_positions.positions_of(word_id, words),
                        ),
                        TextLookup::Missing => DomainMemoAnswer::exact(WitnessBitMask::default()),
                    }
                }
            }
        }
        ScreenDomain::TextMatching { pattern, polarity } => {
            eval_text_matching_domain(program, *pattern, *polarity, file, eval)
        }
        ScreenDomain::Fact { .. } | ScreenDomain::FactMatching { .. } => {
            eval_fact_domain(program, domain, file, eval)
        }
        ScreenDomain::Both { left, right } => eval_both_domain(program, *left, *right, file, eval),
        ScreenDomain::Either { left, right } => {
            eval_either_domain(program, *left, *right, file, eval)
        }
        ScreenDomain::Parents(inner) => {
            eval_neighbors(program, *inner, StepDirection::ToParent, file, eval)
        }
        ScreenDomain::Children(inner) => {
            eval_neighbors(program, *inner, StepDirection::ToChild, file, eval)
        }
    }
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
    let Some(need) = program.as_ref().needs.get(id.0) else {
        return NeedMemoAnswer::MayHold;
    };
    let answer = match need {
        ScreenNeed::Any | ScreenNeed::InvalidPattern(_) => NeedMemoAnswer::MayHold,
        ScreenNeed::Empty => NeedMemoAnswer::Empty,
        ScreenNeed::Some(domain) => match eval_domain(program, *domain, file, eval) {
            DomainMemoAnswer::Nodes { mask, .. } if mask.has_any() == BitHit::Absent => {
                NeedMemoAnswer::Empty
            }
            DomainMemoAnswer::Nodes { .. }
            | DomainMemoAnswer::Unconstrained
            | DomainMemoAnswer::Pending => NeedMemoAnswer::MayHold,
        },
        ScreenNeed::Both { left, right } => {
            if eval_need(program, *left, file, eval) == NeedMemoAnswer::Empty {
                NeedMemoAnswer::Empty
            } else {
                eval_need(program, *right, file, eval)
            }
        }
        ScreenNeed::Either { left, right } => {
            if eval_need(program, *left, file, eval) == NeedMemoAnswer::MayHold {
                NeedMemoAnswer::MayHold
            } else {
                eval_need(program, *right, file, eval)
            }
        }
        ScreenNeed::Terms { kind, terms } => {
            let (short, default_ans) = match kind {
                ConjunctionKind::All => (NeedMemoAnswer::Empty, NeedMemoAnswer::MayHold),
                ConjunctionKind::Any => (NeedMemoAnswer::MayHold, NeedMemoAnswer::Empty),
            };
            let mut result = default_ans;
            for &term in terms {
                if eval_need(program, term, file, eval) == short {
                    result = short;
                    break;
                }
            }
            result
        }
        ScreenNeed::PathMatches { pattern, polarity } => {
            let path: &str = file.path().into();
            match match_bytes_direct(
                program,
                *pattern,
                TextBytes::from(path.as_bytes()),
                *polarity,
            ) {
                PatternMatch::Matches | PatternMatch::Unknown => NeedMemoAnswer::MayHold,
                PatternMatch::Misses => NeedMemoAnswer::Empty,
            }
        }
        ScreenNeed::SyntaxMatches { pattern, polarity } => {
            eval_syntax_matches(program, *pattern, *polarity, file, eval)
        }
        ScreenNeed::RowExists(slot) => match probe_fact_exists(program, *slot, file, eval) {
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
        } => eval_fact_column_need(program, *slot, *column, *pattern, *polarity, file, eval),
    };
    if let Some(entry) = eval.need_answers.get_mut(id.0) {
        *entry = answer;
    }
    answer
}
