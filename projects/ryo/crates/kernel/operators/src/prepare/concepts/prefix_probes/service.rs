//! Existential witness probes, `Antijoin`, and `Axis` lowering onto multi-hop [`ChainState`]s.

use crate::compare::types::{Comparator, LiteralWord, Scalar};
use crate::kernels::concepts::recipe::types::BoundOperation;
use crate::operator_catalog::collections::operators::antijoin::item::AntijoinArguments;
use crate::operator_catalog::collections::operators::axis::item::AxisArguments;
use crate::operator_catalog::concepts::arguments::types::{Direction, ProbeMark, RowCondition};
use crate::operator_catalog::concepts::columns::service::borrowed_ordinal;
use crate::operator_catalog::concepts::tokens::types::SourceOrdinal;
use crate::operator_catalog::constants::AXIS_ID;
use crate::operator_catalog::types::OperatorCall;
use crate::prepare::concepts::demands::service::plan_index;
use crate::prepare::concepts::prefix::constants::MAX_PATTERN_REGS;
use crate::prepare::concepts::prefix::schema::{
    ChainLink, ChainState, CompiledExpr, PrefixColMap, RegState,
};
use crate::prepare::concepts::prefix::types::{
    AxisPatternDir, CheckPolarity, ExistentialCheck, NodeCheck, PatternGuard, PrefixCondition,
    PrefixDedup, PrefixMaterializeMode, PrefixOutCol, PrefixPhysicalCol, PrefixReg, ProbeStep,
};
use crate::prepare::concepts::prefix_fields::service::{
    TextBucketSink, build_node_check, collect_chain_text_buckets, field_always, field_is_always,
};
use crate::prepare::concepts::prefix_patterns::service::{
    always_node_check, flip_cmp, merge_opt_rel, merged_rel_option, resolve_input_chain,
    resolve_out_col,
};
use crate::prepare::types::{
    BoundGraph, BoundNode, BoundSource, FaultRisk, Producer, RelationInput, StepScope, TreeForm,
};
use ryo_table::{CellKind, ColumnNumber, Shape};
use ryo_tree::Presence;

/// Universal axis domain resolution pairing optional merged `Elements` relation with its check.
struct UniversalAxisDomain {
    /// Merged `Elements` relation input, if the domain came from `Elements`.
    elements_rel: Option<RelationInput>,
    /// Always-true [`NodeCheck`] for the universal domain.
    check: NodeCheck,
}

/// Resolved axis domain check alongside any RHS text buckets requiring span validation.
struct ResolvedAxisDomain {
    /// Domain admission check.
    check: NodeCheck,
    /// Kind words from RHS text-reading domain nodes.
    text_kinds: Vec<LiteralWord>,
    /// Field words from RHS field-bucketed text-reading domain nodes.
    text_fields: Vec<LiteralWord>,
    /// Whether the RHS domain read unfiltered base text.
    all_spans: Presence,
}

/// Index into `rhs.links` consumed by a linear probe step.
#[derive(Clone, Copy)]
struct ProbeLinkIdx(usize);

/// One linear probe step selected from `cur` inside [`chain_to_existential_check`].
struct LinearProbeStep {
    /// Link index consumed.
    link_idx: ProbeLinkIdx,
    /// Next register reached.
    next_reg: PrefixReg,
    /// Runtime probe step.
    step: ProbeStep,
}

/// Find the next unused outgoing link from `cur` to an unvisited register inside `rhs`.
fn next_linear_probe_step(
    rhs: &ChainState,
    cur: PrefixReg,
    used_links: &[Presence],
    visited: [Presence; MAX_PATTERN_REGS],
) -> Option<LinearProbeStep> {
    for (link_idx, link) in rhs.links.iter().enumerate() {
        if used_links.get(link_idx).copied() != Some(Presence::Absent) {
            continue;
        }
        match link {
            ChainLink::ParentChild { parent, child } if *child == cur => {
                let p_idx = usize::from(parent.0);
                if visited.get(p_idx).copied() == Some(Presence::Absent) {
                    let target = build_node_check(rhs.regs.get(p_idx)?)?;
                    return Some(LinearProbeStep {
                        link_idx: ProbeLinkIdx(link_idx),
                        next_reg: *parent,
                        step: ProbeStep::ToParent {
                            child_field: field_always(),
                            target,
                        },
                    });
                }
            }
            ChainLink::ParentChild { parent, child } if *parent == cur => {
                let c_idx = usize::from(child.0);
                if visited.get(c_idx).copied() == Some(Presence::Absent) {
                    let target = build_node_check(rhs.regs.get(c_idx)?)?;
                    return Some(LinearProbeStep {
                        link_idx: ProbeLinkIdx(link_idx),
                        next_reg: *child,
                        step: ProbeStep::ToChild { target },
                    });
                }
            }
            ChainLink::Axis {
                from,
                related,
                direction,
                domain,
                ..
            } if *from == cur => {
                let r_idx = usize::from(related.0);
                if visited.get(r_idx).copied() == Some(Presence::Absent) {
                    let target = build_node_check(rhs.regs.get(r_idx)?)?;
                    return Some(LinearProbeStep {
                        link_idx: ProbeLinkIdx(link_idx),
                        next_reg: *related,
                        step: ProbeStep::Axis {
                            direction: *direction,
                            domain: domain.clone(),
                            target,
                        },
                    });
                }
            }
            ChainLink::ParentChild { .. } | ChainLink::Axis { .. } => {}
        }
    }
    None
}

/// Convert a linear `rhs` chain rooted at `anchor` into an [`ExistentialCheck`] (`0..=3` hops).
pub(crate) fn chain_to_existential_check(
    rhs: &ChainState,
    anchor: PrefixReg,
    host: PrefixReg,
    polarity: CheckPolarity,
) -> Option<ExistentialCheck> {
    if !rhs.checks.is_empty() || rhs.mode != PrefixMaterializeMode::Direct {
        return None;
    }
    let anchor_idx = usize::from(anchor.0);
    let host_cond = build_node_check(rhs.regs.get(anchor_idx)?)?;
    if rhs.regs.len() == 1 {
        if !rhs.links.is_empty() || !rhs.guards.is_empty() {
            return None;
        }
        return Some(ExistentialCheck {
            host,
            polarity,
            host_cond,
            steps: Box::new([]),
        });
    }

    if rhs.regs.len() == 3
        && let Some(step) = try_build_sibling_probe(rhs, anchor)
    {
        return Some(ExistentialCheck {
            host,
            polarity,
            host_cond,
            steps: Box::new([step]),
        });
    }

    if !rhs.guards.is_empty() {
        return None;
    }
    let mut visited = [Presence::Absent; MAX_PATTERN_REGS];
    *visited.get_mut(anchor_idx)? = Presence::Present;
    let mut visited_count = 1_usize;
    let mut used_links = vec![Presence::Absent; rhs.links.len()];
    let mut cur = anchor;
    let mut steps: Vec<ProbeStep> = Vec::with_capacity(rhs.links.len());

    while visited_count < rhs.regs.len() {
        let next = next_linear_probe_step(rhs, cur, &used_links, visited)?;
        if let Some(slot) = used_links.get_mut(next.link_idx.0) {
            *slot = Presence::Present;
        }
        if let Some(slot) = visited.get_mut(usize::from(next.next_reg.0)) {
            *slot = Presence::Present;
        }
        visited_count += 1;
        steps.push(next.step);
        cur = next.next_reg;
    }

    if used_links.contains(&Presence::Absent) {
        return None;
    }
    Some(ExistentialCheck {
        host,
        polarity,
        host_cond,
        steps: steps.into_boxed_slice(),
    })
}

/// Recognize a 3-register sibling pattern `ParentChild(p, anchor) + ParentChild(p, sib)` with an
/// explicit distinctness or strict ordinal guard (`RegNe` / `<` / `>` / `!=`).
fn try_build_sibling_probe(rhs: &ChainState, anchor: PrefixReg) -> Option<ProbeStep> {
    if rhs.links.len() != 2 {
        return None;
    }
    let (
        ChainLink::ParentChild {
            parent: p1,
            child: c1,
        },
        ChainLink::ParentChild {
            parent: p2,
            child: c2,
        },
    ) = (rhs.links.first()?, rhs.links.get(1)?)
    else {
        return None;
    };
    if p1 != p2 {
        return None;
    }
    let sib = if *c1 == anchor {
        *c2
    } else if *c2 == anchor {
        *c1
    } else {
        return None;
    };
    let parent_check = build_node_check(rhs.regs.get(usize::from(p1.0))?)?;
    if !parent_check.required_kinds.is_empty()
        || parent_check.condition != PrefixCondition::Always
        || field_is_always(&parent_check.field) == Presence::Absent
        || parent_check.must_have_parent == Presence::Present
        || parent_check.reads_base_text == Presence::Present
    {
        return None;
    }
    let mut excludes_self = false;
    let mut ordinal_cmp: Option<Comparator> = None;
    for guard in &rhs.guards {
        match *guard {
            PatternGuard::RegNe(lhs, rhs_reg)
                if (lhs == anchor && rhs_reg == sib) || (lhs == sib && rhs_reg == anchor) =>
            {
                excludes_self = true;
            }
            PatternGuard::OrdinalCmp(lhs, rhs_reg, op) if lhs == sib && rhs_reg == anchor => {
                if ordinal_cmp.is_some() {
                    return None;
                }
                if matches!(
                    op,
                    Comparator::Less | Comparator::Greater | Comparator::NotEqual
                ) {
                    excludes_self = true;
                }
                ordinal_cmp = Some(op);
            }
            PatternGuard::OrdinalCmp(lhs, rhs_reg, op) if lhs == anchor && rhs_reg == sib => {
                if ordinal_cmp.is_some() {
                    return None;
                }
                let flipped = flip_cmp(op);
                if matches!(
                    flipped,
                    Comparator::Less | Comparator::Greater | Comparator::NotEqual
                ) {
                    excludes_self = true;
                }
                ordinal_cmp = Some(flipped);
            }
            PatternGuard::RegNe(..)
            | PatternGuard::OrdinalCmp(..)
            | PatternGuard::OrdinalLit(..) => return None,
        }
    }
    if !excludes_self {
        return None;
    }
    let target = build_node_check(rhs.regs.get(usize::from(sib.0))?)?;
    Some(ProbeStep::ToSibling {
        self_field: field_always(),
        ordinal_cmp,
        target,
    })
}

/// Whether `chain` contains a direct `ParentChild { parent, child }` link.
fn has_parent_child(chain: &ChainState, parent: PrefixReg, child: PrefixReg) -> Presence {
    let found = chain.links.iter().any(|link| {
        matches!(
            link,
            ChainLink::ParentChild { parent: link_p, child: link_c } if *link_p == parent && *link_c == child
        )
    });
    if found {
        Presence::Present
    } else {
        Presence::Absent
    }
}

/// Compile one `Antijoin` step by attaching `right` as an [`ExistentialCheck`] (`NotExists`) on `left`.
pub(crate) fn compile_antijoin(
    graph: &BoundGraph,
    bound: &BoundNode,
    args: &AntijoinArguments,
    chains: &[Option<ChainState>],
    tree_source_fn: fn(RelationInput, &[ColumnNumber], &Shape) -> Option<ChainState>,
) -> Option<ChainState> {
    if args.left_on.len() != args.right_on.len() || args.left_on.is_empty() {
        return None;
    }
    let left_res = resolve_input_chain(
        graph,
        bound,
        SourceOrdinal::from(0_usize),
        chains,
        tree_source_fn,
    )?;
    let right_res = resolve_input_chain(
        graph,
        bound,
        SourceOrdinal::from(1_usize),
        chains,
        tree_source_fn,
    )?;
    let mut left = left_res.chain;
    let right = right_res.chain;
    if left.mode != PrefixMaterializeMode::Direct || right.mode != PrefixMaterializeMode::Direct {
        return None;
    }
    left.elements_rel = merged_rel_option(merge_opt_rel(left.elements_rel, right.elements_rel)?);
    left.edges_rel = merged_rel_option(merge_opt_rel(left.edges_rel, right.edges_rel)?);

    let left_shape = bound.source_shapes.first()?;
    let right_shape = bound.source_shapes.get(1)?;
    let mut id_pairs: Vec<(PrefixReg, PrefixReg)> = Vec::new();
    for (l_name, r_name) in args.left_on.iter().zip(&args.right_on) {
        let Ok(l_ord) =
            crate::operator_catalog::concepts::columns::service::ordinal(left_shape, l_name)
        else {
            return None;
        };
        let Ok(r_ord) =
            crate::operator_catalog::concepts::columns::service::ordinal(right_shape, r_name)
        else {
            return None;
        };
        let Ok(l_idx) = usize::try_from(u32::from(l_ord)) else {
            return None;
        };
        let Ok(r_idx) = usize::try_from(u32::from(r_ord)) else {
            return None;
        };
        let l_col = *left.output_cols.get(l_idx)?;
        let r_col = *right.output_cols.get(r_idx)?;
        match (l_col, r_col) {
            (
                PrefixOutCol::Tree(_, PrefixPhysicalCol::File),
                PrefixOutCol::Tree(_, PrefixPhysicalCol::File),
            ) => {}
            (
                PrefixOutCol::Tree(lr, PrefixPhysicalCol::Id),
                PrefixOutCol::Tree(rr, PrefixPhysicalCol::Id),
            ) => id_pairs.push((lr, rr)),
            _ => return None,
        }
    }
    let (host_reg, rhs_anchor) = match id_pairs.as_slice() {
        [(lr, rr)] => (*lr, *rr),
        [(lp, rp), (lc, rc)]
            if has_parent_child(&left, *lp, *lc) == Presence::Present
                && has_parent_child(&right, *rp, *rc) == Presence::Present =>
        {
            (*lc, *rc)
        }
        [(lc, rc), (lp, rp)]
            if has_parent_child(&left, *lp, *lc) == Presence::Present
                && has_parent_child(&right, *rp, *rc) == Presence::Present =>
        {
            (*lc, *rc)
        }
        _ => return None,
    };
    let check = chain_to_existential_check(&right, rhs_anchor, host_reg, CheckPolarity::NotExists)?;
    if right_res.is_direct == Presence::Absent {
        collect_chain_text_buckets(
            &right,
            &mut TextBucketSink {
                kinds: &mut left.rhs_text_kinds,
                fields: &mut left.rhs_text_fields,
                all_spans: &mut left.rhs_all_spans,
            },
        );
    }
    left.checks.push(check);
    Some(left)
}

/// Map an operator [`Direction`] to a compiled [`AxisPatternDir`].
const fn map_axis_direction(dir: Direction) -> Option<AxisPatternDir> {
    match dir {
        Direction::Parent => Some(AxisPatternDir::Parent),
        Direction::Child => Some(AxisPatternDir::Child),
        Direction::Ancestor => Some(AxisPatternDir::Ancestor),
        Direction::NearestAncestor => Some(AxisPatternDir::NearestAncestor),
        Direction::NextSibling => Some(AxisPatternDir::NextSibling),
        Direction::PreviousSibling => Some(AxisPatternDir::PreviousSibling),
        Direction::Descendant => Some(AxisPatternDir::Descendant),
        Direction::Deep => None,
    }
}

/// Resolve input `1` of an `Axis` node to its native `TreeForm::Edges` [`RelationInput`].
fn resolve_axis_edges_rel(graph: &BoundGraph, bound: &BoundNode) -> Option<RelationInput> {
    match (bound.sources.get(1), bound.producers.get(1)) {
        (
            Some(BoundSource::Tree {
                form: TreeForm::Edges,
                ..
            }),
            Some(Producer::Relation(rel)),
        ) => Some(*rel),
        (Some(BoundSource::Node(id)), Some(Producer::Node(prod))) if id == prod => {
            let up = graph.nodes.get(plan_index(*id).0)?;
            if matches!(up.call, OperatorCall::Base(_))
                && up.fault.is_none()
                && up.lifetime == StepScope::PerFile
                && let (
                    [
                        BoundSource::Tree {
                            form: TreeForm::Edges,
                            ..
                        },
                    ],
                    [Producer::Relation(rel)],
                ) = (up.sources.as_slice(), up.producers.as_slice())
            {
                Some(*rel)
            } else {
                None
            }
        }
        _ => None,
    }
}

/// Check if input `2` of `Axis` is a universal unfiltered tree domain (`Elements.id` or `Edges.child`).
fn resolve_universal_axis_domain(
    graph: &BoundGraph,
    bound: &BoundNode,
    direction: AxisPatternDir,
    edges_rel: RelationInput,
    elements_rel: Option<RelationInput>,
) -> Option<UniversalAxisDomain> {
    let Some(Producer::Node(dom_id)) = bound.producers.get(2) else {
        return None;
    };
    let dom = graph.nodes.get(plan_index(*dom_id).0)?;
    if dom.fault.is_some()
        || dom.lifetime != StepScope::PerFile
        || dom.profile.subgraph_may_fault != FaultRisk::Clean
    {
        return None;
    }
    let OperatorCall::Select(sel) = &dom.call else {
        return None;
    };
    if sel.sources.len() != 1
        || !matches!(sel.condition, RowCondition::Every)
        || !matches!(sel.probe, ProbeMark::Unmarked)
    {
        return None;
    }
    let step = dom.binding.as_deref()?;
    let BoundOperation::Select(selection) = &step.as_ref().data else {
        return None;
    };
    let Ok(id_pos) = borrowed_ordinal(&dom.shape, AXIS_ID) else {
        return None;
    };
    let Ok(id_idx) = usize::try_from(u32::from(id_pos)) else {
        return None;
    };
    let Some(Scalar::Column(src, logical_col, CellKind::Node)) = selection.values.get(id_idx)
    else {
        return None;
    };
    if usize::from(*src) != 0 {
        return None;
    }
    let (form, rel, cols): (TreeForm, RelationInput, &[ColumnNumber]) =
        match (dom.sources.first(), dom.producers.first()) {
            (Some(BoundSource::Tree { form, columns, .. }), Some(Producer::Relation(rel))) => {
                (*form, *rel, columns)
            }
            (Some(BoundSource::Node(up_id)), Some(Producer::Node(prod))) if up_id == prod => {
                let up = graph.nodes.get(plan_index(*up_id).0)?;
                if !matches!(up.call, OperatorCall::Base(_)) || up.fault.is_some() {
                    return None;
                }
                let ([BoundSource::Tree { form, columns, .. }], [Producer::Relation(rel)]) =
                    (up.sources.as_slice(), up.producers.as_slice())
                else {
                    return None;
                };
                (*form, *rel, columns)
            }
            _ => return None,
        };
    let physical = if cols.is_empty() {
        *logical_col
    } else {
        let Ok(col_idx) = usize::try_from(u32::from(*logical_col)) else {
            return None;
        };
        *cols.get(col_idx)?
    };
    match (form, u32::from(physical)) {
        (TreeForm::Edges, 1)
            if rel == edges_rel
                && matches!(
                    direction,
                    AxisPatternDir::Child | AxisPatternDir::Descendant
                ) =>
        {
            Some(UniversalAxisDomain {
                elements_rel,
                check: always_node_check(),
            })
        }
        (TreeForm::Elements, 0) => {
            let merged_elem = merged_rel_option(merge_opt_rel(elements_rel, Some(rel))?);
            Some(UniversalAxisDomain {
                elements_rel: merged_elem,
                check: always_node_check(),
            })
        }
        _ => None,
    }
}

/// Resolve the axis domain check (universal or 1-register filtered chain) and its RHS text buckets.
fn resolve_axis_domain(
    graph: &BoundGraph,
    bound: &BoundNode,
    direction: AxisPatternDir,
    edges_rel: RelationInput,
    elements_rel: &mut Option<RelationInput>,
    chains: &[Option<ChainState>],
    tree_source_fn: fn(RelationInput, &[ColumnNumber], &Shape) -> Option<ChainState>,
) -> Option<ResolvedAxisDomain> {
    if let Some(univ) =
        resolve_universal_axis_domain(graph, bound, direction, edges_rel, *elements_rel)
    {
        *elements_rel = univ.elements_rel;
        return Some(ResolvedAxisDomain {
            check: univ.check,
            text_kinds: Vec::new(),
            text_fields: Vec::new(),
            all_spans: Presence::Absent,
        });
    }
    let dom_res = resolve_input_chain(
        graph,
        bound,
        SourceOrdinal::from(2_usize),
        chains,
        tree_source_fn,
    )?;
    let dom = dom_res.chain;
    if dom.mode != PrefixMaterializeMode::Direct
        || dom.regs.len() != 1
        || !dom.links.is_empty()
        || !dom.guards.is_empty()
        || !dom.checks.is_empty()
    {
        return None;
    }
    let dom_shape = bound.source_shapes.get(2)?;
    let Ok(dom_id_ord) = borrowed_ordinal(dom_shape, AXIS_ID) else {
        return None;
    };
    let Ok(dom_id_idx) = usize::try_from(u32::from(dom_id_ord)) else {
        return None;
    };
    if !matches!(
        dom.output_cols.get(dom_id_idx),
        Some(PrefixOutCol::Tree(PrefixReg(0), PrefixPhysicalCol::Id))
    ) {
        return None;
    }
    *elements_rel = merged_rel_option(merge_opt_rel(*elements_rel, dom.elements_rel)?);
    let check = build_node_check(dom.regs.first()?)?;
    let mut text_kinds = Vec::new();
    let mut text_fields = Vec::new();
    let mut all_spans = Presence::Absent;
    if dom_res.is_direct == Presence::Absent {
        collect_chain_text_buckets(
            &dom,
            &mut TextBucketSink {
                kinds: &mut text_kinds,
                fields: &mut text_fields,
                all_spans: &mut all_spans,
            },
        );
    }
    Some(ResolvedAxisDomain {
        check,
        text_kinds,
        text_fields,
        all_spans,
    })
}

/// Compile one `Axis` step on top of a [`ChainState`] and native `Edges` + domain check.
pub(crate) fn compile_axis(
    graph: &BoundGraph,
    bound: &BoundNode,
    args: &AxisArguments,
    chains: &[Option<ChainState>],
    tree_source_fn: fn(RelationInput, &[ColumnNumber], &Shape) -> Option<ChainState>,
) -> Option<ChainState> {
    let direction = map_axis_direction(args.direction)?;
    let source_input = resolve_input_chain(
        graph,
        bound,
        SourceOrdinal::from(0_usize),
        chains,
        tree_source_fn,
    )?;
    let mut from = source_input.chain;
    if from.mode != PrefixMaterializeMode::Direct
        || from.dedup == PrefixDedup::Distinct
        || from.regs.len() >= MAX_PATTERN_REGS
    {
        return None;
    }
    let edges_rel = resolve_axis_edges_rel(graph, bound)?;
    from.edges_rel = merged_rel_option(merge_opt_rel(from.edges_rel, Some(edges_rel))?);

    let from_shape = bound.source_shapes.first()?;
    let Ok(id_ord) = borrowed_ordinal(from_shape, AXIS_ID) else {
        return None;
    };
    let Ok(id_idx) = usize::try_from(u32::from(id_ord)) else {
        return None;
    };
    let Some(&PrefixOutCol::Tree(origin_reg, PrefixPhysicalCol::Id)) = from.output_cols.get(id_idx)
    else {
        return None;
    };

    let domain = resolve_axis_domain(
        graph,
        bound,
        direction,
        edges_rel,
        &mut from.elements_rel,
        chains,
        tree_source_fn,
    )?;

    let Ok(rel_idx) = u8::try_from(from.regs.len()) else {
        return None;
    };
    let related = PrefixReg(rel_idx);
    from.regs.push(RegState {
        expr: CompiledExpr::True,
        field: field_always(),
        must_have_parent: Presence::Absent,
        reads_base_text: Presence::Absent,
        unfiltered_text_source: Presence::Absent,
    });
    from.links.push(ChainLink::Axis {
        from: origin_reg,
        related,
        direction,
        domain: domain.check,
        exists: args.exists,
    });
    from.rhs_text_kinds.extend(domain.text_kinds);
    from.rhs_text_fields.extend(domain.text_fields);
    if domain.all_spans == Presence::Present {
        from.rhs_all_spans = Presence::Present;
    }
    let mut output_cols = from.output_cols.to_vec();
    output_cols.push(PrefixOutCol::Tree(related, PrefixPhysicalCol::Id));
    from.output_cols = output_cols.into_boxed_slice();
    Some(from)
}

/// Try to lower a cross-source sibling semijoin (`kept.parent == probed.parent` with an ordinal
/// or distinctness comparison between `kept.child` and `probed.child`) into a `ToSibling` check.
pub(crate) fn try_probed_sibling_check(
    kept: &ChainState,
    probed: &ChainState,
    host_parent: PrefixReg,
    probed_parent: PrefixReg,
    cross_conjuncts: &[&Scalar],
    kept_map: PrefixColMap<'_>,
    probed_map: PrefixColMap<'_>,
) -> Option<ExistentialCheck> {
    if probed.regs.len() != 2
        || probed.links.len() != 1
        || !probed.guards.is_empty()
        || !probed.checks.is_empty()
    {
        return None;
    }
    let Some(&ChainLink::ParentChild {
        parent: pp,
        child: pc,
    }) = probed.links.first()
    else {
        return None;
    };
    if pp != probed_parent {
        return None;
    }
    let parent_check = build_node_check(probed.regs.get(usize::from(pp.0))?)?;
    if !parent_check.required_kinds.is_empty()
        || parent_check.condition != PrefixCondition::Always
        || field_is_always(&parent_check.field) == Presence::Absent
        || parent_check.must_have_parent == Presence::Present
        || parent_check.reads_base_text == Presence::Present
    {
        return None;
    }
    let mut kept_child: Option<PrefixReg> = None;
    let mut excludes_self = false;
    let mut ordinal_cmp: Option<Comparator> = None;
    for &conjunct in cross_conjuncts {
        let Scalar::Compare(op, l_expr, r_expr) = conjunct else {
            return None;
        };
        let (k_col, p_col, norm_op) = if let (Some(kc), Some(pr)) = (
            resolve_out_col(l_expr, kept_map),
            resolve_out_col(r_expr, probed_map),
        ) {
            (kc, pr, flip_cmp(*op))
        } else if let (Some(pr), Some(kc)) = (
            resolve_out_col(l_expr, probed_map),
            resolve_out_col(r_expr, kept_map),
        ) {
            (kc, pr, *op)
        } else {
            return None;
        };
        match (k_col, p_col, norm_op) {
            (
                PrefixOutCol::Tree(kr, PrefixPhysicalCol::Id),
                PrefixOutCol::Tree(pr, PrefixPhysicalCol::Id),
                Comparator::NotEqual,
            ) if pr == pc => {
                if kept_child.is_some_and(|prev| prev != kr) {
                    return None;
                }
                kept_child = Some(kr);
                excludes_self = true;
            }
            (
                PrefixOutCol::Tree(kr, PrefixPhysicalCol::Ordinal),
                PrefixOutCol::Tree(pr, PrefixPhysicalCol::Ordinal),
                cmp_op,
            ) if pr == pc => {
                if kept_child.is_some_and(|prev| prev != kr) || ordinal_cmp.is_some() {
                    return None;
                }
                kept_child = Some(kr);
                if matches!(
                    cmp_op,
                    Comparator::Less | Comparator::Greater | Comparator::NotEqual
                ) {
                    excludes_self = true;
                }
                ordinal_cmp = Some(cmp_op);
            }
            _ => return None,
        }
    }
    let kc = kept_child?;
    if !excludes_self || has_parent_child(kept, host_parent, kc) == Presence::Absent {
        return None;
    }
    let target = build_node_check(probed.regs.get(usize::from(pc.0))?)?;
    Some(ExistentialCheck {
        host: kc,
        polarity: CheckPolarity::Exists,
        host_cond: always_node_check(),
        steps: Box::new([ProbeStep::ToSibling {
            self_field: field_always(),
            ordinal_cmp,
            target,
        }]),
    })
}
