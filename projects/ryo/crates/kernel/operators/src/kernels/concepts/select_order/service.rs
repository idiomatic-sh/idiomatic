//! Choose evaluation order for two-source `Select`, `AsOf`, and `OrderedMatch` steps so selective
//! syntax-filtered producers run before unfiltered trees, heavy traversals, or unfilled relations.
use super::interface::SelectOrderServicePort;
use crate::compare::types::Scalar;
use crate::kernels::types::BoundCondition;
use crate::operands::types::{FileDomain, ProbeMark};
use crate::operator_catalog::collections::operators::select::types::SourceBucketHint;
use crate::operator_catalog::concepts::select_execution::schema::{
    Conjuncts, ScoredCandidate, SourcePredicate,
};
use crate::operator_catalog::types::OperatorCall as Call;
use crate::prepare::types::{
    BoundNode, BoundSource, FaultRisk, MultiplicityBlindness, NodeProfile, PreparedProgram,
    ProbeReachability, Producer, RelationDeps, ScanSelectivity, SubgraphWeight, TraversalCost,
};
use crate::steps::schema::NodeAddress;
use crate::steps::types::RelationInput;
use crate::steps::types::SourceOrdinal;
use instrumentation::Instruments;
use rustc_hash::FxHashSet;

/// Whether a join producer reads directly from a raw unfiltered native syntax tree.
#[derive(Clone, Copy, PartialEq, Eq)]
enum TreeProducer {
    /// Producer is a direct `Tree` or `Base(Tree)` scan.
    RawTree,
    /// Producer is another operator or non-tree relation.
    Other,
}

/// Whether a join producer is a plain non-tree provider relation and whether it is already filled.
#[derive(Clone, Copy, PartialEq, Eq)]
enum RelationState {
    /// Producer reads an unfiltered non-tree relation not yet present in `fills`.
    Unfilled,
    /// Producer reads a non-tree relation that is already filled in `fills`.
    Filled,
    /// Producer is a native tree or a derived operator step.
    NotPlainRelation,
}

/// Whether a join condition restricts a single source with an indexable bucket filter.
#[derive(Clone, Copy, PartialEq, Eq)]
enum BucketFilter {
    /// Condition carries a single-source indexable literal or member filter.
    Present,
    /// No single-source indexable bucket filter applies to this source.
    Absent,
}

/// Static profile of producer `ordinal` on `node`.
fn producer_profile(
    program: &PreparedProgram,
    node: &BoundNode,
    ordinal: SourceOrdinal,
) -> NodeProfile {
    match node.producers.get(usize::from(ordinal)) {
        Some(Producer::Node(id)) => program.as_ref().nodes.get(NodeAddress::from(*id).0).map_or(
            NodeProfile {
                heavy_traversal: TraversalCost::Light,
                subgraph_weight: SubgraphWeight(1),
                unfiltered_scan: ScanSelectivity::Selective,
                subgraph_may_fault: FaultRisk::MayFault,
                file_domain: FileDomain::General,
                multiplicity_blind: MultiplicityBlindness::Observing,
                relation_deps: RelationDeps::default(),
                probe_reachable: ProbeReachability::None,
            },
            |up| up.profile,
        ),
        Some(Producer::Relation(_)) => NodeProfile {
            heavy_traversal: TraversalCost::Light,
            subgraph_weight: SubgraphWeight(1),
            unfiltered_scan: ScanSelectivity::Unfiltered,
            subgraph_may_fault: FaultRisk::Clean,
            file_domain: FileDomain::General,
            multiplicity_blind: MultiplicityBlindness::Observing,
            relation_deps: RelationDeps::default(),
            probe_reachable: ProbeReachability::None,
        },
        Some(Producer::Hosted(_)) => NodeProfile {
            heavy_traversal: TraversalCost::Light,
            subgraph_weight: SubgraphWeight(1),
            unfiltered_scan: ScanSelectivity::Selective,
            subgraph_may_fault: FaultRisk::MayFault,
            file_domain: FileDomain::General,
            multiplicity_blind: MultiplicityBlindness::Observing,
            relation_deps: RelationDeps::default(),
            probe_reachable: ProbeReachability::None,
        },
        _ => NodeProfile::default(),
    }
}

/// Whether producer `ordinal` of `node` is a raw unfiltered native tree or `Base(Tree)`.
fn is_tree_producer(
    program: &PreparedProgram,
    node: &BoundNode,
    ordinal: SourceOrdinal,
) -> TreeProducer {
    let idx = usize::from(ordinal);
    let raw = match (node.sources.get(idx), node.producers.get(idx)) {
        (Some(BoundSource::Tree { .. }), Some(Producer::Relation(_))) => true,
        (Some(BoundSource::Node(up_id)), Some(Producer::Node(prod_id))) if up_id == prod_id => {
            program
                .as_ref()
                .nodes
                .get(NodeAddress::from(*up_id).0)
                .is_some_and(|up| {
                    matches!(up.call, Call::Base(_))
                        && matches!(up.sources.as_slice(), [BoundSource::Tree { .. }])
                })
        }
        _ => false,
    };
    if raw {
        TreeProducer::RawTree
    } else {
        TreeProducer::Other
    }
}

/// Check whether `condition` contains a single-source indexable literal/member constraint on `ordinal`.
fn has_bucket_filter(condition: &Scalar, ordinal: SourceOrdinal) -> BucketFilter {
    let Conjuncts(conjuncts) = Conjuncts::from(condition);
    if conjuncts
        .into_iter()
        .any(|conj| Option::<ScoredCandidate>::from(SourcePredicate(conj, ordinal)).is_some())
    {
        BucketFilter::Present
    } else {
        BucketFilter::Absent
    }
}

/// Classify whether producer `ordinal` of `node` is an unfiltered non-tree provider relation and
/// whether it has already been filled in `fills`.
fn relation_state_producer(
    program: &PreparedProgram,
    node: &BoundNode,
    fills: &FxHashSet<RelationInput>,
    ordinal: SourceOrdinal,
) -> RelationState {
    let idx = usize::from(ordinal);
    let relation = match (node.sources.get(idx), node.producers.get(idx)) {
        (Some(BoundSource::Tree { .. }), _) => None,
        (_, Some(Producer::Relation(id))) => Some(*id),
        (Some(BoundSource::Node(up_id)), Some(Producer::Node(prod_id))) if up_id == prod_id => {
            program
                .as_ref()
                .nodes
                .get(NodeAddress::from(*up_id).0)
                .and_then(|up| {
                    if matches!(up.call, Call::Base(_))
                        && !matches!(up.sources.as_slice(), [BoundSource::Tree { .. }])
                        && let [Producer::Relation(id)] = up.producers.as_slice()
                    {
                        Some(*id)
                    } else {
                        None
                    }
                })
        }
        _ => None,
    };
    match relation {
        Some(id) if !fills.contains(&id) => RelationState::Unfilled,
        Some(_) => RelationState::Filled,
        None => RelationState::NotPlainRelation,
    }
}

/// Read the candidate profiles without borrowing the worker table store.
#[derive(Clone)]
pub(super) struct SelectOrderService<I> {
    /// Recorder of the executing worker.
    kit: I,
}

impl<I: Instruments> SelectOrderService<I> {
    /// Use the worker's observer for every ordering decision.
    pub(super) const fn new(kit: I) -> Self {
        Self { kit }
    }
}

impl<I: Instruments> SelectOrderServicePort for SelectOrderService<I> {
    /// Choose the partner source ordinal (0 or 1) for a two-source select.
    fn partner_ordinal(&self, probe: &ProbeMark) -> SourceOrdinal {
        match probe {
            ProbeMark::Probed(id) if usize::from(*id) < 2 => *id,
            ProbeMark::Unmarked | ProbeMark::Filtered(_) | ProbeMark::Probed(_) => 1.into(),
        }
    }

    /// Choose the driving (kept) input ordinal for a two-source select given `partner`.
    fn kept_ordinal(&self, partner: SourceOrdinal) -> SourceOrdinal {
        if usize::from(partner) == 0 {
            1.into()
        } else {
            0.into()
        }
    }

    /// Arrange the two opened select readers in schema order (`[0, 1]`) after partner probing.
    fn order_pair_readers<R>(&self, partner: SourceOrdinal, kept: R, matched: R) -> [R; 2] {
        if usize::from(partner) == 0 {
            [matched, kept]
        } else {
            [kept, matched]
        }
    }

    /// Choose the partner (second-evaluated) ordinal for a two-source `Select`, swapping evaluation
    /// order only when one side strictly dominates the other for short-circuiting or keyed probing:
    /// 1. Unfiltered raw native tree on default-first side vs a selective non-heavy partner;
    /// 2. Unfiltered not-yet-filled provider relation on default-first side vs a selective non-heavy partner;
    /// 3. Heavy graph/axis traversal on default-first side vs a non-heavy, non-unfiltered partner;
    /// 4. Heavy pushable closed partition subgraph on default-first side vs a lighter selective partner.
    fn choose_pair_partner(
        &self,
        program: &PreparedProgram,
        node: &BoundNode,
        fills: &FxHashSet<RelationInput>,
        condition: BoundCondition<'_>,
        probe: &ProbeMark,
    ) -> SourceOrdinal {
        let bucket_for = |side: SourceOrdinal| {
            if let Some(plan) = condition.plan
                && let Some(hint) = plan.source_bucket_hints.get(usize::from(side))
            {
                return match hint {
                    SourceBucketHint::Present => BucketFilter::Present,
                    SourceBucketHint::Absent => BucketFilter::Absent,
                };
            }
            has_bucket_filter(condition.scalar, side)
        };
        let default_partner = self.partner_ordinal(probe);
        let default_first = self.kept_ordinal(default_partner);
        let p_first = producer_profile(program, node, default_first);
        let p_second = producer_profile(program, node, default_partner);
        if p_first.subgraph_may_fault == FaultRisk::MayFault
            || p_second.subgraph_may_fault == FaultRisk::MayFault
        {
            return default_partner;
        }
        let first_relation = relation_state_producer(program, node, fills, default_first);
        let first_unfiltered = (is_tree_producer(program, node, default_first)
            == TreeProducer::RawTree
            || (p_first.unfiltered_scan == ScanSelectivity::Unfiltered
                && first_relation == RelationState::NotPlainRelation))
            && bucket_for(default_first) == BucketFilter::Absent;
        let first_unfilled_rel = first_relation == RelationState::Unfilled;
        let second_is_selective = p_second.heavy_traversal == TraversalCost::Light
            && (p_second.unfiltered_scan == ScanSelectivity::Selective
                || (is_tree_producer(program, node, default_partner) == TreeProducer::RawTree
                    && bucket_for(default_partner) == BucketFilter::Present));
        let first_much_heavier = p_first.probe_reachable == ProbeReachability::HeavyPartition
            && p_first.subgraph_weight.0 >= p_second.subgraph_weight.0.saturating_mul(3).max(48);
        let first_complex_vs_light_selective = p_first.subgraph_weight.0 >= 6
            && p_second.subgraph_weight.0 <= 2
            && p_first.subgraph_weight.0 >= p_second.subgraph_weight.0.saturating_mul(3);
        if (p_first.heavy_traversal == TraversalCost::Heavy
            || first_unfiltered
            || first_unfilled_rel
            || first_much_heavier
            || first_complex_vs_light_selective)
            && second_is_selective
        {
            default_first
        } else {
            default_partner
        }
    }

    fn choose_paired_first(
        &self,
        program: &PreparedProgram,
        node: &BoundNode,
        fills: &FxHashSet<RelationInput>,
    ) -> SourceOrdinal {
        let kit = &self.kit;
        let point = concat!(module_path!(), stringify!(::choose_paired_first)).into();
        let start = kit.enter(point);
        let first: SourceOrdinal = {
            let p0 = producer_profile(program, node, 0.into());
            let p1 = producer_profile(program, node, 1.into());
            if p0.subgraph_may_fault == FaultRisk::MayFault
                || p1.subgraph_may_fault == FaultRisk::MayFault
            {
                0.into()
            } else {
                let first_unfilled_rel = relation_state_producer(program, node, fills, 0.into())
                    == RelationState::Unfilled;
                if (p0.heavy_traversal == TraversalCost::Heavy || first_unfilled_rel)
                    && p1.heavy_traversal == TraversalCost::Light
                    && p1.unfiltered_scan == ScanSelectivity::Selective
                {
                    1.into()
                } else {
                    0.into()
                }
            }
        };
        let outcome = if usize::from(first) == 0 {
            stringify!(Left)
        } else {
            stringify!(Right)
        };
        kit.outcome(point, outcome.into());
        kit.leave(start, &[]);
        first
    }
}
