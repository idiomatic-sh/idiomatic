//! Existential witness probes, `Antijoin`, and `Axis` lowering onto multi-hop [`ChainState`]s.
use super::interface::PrefixProbesServicePort;
use super::schema::{
    LinearProbeStep, ProbeLinkIdx, ResolvedAxisDomain, SiblingPredicates, SiblingSide,
    UniversalAxisDomain,
};
use crate::compare::types::{Comparator, Scalar};
use crate::kernels::concepts::recipe::types::BoundOperation;
use crate::operands::types::{Direction, ProbeMark, RowCondition};
use crate::operator_catalog::concepts::columns::service as columns;
use crate::operator_catalog::constants::AXIS_ID;
use crate::operator_catalog::types::{AntijoinArguments, AxisArguments, OperatorCall};
use crate::prepare::concepts::demands::service as demands;
use crate::prepare::concepts::prefix::constants::MAX_PATTERN_REGS;
use crate::prepare::concepts::prefix::schema::{
    ChainLink, ChainState, Chains, CompiledExpr, RegState,
};
use crate::prepare::concepts::prefix::types::{
    AntijoinRegPair, AxisPatternDir, CheckPolarity, ExistentialCheck, Lowering, PatternGuard,
    PrefixCondition, PrefixDedup, PrefixMaterializeMode, PrefixOutCol, PrefixPhysicalCol,
    PrefixReg, ProbeStep,
};
use crate::prepare::concepts::prefix::types::{FieldCondition, FieldConstraint, NodeCheck};
use crate::prepare::concepts::prefix_fields::service as prefix_fields;
use crate::prepare::concepts::prefix_fields::service::TextBucketSink;
use crate::prepare::concepts::prefix_patterns::service as prefix_patterns;
use crate::prepare::types::{
    BoundGraph, BoundNode, BoundSource, FaultRisk, Producer, StepScope, TreeForm,
};
use crate::steps::types::RelationInput;
use instrumentation::Instruments;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::CellKind;
use ryo_tree::tree_read::types::Presence;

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
                    let target = prefix_fields::build_node_check(rhs.regs.get(p_idx)?)?;
                    return Some(LinearProbeStep {
                        link_idx: ProbeLinkIdx(link_idx),
                        next_reg: *parent,
                        step: ProbeStep::ToParent {
                            child_field: FieldCondition::default(),
                            target,
                        },
                    });
                }
            }
            ChainLink::ParentChild { parent, child } if *parent == cur => {
                let c_idx = usize::from(child.0);
                if visited.get(c_idx).copied() == Some(Presence::Absent) {
                    let target = prefix_fields::build_node_check(rhs.regs.get(c_idx)?)?;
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
                    let target = prefix_fields::build_node_check(rhs.regs.get(r_idx)?)?;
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
    let parent_check = prefix_fields::build_node_check(rhs.regs.get(usize::from(p1.0))?)?;
    if !parent_check.required_kinds.is_empty()
        || parent_check.condition != PrefixCondition::Always
        || FieldConstraint::from(&parent_check.field) != FieldConstraint::Always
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
            PatternGuard::OrdinalCmp(lhs, rhs_reg, op)
                if (lhs == sib && rhs_reg == anchor) || (lhs == anchor && rhs_reg == sib) =>
            {
                if ordinal_cmp.is_some() {
                    return None;
                }
                let norm = if lhs == sib {
                    op
                } else {
                    prefix_patterns::flip_cmp(op)
                };
                if matches!(
                    norm,
                    Comparator::Less | Comparator::Greater | Comparator::NotEqual
                ) {
                    excludes_self = true;
                }
                ordinal_cmp = Some(norm);
            }
            PatternGuard::RegNe(..)
            | PatternGuard::OrdinalCmp(..)
            | PatternGuard::OrdinalLit(..)
            | PatternGuard::ChildCountLit(..) => return None,
        }
    }
    if !excludes_self {
        return None;
    }
    let target = prefix_fields::build_node_check(rhs.regs.get(usize::from(sib.0))?)?;
    Some(ProbeStep::ToSibling {
        self_field: FieldCondition::default(),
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
            let up = graph.nodes.get(demands::plan_index(*id).0)?;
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

/// Read the column named by the axis contract from a shape-aligned projection.
fn axis_id<'a, T>(shape: &Shape, values: &'a [T]) -> Option<&'a T> {
    let Ok(ordinal) = columns::borrowed_ordinal(shape, AXIS_ID) else {
        return None;
    };
    let Ok(index) = usize::try_from(u32::from(ordinal)) else {
        return None;
    };
    values.get(index)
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
    let dom = graph.nodes.get(demands::plan_index(*dom_id).0)?;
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
    let Some(Scalar::Column(src, logical_col, CellKind::Node)) =
        axis_id(&dom.shape, &selection.values)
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
                let up = graph.nodes.get(demands::plan_index(*up_id).0)?;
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
                check: NodeCheck::default(),
            })
        }
        (TreeForm::Elements, 0) => {
            let merged_elem = prefix_patterns::merged_rel_option(prefix_patterns::merge_opt_rel(
                elements_rel,
                Some(rel),
            )?);
            Some(UniversalAxisDomain {
                elements_rel: merged_elem,
                check: NodeCheck::default(),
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
    let dom_res = prefix_patterns::resolve_input_chain(graph, bound, 2.into(), chains)?;
    let dom = dom_res.chain;
    if dom.mode != PrefixMaterializeMode::Direct
        || dom.regs.len() != 1
        || !dom.links.is_empty()
        || !dom.guards.is_empty()
        || !dom.checks.is_empty()
        || !dom.child_counts.is_empty()
    {
        return None;
    }
    let dom_shape = bound.source_shapes.get(2)?;
    if !matches!(
        axis_id(dom_shape, &dom.output_cols),
        Some(PrefixOutCol::Tree(PrefixReg(0), PrefixPhysicalCol::Id))
    ) {
        return None;
    }
    *elements_rel = prefix_patterns::merged_rel_option(prefix_patterns::merge_opt_rel(
        *elements_rel,
        dom.elements_rel,
    )?);
    let check = prefix_fields::build_node_check(dom.regs.first()?)?;
    let mut text_kinds = Vec::new();
    let mut text_fields = Vec::new();
    let mut all_spans = Presence::Absent;
    if dom_res.is_direct == Presence::Absent {
        prefix_fields::collect_chain_text_buckets(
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

/// Lower structural constraints into tree traversal checks.
#[derive(Clone)]
pub(super) struct PrefixProbesService<I> {
    /// Recorder selected for this preparation.
    instruments: I,
}

impl<I: Instruments> PrefixProbesService<I> {
    /// Bind the worker dependencies for one compilation.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> PrefixProbesServicePort for PrefixProbesService<I> {
    fn chain_to_existential_check(
        &self,
        rhs: &ChainState,
        anchor: PrefixReg,
        host: PrefixReg,
        polarity: CheckPolarity,
    ) -> Lowering<ExistentialCheck> {
        let result = (|| {
            if !rhs.checks.is_empty()
                || !rhs.child_counts.is_empty()
                || rhs.mode != PrefixMaterializeMode::Direct
            {
                return None;
            }
            let anchor_idx = usize::from(anchor.0);
            let host_cond = prefix_fields::build_node_check(rhs.regs.get(anchor_idx)?)?;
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
            let mut used_links = vec![Presence::Absent; rhs.links.len()];
            let mut cur = anchor;
            let mut steps: Vec<ProbeStep> = Vec::with_capacity(rhs.links.len());

            for _ in 1..rhs.regs.len() {
                let next = next_linear_probe_step(rhs, cur, &used_links, visited)?;
                if let Some(slot) = used_links.get_mut(next.link_idx.0) {
                    *slot = Presence::Present;
                }
                if let Some(slot) = visited.get_mut(usize::from(next.next_reg.0)) {
                    *slot = Presence::Present;
                }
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
        })();
        result.map_or(Lowering::Declined, Lowering::Compiled)
    }
    fn resolve_antijoin_pair(
        &self,
        left: &ChainState,
        right: &ChainState,
        left_shape: &Shape,
        right_shape: &Shape,
        args: &AntijoinArguments,
    ) -> Lowering<AntijoinRegPair> {
        let result = (|| {
            let mut id_pairs: Vec<AntijoinRegPair> = Vec::new();
            for (l_name, r_name) in args.left_on.iter().zip(&args.right_on) {
                let (Ok(l_ord), Ok(r_ord)) = (
                    columns::ordinal(left_shape, l_name),
                    columns::ordinal(right_shape, r_name),
                ) else {
                    return None;
                };
                let (Ok(l_idx), Ok(r_idx)) = (
                    usize::try_from(u32::from(l_ord)),
                    usize::try_from(u32::from(r_ord)),
                ) else {
                    return None;
                };
                match (
                    *left.output_cols.get(l_idx)?,
                    *right.output_cols.get(r_idx)?,
                ) {
                    (
                        PrefixOutCol::Tree(_, PrefixPhysicalCol::File),
                        PrefixOutCol::Tree(_, PrefixPhysicalCol::File),
                    ) => {}
                    (
                        PrefixOutCol::Tree(host, PrefixPhysicalCol::Id),
                        PrefixOutCol::Tree(rhs, PrefixPhysicalCol::Id),
                    ) => id_pairs.push(AntijoinRegPair { host, rhs }),
                    _ => return None,
                }
            }
            match id_pairs.as_slice() {
                [pair] => Some(*pair),
                [parent, child] | [child, parent]
                    if has_parent_child(left, parent.host, child.host) == Presence::Present
                        && has_parent_child(right, parent.rhs, child.rhs) == Presence::Present =>
                {
                    Some(*child)
                }
                _ => None,
            }
        })();
        result.map_or(Lowering::Declined, Lowering::Compiled)
    }
    fn compile_antijoin(
        &self,
        graph: &BoundGraph,
        bound: &BoundNode,
        args: &AntijoinArguments,
        Chains(chains): Chains<'_>,
    ) -> Lowering<ChainState> {
        let result =
            (|| {
                if args.left_on.len() != args.right_on.len() || args.left_on.is_empty() {
                    return None;
                }
                let resolve =
                    |source| prefix_patterns::resolve_input_chain(graph, bound, source, chains);
                let mut left = resolve(0.into())?.chain;
                let right_res = resolve(1.into())?;
                let right = right_res.chain;
                if left.mode != PrefixMaterializeMode::Direct
                    || right.mode != PrefixMaterializeMode::Direct
                {
                    return None;
                }
                left.elements_rel = prefix_patterns::merged_rel_option(
                    prefix_patterns::merge_opt_rel(left.elements_rel, right.elements_rel)?,
                );
                left.edges_rel = prefix_patterns::merged_rel_option(
                    prefix_patterns::merge_opt_rel(left.edges_rel, right.edges_rel)?,
                );
                let pair: AntijoinRegPair = Option::from(self.resolve_antijoin_pair(
                    &left,
                    &right,
                    bound.source_shapes.first()?,
                    bound.source_shapes.get(1)?,
                    args,
                ))?;
                let check = Option::from(self.chain_to_existential_check(
                    &right,
                    pair.rhs,
                    pair.host,
                    CheckPolarity::NotExists,
                ))?;
                if right_res.is_direct == Presence::Absent {
                    prefix_fields::collect_chain_text_buckets(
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
            })();
        result.map_or(Lowering::Declined, Lowering::Compiled)
    }
    fn compile_axis(
        &self,
        graph: &BoundGraph,
        bound: &BoundNode,
        args: &AxisArguments,
        Chains(chains): Chains<'_>,
    ) -> Lowering<ChainState> {
        let result = (|| {
            let direction = map_axis_direction(args.direction)?;
            let mut from =
                prefix_patterns::resolve_input_chain(graph, bound, 0.into(), chains)?.chain;
            if from.mode != PrefixMaterializeMode::Direct
                || from.dedup == PrefixDedup::Distinct
                || from.regs.len() >= MAX_PATTERN_REGS
            {
                return None;
            }
            let edges_rel = resolve_axis_edges_rel(graph, bound)?;
            from.edges_rel = prefix_patterns::merged_rel_option(prefix_patterns::merge_opt_rel(
                from.edges_rel,
                Some(edges_rel),
            )?);

            let from_shape = bound.source_shapes.first()?;
            let Some(&PrefixOutCol::Tree(origin_reg, PrefixPhysicalCol::Id)) =
                axis_id(from_shape, &from.output_cols)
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
            )?;

            let Ok(rel_idx) = u8::try_from(from.regs.len()) else {
                return None;
            };
            let related = PrefixReg(rel_idx);
            from.regs.push(RegState {
                expr: CompiledExpr::True,
                field: FieldCondition::default(),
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
        })();
        result.map_or(Lowering::Declined, Lowering::Compiled)
    }

    fn bind_sibling(
        &self,
        kept: SiblingSide<'_>,
        probed: SiblingSide<'_>,
        cross: SiblingPredicates<'_>,
    ) -> Lowering<ExistentialCheck> {
        let kit = &self.instruments;
        let point = concat!(module_path!(), stringify!(::bind_sibling)).into();
        let start = kit.enter(point);
        let result = try_probed_sibling_check(kept, probed, cross.0);
        let outcome = if result.is_some() {
            stringify!(Bound)
        } else {
            stringify!(Declined)
        };
        kit.outcome(point, outcome.into());
        kit.leave(start, &[]);
        result.map_or(Lowering::Declined, Lowering::Compiled)
    }
}

/// Try to lower a cross-source sibling semijoin (`kept.parent == probed.parent` with an ordinal
/// or distinctness comparison between `kept.child` and `probed.child`) into a `ToSibling` check.
fn try_probed_sibling_check(
    kept: SiblingSide<'_>,
    probed: SiblingSide<'_>,
    cross_conjuncts: &[&Scalar],
) -> Option<ExistentialCheck> {
    if probed.chain.regs.len() != 2
        || probed.chain.links.len() != 1
        || !probed.chain.guards.is_empty()
        || !probed.chain.checks.is_empty()
        || !probed.chain.child_counts.is_empty()
    {
        return None;
    }
    let Some(&ChainLink::ParentChild {
        parent: pp,
        child: pc,
    }) = probed.chain.links.first()
    else {
        return None;
    };
    if pp != probed.parent {
        return None;
    }
    let parent_check = prefix_fields::build_node_check(probed.chain.regs.get(usize::from(pp.0))?)?;
    if !parent_check.required_kinds.is_empty()
        || parent_check.condition != PrefixCondition::Always
        || FieldConstraint::from(&parent_check.field) != FieldConstraint::Always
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
            prefix_patterns::resolve_out_col(l_expr, kept.columns),
            prefix_patterns::resolve_out_col(r_expr, probed.columns),
        ) {
            (kc, pr, prefix_patterns::flip_cmp(*op))
        } else if let (Some(pr), Some(kc)) = (
            prefix_patterns::resolve_out_col(l_expr, probed.columns),
            prefix_patterns::resolve_out_col(r_expr, kept.columns),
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
    if !excludes_self || has_parent_child(kept.chain, kept.parent, kc) == Presence::Absent {
        return None;
    }
    let target = prefix_fields::build_node_check(probed.chain.regs.get(usize::from(pc.0))?)?;
    Some(ExistentialCheck {
        host: kc,
        polarity: CheckPolarity::Exists,
        host_cond: NodeCheck::default(),
        steps: Box::new([ProbeStep::ToSibling {
            self_field: FieldCondition::default(),
            ordinal_cmp,
            target,
        }]),
    })
}
