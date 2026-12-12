//! Snapshot and validated restore for [`PreparedProgram`] with deduplicated shared pools.

use super::types::{
    BoundNodeSnapshot, ConsumersSnapshot, EmissionModeSnapshot, FaultRiskSnapshot,
    FileDomainSnapshot, MultiplicityBlindnessSnapshot, NodeProfileSnapshot, OptionalNodeFault,
    OptionalPreparedStep, PartitionSubgraphSnapshot, PreparedRestoreFault, PreparedSnapshot,
    ProbeReachabilitySnapshot, ProducerSnapshot, RelationOverflowSnapshot, RuleDemandSnapshot,
    ScanSelectivitySnapshot, StopDepsSnapshot, TraversalCostSnapshot,
};
use crate::compare::service::build_symbol_set_literals;
use crate::compare::types::LiteralWord;
use crate::operator_catalog::concepts::arguments::types::FileDomain;
use crate::prepare::concepts::prefix_snapshot::interface::PrefixSnapshots as _;
use crate::prepare::concepts::prefix_snapshot::service::restore_prefix;
use crate::prepare::concepts::step_snapshot::interface::StepSnapshots as _;
use crate::prepare::concepts::step_snapshot::service::{
    RestoredPools, check_pool_node, check_prior_node, compile_glob_entry, lookup_call,
    lookup_shape, restore_step,
};
use crate::prepare::concepts::step_snapshot::types::PoolEncoder;
use crate::prepare::types::{
    BoundGraph, BoundNode, BoundSource, Consumers, EmissionMode, FaultRisk, MultiplicityBlindness,
    NodeProfile, PartitionTarget, PlanNodeId, PreparedProgram, ProbeReachability, Producer,
    RelationDeps, RelationMask, RelationOverflow, ScanSelectivity, StaticPartitionEntry, StopDeps,
    StopFlags, SubgraphWeight, TraversalCost,
};
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_table::Count;

/// Restore a [`NodeProfileSnapshot`] into [`NodeProfile`].
const fn restore_profile(profile: NodeProfileSnapshot) -> NodeProfile {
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

/// Validate and restore [`StopDeps`] ensuring every dependency strictly precedes `own`.
fn restore_stop_deps(
    own: PlanNodeId,
    deps: StopDepsSnapshot,
    pools: &RestoredPools,
) -> Result<StopDeps, PreparedRestoreFault> {
    match deps {
        StopDepsSnapshot::None => Ok(StopDeps::None),
        StopDepsSnapshot::One(id) => Ok(StopDeps::One(check_prior_node(pools, own, id)?)),
        StopDepsSnapshot::AnyTwo(left, right) => Ok(StopDeps::AnyTwo(
            check_prior_node(pools, own, left)?,
            check_prior_node(pools, own, right)?,
        )),
        StopDepsSnapshot::AnyMany(ids) => {
            let checked = ids
                .into_iter()
                .map(|id| check_prior_node(pools, own, id))
                .collect::<Result<Vec<_>, _>>()?;
            Ok(StopDeps::AnyMany(checked.into_boxed_slice()))
        }
        StopDepsSnapshot::AllOf(ids) => {
            let checked = ids
                .into_iter()
                .map(|id| check_prior_node(pools, own, id))
                .collect::<Result<Vec<_>, _>>()?;
            Ok(StopDeps::AllOf(checked.into_boxed_slice()))
        }
    }
}

/// Restore and validate a [`BoundNodeSnapshot`] at topological index `own` using `pools`.
fn restore_node(
    own: PlanNodeId,
    node: BoundNodeSnapshot,
    pools: &RestoredPools,
) -> Result<BoundNode, PreparedRestoreFault> {
    let call = lookup_call(pools, node.call_id)?;
    let shape = lookup_shape(pools, node.shape_id)?;
    if node.node_sources.len() != node.node_producers.len() {
        return Err(PreparedRestoreFault::InvalidNodeIndex);
    }
    if matches!(node.node_fault, OptionalNodeFault::Absent)
        && node.input_shapes.len() != node.node_sources.len()
    {
        return Err(PreparedRestoreFault::InvalidNodeIndex);
    }
    let inputs = node
        .node_inputs
        .into_iter()
        .map(|id| check_prior_node(pools, own, id))
        .collect::<Result<Vec<_>, _>>()?;
    let mut source_nodes = Vec::with_capacity(inputs.len());
    for source in &node.node_sources {
        if let BoundSource::Node(id) = source {
            source_nodes.push(check_prior_node(pools, own, *id)?);
        }
    }
    if source_nodes != inputs {
        return Err(PreparedRestoreFault::InvalidNodeIndex);
    }
    let producers = node
        .node_producers
        .into_iter()
        .zip(node.node_sources.iter())
        .map(|(prod, src)| match (prod, src) {
            (ProducerSnapshot::Node(id), BoundSource::Node(src_id)) if id == *src_id => {
                Ok(Producer::Node(check_prior_node(pools, own, id)?))
            }
            (ProducerSnapshot::Node(_), _) | (_, BoundSource::Node(_)) => {
                Err(PreparedRestoreFault::InvalidNodeIndex)
            }
            (ProducerSnapshot::Relation(rel), _) => Ok(Producer::Relation(rel)),
            (ProducerSnapshot::Frontier(place), _) => Ok(Producer::Frontier(place)),
            (ProducerSnapshot::Hosted(host), _) => Ok(Producer::Hosted(host)),
            (ProducerSnapshot::Supplied(idx), _) => Ok(Producer::Supplied(idx)),
            (ProducerSnapshot::Observation(obs), _) => Ok(Producer::Observation(obs)),
        })
        .collect::<Result<Vec<_>, _>>()?;
    let source_shapes = node
        .input_shapes
        .into_iter()
        .map(|id| lookup_shape(pools, id))
        .collect::<Result<Vec<_>, _>>()?;
    let binding = match node.step_binding {
        OptionalPreparedStep::Absent => None,
        OptionalPreparedStep::Step(step) => Some(restore_step(step, pools)?),
    };
    let fault = match node.node_fault {
        OptionalNodeFault::Absent => None,
        OptionalNodeFault::Fault(err) => Some(err),
    };
    let stop_deps = restore_stop_deps(own, node.node_stop_deps, pools)?;
    Ok(BoundNode {
        call,
        shape,
        inputs,
        sources: node.node_sources,
        scope: node.subject_scope,
        summary: node.step_summary,
        consumers: match node.consumer_class {
            ConsumersSnapshot::Unused => Consumers::Unused,
            ConsumersSnapshot::Single => Consumers::Single,
            ConsumersSnapshot::Shared => Consumers::Shared,
        },
        consumer_count: node.consumers_total,
        producers,
        source_shapes,
        binding,
        fault,
        lifetime: node.step_lifetime,
        profile: restore_profile(node.node_profile),
        stop_flags: StopFlags(node.node_stop_flags.0),
        stop_deps,
    })
}

/// Extracts prepared graphs and their pooled values for persistence.
#[derive(Debug)]
pub struct PreparedSnapshots<I> {
    /// Recorder installed by the application.
    instruments: I,
}

impl<I: instrumentation::Instruments>
    crate::operator_catalog::concepts::observation::interface::OperationInstruments
    for PreparedSnapshots<I>
{
    type Kit = I;
    fn operation_observer(&self) -> &I {
        &self.instruments
    }
}

impl<I: instrumentation::Instruments> PreparedSnapshots<I> {
    /// Install the recorder shared by snapshot operations.
    #[must_use = "Keep the service for plan snapshots."]
    pub const fn new(instruments: I) -> Self {
        Self { instruments }
    }

    /// Extract a plain-data [`PreparedSnapshot`] from an immutable [`PreparedProgram`].
    #[must_use = "use the returned snapshot to persist or restore the prepared program"]
    pub fn snapshot_prepared(&self, program: &PreparedProgram) -> PreparedSnapshot {
        self.instruments.measure(
            concat!(module_path!(), stringify!(::snapshot_prepared)).into(),
            || {
                let graph = program.as_ref();
                let mut pools = PoolEncoder::default();
                let nodes = self.snapshot_nodes(&graph.nodes, &mut pools);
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

                let prefix = self.snapshot_prefix(&graph.prefix, &mut pools);

                PreparedSnapshot {
                    shapes: pools.shapes,
                    regexes: pools.regexes,
                    globs: pools.globs,
                    calls: pools.calls,
                    symbol_sets: pools.symbol_sets,
                    nodes,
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
}

/// Validate and rebuild the `partition_subgraphs` map from its snapshot entries.
fn restore_partition_subgraphs(
    entries: Vec<PartitionSubgraphSnapshot>,
    nodes: &[BoundNode],
    pools: &RestoredPools,
) -> Result<FxHashMap<PartitionTarget, StaticPartitionEntry>, PreparedRestoreFault> {
    let mut map = FxHashMap::with_capacity_and_hasher(entries.len(), FxBuildHasher);
    for entry in entries {
        let target_node = check_pool_node(pools, entry.target_node)?;
        let entry_id = check_pool_node(pools, entry.entry_id)?;
        let entry_idx = usize::try_from(u32::from(entry_id))
            .map_err(|_err| PreparedRestoreFault::InvalidNodeIndex)?;
        if let Some(entry_node) = nodes.get(entry_idx)
            && !entry_node.sources.is_empty()
            && usize::from(entry.keyed_source) >= entry_node.sources.len()
        {
            return Err(PreparedRestoreFault::InvalidNodeIndex);
        }
        let external_nodes = entry
            .external_nodes
            .into_iter()
            .map(|id| check_pool_node(pools, id))
            .collect::<Result<Vec<_>, _>>()?;
        let subgraph_nodes = entry
            .subgraph_nodes
            .into_iter()
            .map(|id| check_pool_node(pools, id))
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
            return Err(PreparedRestoreFault::InvalidNodeIndex);
        }
    }
    Ok(map)
}

/// Reconstruct a validated [`PreparedProgram`] from a [`PreparedSnapshot`], compiling each
/// deduplicated regex and glob set once and bounds-checking every index.
///
/// # Errors
///
/// Returns [`PreparedRestoreFault`] when any pool index, node ordinal, regex/glob pattern, finite
/// numeric bit pattern, or syntax prefix reference is invalid.
pub(crate) fn restore_prepared(
    snapshot: PreparedSnapshot,
) -> Result<PreparedProgram, PreparedRestoreFault> {
    let regexes = snapshot
        .regexes
        .iter()
        .map(|pat| {
            regex::bytes::Regex::new(pat.0.as_str())
                .map_err(|_err| PreparedRestoreFault::InvalidPatternCompilation)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let globs = snapshot
        .globs
        .into_iter()
        .map(compile_glob_entry)
        .collect::<Result<Vec<_>, _>>()?;
    let symbol_sets = snapshot
        .symbol_sets
        .into_iter()
        .map(|words| {
            let literals: Vec<LiteralWord> = words
                .0
                .into_iter()
                .map(|word| LiteralWord(word.0))
                .collect();
            build_symbol_set_literals(&literals)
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

    let nodes = snapshot
        .nodes
        .into_iter()
        .enumerate()
        .map(|(idx, node)| {
            let own = PlanNodeId::from(
                u32::try_from(idx).map_err(|_err| PreparedRestoreFault::InvalidNodeIndex)?,
            );
            restore_node(own, node, &pools)
        })
        .collect::<Result<Vec<_>, _>>()?;

    let mut rule_demands =
        FxHashMap::with_capacity_and_hasher(snapshot.rule_demands.len(), FxBuildHasher);
    for entry in snapshot.rule_demands {
        if rule_demands.insert(entry.rule, entry.demands).is_some() {
            return Err(PreparedRestoreFault::InvalidNodeIndex);
        }
    }

    let partition_subgraphs =
        restore_partition_subgraphs(snapshot.partition_subgraphs, &nodes, &pools)?;

    let prefix = restore_prefix(snapshot.prefix, &pools.regexes, &pools.globs, &nodes)?;

    let graph = BoundGraph {
        nodes,
        demands: snapshot.demands,
        rule_demands,
        refused: snapshot.refused,
        emission: match snapshot.emission {
            EmissionModeSnapshot::AdHoc => EmissionMode::AdHoc,
            EmissionModeSnapshot::Declared => EmissionMode::Declared,
        },
        partition_subgraphs,
        prefix,
        compile_cache: None,
    };
    let mut program = PreparedProgram::default();
    *program.as_mut() = graph;
    Ok(program)
}
