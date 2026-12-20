//! Snapshot and validated restore for [`PreparedProgram`] with deduplicated shared pools.
use super::interface::SnapshotServicePort;
use super::types::{
    EmissionModeSnapshot, PartitionSubgraphSnapshot, PreparedRestoreFault, PreparedSnapshot,
    RuleDemandSnapshot,
};
use crate::compare::types::LiteralWord;
use crate::prepare::concepts::prefix_snapshot::interface::PrefixSnapshotServicePort;
use crate::prepare::concepts::step_snapshot::interface::StepSnapshotServicePort;
use crate::prepare::concepts::step_snapshot::types::PoolEncoder;
use crate::prepare::concepts::step_snapshot::types::RestoredPools;
use crate::prepare::types::{
    BoundGraph, BoundNode, EmissionMode, PartitionTarget, PreparedProgram, PreparingGraph,
    StaticPartitionEntry,
};
use crate::steps::types::PlanNodeId;
use instrumentation::Instruments;
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_table::table::types::Count;

use crate::compare::types::Membership;
use crate::operands::types::FileDomain;
use crate::prepare::types::{
    FaultRisk, MultiplicityBlindness, NodeProfile, ProbeReachability, RelationDeps, RelationMask,
    RelationOverflow, ScanSelectivity, SubgraphWeight, TraversalCost,
};
use crate::snapshot::types::BoundNodeSnapshots;
use crate::snapshot::types::{
    FaultRiskSnapshot, FileDomainSnapshot, MembershipSnapshot, MultiplicityBlindnessSnapshot,
    NodeProfileSnapshot, ProbeReachabilitySnapshot, RelationDepsMask, RelationOverflowSnapshot,
    ScanSelectivitySnapshot, SnapshotNodeProfile, SubgraphWeightValue, TraversalCostSnapshot,
};
/// Extracts prepared graphs and their pooled values for persistence.
#[derive(Clone, Debug)]
pub(super) struct SnapshotService<S, P, I> {
    /// Node and pool conversion.
    steps: S,
    /// Prefix conversion.
    prefixes: P,
    /// Recorder shared by both directions.
    instruments: I,
}
impl<S, P, I: Instruments> SnapshotService<S, P, I> {
    /// Bind conversion services once.
    #[must_use = "use the prepared graph service"]
    pub(super) const fn new(steps: S, prefixes: P, instruments: I) -> Self {
        Self {
            steps,
            prefixes,
            instruments,
        }
    }
}
impl<S: StepSnapshotServicePort, P: PrefixSnapshotServicePort, I: Instruments> SnapshotServicePort
    for SnapshotService<S, P, I>
{
    fn snapshot_prepared(&self, program: &PreparedProgram) -> PreparedSnapshot {
        self.instruments.measure(
            concat!(module_path!(), stringify!(::snapshot_prepared)).into(),
            || {
                let graph = program.as_ref();
                let mut pools = PoolEncoder::default();
                let nodes = self.steps.snapshot_nodes(&graph.nodes, &mut pools);
                let mut rule_demands: Vec<_> = graph
                    .rule_demands
                    .iter()
                    .map(|(&rule, list)| RuleDemandSnapshot {
                        rule,
                        demands: list.clone(),
                    })
                    .collect();
                rule_demands.sort_unstable_by_key(|entry| entry.rule);

                let mut partition_subgraphs: Vec<_> = graph
                    .partition_subgraphs
                    .iter()
                    .map(|(target, entry)| PartitionSubgraphSnapshot {
                        target_node: target.node,
                        target_column: target.column,
                        entry_id: entry.entry_id,
                        keyed_source: entry.keyed_source,
                        keyed_col: entry.keyed_col,
                        external_nodes: entry.external_nodes.to_vec(),
                        subgraph_nodes: entry.subgraph_nodes.to_vec(),
                    })
                    .collect();
                partition_subgraphs
                    .sort_unstable_by_key(|entry| (entry.target_node, entry.target_column));

                let prefix = self.prefixes.snapshot_prefix(&graph.prefix, &mut pools);

                PreparedSnapshot {
                    shapes: pools.shapes,
                    regexes: pools.regexes,
                    globs: pools.globs,
                    calls: pools.calls,
                    symbol_sets: pools.symbol_sets,
                    nodes: nodes.0,
                    demands: graph.demands.clone(),
                    rule_demands,
                    refused: graph.refused.clone(),
                    emission: match graph.emission {
                        EmissionMode::AdHoc => EmissionModeSnapshot::AdHoc,
                        EmissionMode::Declared => EmissionModeSnapshot::Declared,
                    },
                    partition_subgraphs,
                    prefix,
                }
            },
        )
    }
    /// Reconstruct a validated [`PreparedProgram`] from a [`PreparedSnapshot`], compiling each
    /// deduplicated regex and glob set once and bounds-checking every index.
    ///
    /// # Errors
    ///
    /// Returns [`PreparedRestoreFault`] when any pool index, node ordinal, regex/glob pattern, finite
    /// numeric bit pattern, or syntax prefix reference is invalid.
    fn restore_prepared(
        &self,
        snapshot: PreparedSnapshot,
    ) -> Result<PreparedProgram, PreparedRestoreFault> {
        self.instruments.measure_result(
            concat!(module_path!(), stringify!(::restore_prepared)).into(),
            || {
                let regexes = snapshot
                    .regexes
                    .iter()
                    .map(|pat| self.steps.compile_regex(pat))
                    .collect::<Result<Vec<_>, _>>()?;
                let globs = snapshot
                    .globs
                    .into_iter()
                    .map(|entry| self.steps.compile_glob_entry(entry))
                    .collect::<Result<Vec<_>, _>>()?;
                let symbol_sets = snapshot
                    .symbol_sets
                    .into_iter()
                    .map(|words| {
                        words
                            .0
                            .into_iter()
                            .map(|word| LiteralWord(word.0))
                            .collect()
                    })
                    .collect::<Vec<_>>();
                let node_count = Count::from(snapshot.nodes.len());
                let pools = RestoredPools {
                    shapes: snapshot.shapes,
                    regexes,
                    globs,
                    calls: snapshot.calls,
                    symbol_sets,
                    node_count,
                };

                let nodes = self
                    .steps
                    .restore_nodes(BoundNodeSnapshots(snapshot.nodes), &pools)?;
                let mut rule_demands =
                    FxHashMap::with_capacity_and_hasher(snapshot.rule_demands.len(), FxBuildHasher);
                for entry in snapshot.rule_demands {
                    if rule_demands.insert(entry.rule, entry.demands).is_some() {
                        return Err(PreparedRestoreFault::DuplicateRuleDemand);
                    }
                }

                let partition_subgraphs =
                    restore_partition_subgraphs(snapshot.partition_subgraphs, &nodes.0)?;

                let prefix = self.prefixes.restore_prefix(
                    snapshot.prefix,
                    &pools.regexes,
                    &pools.globs,
                    &nodes.0,
                )?;

                let graph = BoundGraph {
                    nodes: nodes.0,
                    demands: snapshot.demands,
                    rule_demands,
                    refused: snapshot.refused,
                    emission: match snapshot.emission {
                        EmissionModeSnapshot::AdHoc => EmissionMode::AdHoc,
                        EmissionModeSnapshot::Declared => EmissionMode::Declared,
                    },
                    partition_subgraphs,
                    prefix,
                    compile_scope: None,
                };
                let mut program = PreparedProgram::default();
                *PreparingGraph::from(&mut program).0 = graph;
                Ok(program)
            },
        )
    }
}
/// Validate and rebuild the `partition_subgraphs` map from its snapshot entries.
fn restore_partition_subgraphs(
    entries: Vec<PartitionSubgraphSnapshot>,
    nodes: &[BoundNode],
) -> Result<FxHashMap<PartitionTarget, StaticPartitionEntry>, PreparedRestoreFault> {
    let lookup = |id: PlanNodeId| {
        let index = usize::try_from(u32::from(id))
            .map_err(|_err| PreparedRestoreFault::InvalidNodeIndex)?;
        nodes
            .get(index)
            .ok_or(PreparedRestoreFault::InvalidNodeIndex)
    };
    let check_node = |id| lookup(id).map(|_| id);
    let mut map = FxHashMap::with_capacity_and_hasher(entries.len(), FxBuildHasher);
    for entry in entries {
        let target_node = entry.target_node;
        let entry_id = entry.entry_id;
        let target = lookup(target_node)?;
        let boundary = lookup(entry_id)?;
        let ordinal = usize::from(entry.keyed_source);
        let source = boundary
            .source_shapes
            .get(ordinal)
            .ok_or(PreparedRestoreFault::InvalidPartitionKey)?;
        if ordinal >= boundary.sources.len()
            || usize::try_from(u32::from(entry.keyed_col))
                .map_or(true, |col| col >= source.as_ref().len())
            || usize::try_from(u32::from(entry.target_column))
                .map_or(true, |col| col >= target.shape.as_ref().len())
        {
            return Err(PreparedRestoreFault::InvalidPartitionKey);
        }
        let external_nodes = entry
            .external_nodes
            .into_iter()
            .map(check_node)
            .collect::<Result<Vec<_>, _>>()?;
        let subgraph_nodes = entry
            .subgraph_nodes
            .into_iter()
            .map(check_node)
            .collect::<Result<Vec<_>, _>>()?;
        let inserted = map.insert(
            PartitionTarget {
                node: target_node,
                column: entry.target_column,
            },
            StaticPartitionEntry {
                entry_id,
                keyed_source: entry.keyed_source,
                keyed_col: entry.keyed_col,
                external_nodes: external_nodes.into_boxed_slice(),
                subgraph_nodes: subgraph_nodes.into_boxed_slice(),
            },
        );
        if inserted.is_some() {
            return Err(PreparedRestoreFault::DuplicatePartitionTarget);
        }
    }
    Ok(map)
}

impl From<NodeProfileSnapshot> for NodeProfile {
    fn from(profile: NodeProfileSnapshot) -> Self {
        NodeProfile {
            heavy_traversal: match profile.heavy_traversal {
                TraversalCostSnapshot::Light => TraversalCost::Light,
                TraversalCostSnapshot::Heavy => TraversalCost::Heavy,
            },
            subgraph_weight: SubgraphWeight(profile.subgraph_weight.0),
            unfiltered_scan: match profile.unfiltered_scan {
                ScanSelectivitySnapshot::Selective => ScanSelectivity::Selective,
                ScanSelectivitySnapshot::Unfiltered => ScanSelectivity::Unfiltered,
            },
            subgraph_may_fault: match profile.subgraph_may_fault {
                FaultRiskSnapshot::Clean => FaultRisk::Clean,
                FaultRiskSnapshot::MayFault => FaultRisk::MayFault,
            },
            file_domain: match profile.file_domain {
                FileDomainSnapshot::General => FileDomain::General,
                FileDomainSnapshot::SingleFileClean => FileDomain::SingleFileClean,
            },
            multiplicity_blind: match profile.multiplicity_blind {
                MultiplicityBlindnessSnapshot::Observing => MultiplicityBlindness::Observing,
                MultiplicityBlindnessSnapshot::BlindDirectDedup => {
                    MultiplicityBlindness::BlindDirectDedup
                }
                MultiplicityBlindnessSnapshot::Blind => MultiplicityBlindness::Blind,
            },
            relation_deps: RelationDeps {
                mask: RelationMask(profile.relation_deps_mask.0),
                overflow: match profile.relation_deps_overflow {
                    RelationOverflowSnapshot::Bounded => RelationOverflow::Bounded,
                    RelationOverflowSnapshot::Overflow => RelationOverflow::Overflow,
                },
            },
            probe_reachable: match profile.probe_reachable {
                ProbeReachabilitySnapshot::None => ProbeReachability::None,
                ProbeReachabilitySnapshot::HeavyPartition => ProbeReachability::HeavyPartition,
            },
        }
    }
}

impl From<NodeProfile> for SnapshotNodeProfile {
    fn from(profile: NodeProfile) -> Self {
        Self(NodeProfileSnapshot {
            heavy_traversal: match profile.heavy_traversal {
                TraversalCost::Light => TraversalCostSnapshot::Light,
                TraversalCost::Heavy => TraversalCostSnapshot::Heavy,
            },
            subgraph_weight: SubgraphWeightValue(profile.subgraph_weight.0),
            unfiltered_scan: match profile.unfiltered_scan {
                ScanSelectivity::Selective => ScanSelectivitySnapshot::Selective,
                ScanSelectivity::Unfiltered => ScanSelectivitySnapshot::Unfiltered,
            },
            subgraph_may_fault: match profile.subgraph_may_fault {
                FaultRisk::Clean => FaultRiskSnapshot::Clean,
                FaultRisk::MayFault => FaultRiskSnapshot::MayFault,
            },
            file_domain: match profile.file_domain {
                FileDomain::General => FileDomainSnapshot::General,
                FileDomain::SingleFileClean => FileDomainSnapshot::SingleFileClean,
            },
            multiplicity_blind: match profile.multiplicity_blind {
                MultiplicityBlindness::Observing => MultiplicityBlindnessSnapshot::Observing,
                MultiplicityBlindness::BlindDirectDedup => {
                    MultiplicityBlindnessSnapshot::BlindDirectDedup
                }
                MultiplicityBlindness::Blind => MultiplicityBlindnessSnapshot::Blind,
            },
            relation_deps_mask: RelationDepsMask(profile.relation_deps.mask.0),
            relation_deps_overflow: match profile.relation_deps.overflow {
                RelationOverflow::Bounded => RelationOverflowSnapshot::Bounded,
                RelationOverflow::Overflow => RelationOverflowSnapshot::Overflow,
            },
            probe_reachable: match profile.probe_reachable {
                ProbeReachability::None => ProbeReachabilitySnapshot::None,
                ProbeReachability::HeavyPartition => ProbeReachabilitySnapshot::HeavyPartition,
            },
        })
    }
}

impl From<MembershipSnapshot> for Membership {
    fn from(mode: MembershipSnapshot) -> Self {
        match mode {
            MembershipSnapshot::Inside => Membership::Inside,
            MembershipSnapshot::Outside => Membership::Outside,
            MembershipSnapshot::OutsidePresent => Membership::OutsidePresent,
        }
    }
}

impl From<Membership> for MembershipSnapshot {
    fn from(mode: Membership) -> Self {
        match mode {
            Membership::Inside => MembershipSnapshot::Inside,
            Membership::Outside => MembershipSnapshot::Outside,
            Membership::OutsidePresent => MembershipSnapshot::OutsidePresent,
        }
    }
}
