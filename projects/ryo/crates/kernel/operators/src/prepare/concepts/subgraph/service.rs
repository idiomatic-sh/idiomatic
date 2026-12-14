//! Static discovery and precomputation of closed partition-keyed subgraphs at `prepare` time.
use crate::operator_catalog::collections::operators::select;
use crate::operator_catalog::concepts::arguments::types::{CountMark, ProbeMark};
use crate::operator_catalog::concepts::tokens::types::SourceOrdinal;
use crate::operator_catalog::types::AntijoinArguments;
use crate::operator_catalog::types::OperatorCall;
use crate::prepare::concepts::demands::service::plan_index;
use crate::prepare::concepts::steps::types::PlanNodeId;
use crate::prepare::types::{
    BoundNode, Consumers, PartitionTarget, PreparedProgram, Producer, StaticPartitionEntry,
    StepScope,
};
use ryo_table::ColumnNumber;

/// Minimum static unique-DAG subgraph weight required before probing a shared node privately.
pub(crate) const SHARED_PROBE_MIN_WEIGHT: u16 = 48;

/// Maximum driving row count allowed before probing a shared node privately.
pub(crate) const SHARED_PROBE_MAX_DRIVER_ROWS: usize = 32;

/// Maximum fanout consumer count allowed before refusing private un-memoized probing of a shared node.
pub(crate) const SHARED_PROBE_MAX_CONSUMERS: usize = 4;

/// Minimum closed partition-keyed subgraph size required to qualify as a heavy pushdown target.
pub(crate) const HEAVY_PARTITION_MIN_NODES: usize = 12;

/// One upstream input edge carrying the same partition key.
#[derive(Clone, Copy)]
struct PartitionEdge {
    /// Input ordinal on the consumer node.
    ordinal: SourceOrdinal,
    /// Column ordinal on that input carrying the partition key.
    column: ColumnNumber,
}

/// Partition-preserving upstream edges of one node (at most two).
#[derive(Clone, Copy)]
struct PartitionStep {
    /// Upstream partitioned inputs of this node.
    edges: [Option<PartitionEdge>; 2],
}

/// Whether one node meets static per-file safety invariants for a closed partition-keyed subgraph.
#[derive(Clone, Copy, PartialEq, Eq)]
enum SubgraphEligibility {
    /// Safe to include in a closed partition-keyed subgraph.
    Eligible,
    /// Must remain outside the closed subgraph.
    Ineligible,
}

/// Discovered candidate closed subgraph before pruning and boundary extraction.
struct CandidateSubgraph {
    /// Partition column carried by each node in the candidate set.
    cols: std::collections::BTreeMap<PlanNodeId, ColumnNumber>,
    /// Partition-preserving upstream edges for each node in the candidate set.
    steps: std::collections::BTreeMap<PlanNodeId, PartitionStep>,
}

/// Single boundary edge leaving the closed subgraph.
#[derive(Clone, Copy)]
struct BoundaryEdge {
    /// Node inside the closed subgraph whose input crosses the boundary.
    entry_id: PlanNodeId,
    /// Partitioned input edge crossing out of the closed subgraph.
    edge: PartitionEdge,
}

/// Companion source ordinal in a two-source operator (`0 -> 1`, `1 -> 0`).
fn other_source(source: SourceOrdinal) -> SourceOrdinal {
    if usize::from(source) == 0 {
        1.into()
    } else {
        0.into()
    }
}

/// Look up a column ordinal by name directly on `shape`.
fn find_column_ordinal(
    shape: &ryo_table::Shape,
    name: &ryo_table::ColumnName,
) -> Option<ColumnNumber> {
    let position = ryo_table::table::service::columns(shape)
        .iter()
        .position(|col| col.name == *name)?;
    u32::try_from(position).map_or(None, |ord| Some(ColumnNumber::from(ord)))
}

/// Find a non-`File` equijoin partner column for `(source, column)` in a two-source `Selection`.
pub(crate) fn equijoin_partner_column(
    selection: &select::types::Selection,
    source: SourceOrdinal,
    column: ColumnNumber,
) -> Option<ColumnNumber> {
    use crate::compare::types::{Comparator, Scalar};
    let other = other_source(source);
    let mut conjuncts = Vec::new();
    crate::operator_catalog::concepts::select_execution::service::flatten_conjuncts(
        &selection.condition,
        &mut conjuncts,
    );
    for conjunct in conjuncts {
        let Scalar::Compare(Comparator::Equal, left, right) = conjunct else {
            continue;
        };
        let (Scalar::Column(ls, lc, lk), Scalar::Column(rs, rc, rk)) =
            (left.as_ref(), right.as_ref())
        else {
            continue;
        };
        if lk != rk || *lk == ryo_table::CellKind::File {
            continue;
        }
        if *ls == source && *lc == column && *rs == other {
            return Some(*rc);
        }
        if *rs == source && *rc == column && *ls == other {
            return Some(*lc);
        }
    }
    None
}

/// Map a group-operator output column back to its input-0 ordinal when it is one of `keys`.
fn group_key_input_column(
    node: &BoundNode,
    column: ColumnNumber,
    keys: &[ryo_table::ColumnName],
) -> Option<ColumnNumber> {
    let col_idx = usize::try_from(u32::from(column)).unwrap_or(usize::MAX);
    let out_col = ryo_table::table::service::columns(&node.shape).get(col_idx)?;
    if !keys.contains(&out_col.name) {
        return None;
    }
    let in_shape = node.source_shapes.first()?;
    find_column_ordinal(in_shape, &out_col.name)
}

/// Determine partitioned inputs for a `Select` node.
fn partition_select_inputs(
    node: &BoundNode,
    args: &select::types::SelectArguments,
    column: ColumnNumber,
) -> Option<PartitionStep> {
    use crate::kernels::concepts::recipe::types::BoundOperation;
    if args.count == CountMark::Counted || !(1..=2).contains(&node.producers.len()) {
        return None;
    }
    let BoundOperation::Select(selection) = &node.binding.as_deref()?.as_ref().data else {
        return None;
    };
    let mapped =
        crate::operator_catalog::concepts::select_execution::service::mapped(selection, column)?;
    let first = PartitionEdge {
        ordinal: mapped.source,
        column: mapped.column,
    };
    let second = if node.producers.len() == 2 {
        equijoin_partner_column(selection, mapped.source, mapped.column).map(|other_col| {
            PartitionEdge {
                ordinal: other_source(mapped.source),
                column: other_col,
            }
        })
    } else {
        None
    };
    if let ProbeMark::Probed(probed) = args.probe
        && mapped.source == probed
        && second.is_none()
    {
        return None;
    }
    Some(PartitionStep {
        edges: [Some(first), second],
    })
}

/// Determine partitioned inputs for an `Antijoin` node.
fn partition_antijoin_inputs(
    node: &BoundNode,
    args: &AntijoinArguments,
    column: ColumnNumber,
) -> Option<PartitionStep> {
    let left_shape = node.source_shapes.first()?;
    let right_shape = node.source_shapes.get(1)?;
    let second = args
        .left_on
        .iter()
        .zip(&args.right_on)
        .find_map(|(left_name, right_name)| {
            let left_col = find_column_ordinal(left_shape, left_name)?;
            if left_col != column {
                return None;
            }
            let right_col = find_column_ordinal(right_shape, right_name)?;
            Some(PartitionEdge {
                ordinal: 1.into(),
                column: right_col,
            })
        });
    Some(PartitionStep {
        edges: [
            Some(PartitionEdge {
                ordinal: 0.into(),
                column,
            }),
            second,
        ],
    })
}

/// Build a single-input `PartitionStep` on input `0` at `column`.
fn single_partition_step(column: ColumnNumber) -> PartitionStep {
    PartitionStep {
        edges: [
            Some(PartitionEdge {
                ordinal: 0.into(),
                column,
            }),
            None,
        ],
    }
}

/// Determine which inputs of `node` are partitioned by `column`.
fn partition_inputs(node: &BoundNode, column: ColumnNumber) -> Option<PartitionStep> {
    use crate::kernels::concepts::recipe::types::BoundOperation;
    match &node.call {
        OperatorCall::Select(args) => partition_select_inputs(node, args, column),
        OperatorCall::Antijoin(args) => partition_antijoin_inputs(node, args, column),
        OperatorCall::SpanBounds(_) | OperatorCall::SpanBetween(_) | OperatorCall::Extend(_) => {
            let in_cols = ryo_table::table::service::columns(node.source_shapes.first()?).len();
            (usize::try_from(u32::from(column)).unwrap_or(usize::MAX) < in_cols)
                .then(|| single_partition_step(column))
        }
        OperatorCall::Order(args) => {
            group_key_input_column(node, column, &args.keys).map(single_partition_step)
        }
        OperatorCall::GroupCount(args) => {
            group_key_input_column(node, column, &args.keys).map(single_partition_step)
        }
        OperatorCall::GroupMin(args) | OperatorCall::GroupMax(args) => {
            group_key_input_column(node, column, &args.keys).map(single_partition_step)
        }
        OperatorCall::GroupOrdinal(args) => {
            group_key_input_column(node, column, &args.keys).map(single_partition_step)
        }
        OperatorCall::GroupDigest(args) => {
            group_key_input_column(node, column, &args.keys).map(single_partition_step)
        }
        OperatorCall::Project(_) => {
            let BoundOperation::Columns(mapping) = &node.binding.as_deref()?.as_ref().data else {
                return None;
            };
            let in_col = *mapping.get(usize::try_from(u32::from(column)).unwrap_or(usize::MAX))?;
            Some(single_partition_step(in_col))
        }
        OperatorCall::Union(args) if args.extra.is_empty() => {
            let BoundOperation::Columns(mapping) = &node.binding.as_deref()?.as_ref().data else {
                return None;
            };
            let right_col =
                *mapping.get(usize::try_from(u32::from(column)).unwrap_or(usize::MAX))?;
            Some(PartitionStep {
                edges: [
                    Some(PartitionEdge {
                        ordinal: 0.into(),
                        column,
                    }),
                    Some(PartitionEdge {
                        ordinal: 1.into(),
                        column: right_col,
                    }),
                ],
            })
        }
        OperatorCall::AsOf(_)
        | OperatorCall::Axis(_)
        | OperatorCall::Base(_)
        | OperatorCall::Capture(_)
        | OperatorCall::Closure(_)
        | OperatorCall::Cycles(_)
        | OperatorCall::Difference(_)
        | OperatorCall::FitsRendered(_)
        | OperatorCall::Follow(_)
        | OperatorCall::Intersection(_)
        | OperatorCall::OrderedDfs(_)
        | OperatorCall::OrderedMatch(_)
        | OperatorCall::Prefixes(_)
        | OperatorCall::Rank(_)
        | OperatorCall::RenderSyntax(_)
        | OperatorCall::Replace(_)
        | OperatorCall::Rows(_)
        | OperatorCall::SourceMatches(_)
        | OperatorCall::SubtreeClass(_)
        | OperatorCall::Union(_)
        | OperatorCall::Words(_)
        | OperatorCall::Worklist(_) => None,
    }
}

/// Check static per-file safety invariants for joining a closed partition-keyed subgraph.
fn static_eligible_subgraph_node(node: &BoundNode) -> SubgraphEligibility {
    if node.lifetime == StepScope::PerFile
        && node.fault.is_none()
        && node.profile.subgraph_may_fault == crate::prepare::types::FaultRisk::Clean
        && node.profile.file_domain
            == crate::operator_catalog::concepts::arguments::types::FileDomain::SingleFileClean
    {
        SubgraphEligibility::Eligible
    } else {
        SubgraphEligibility::Ineligible
    }
}

/// Expand upstream from `(target_id, target_col)` collecting statically eligible partition-preserving nodes.
fn discover_static_partition_subgraph(
    program: &PreparedProgram,
    target_id: PlanNodeId,
    target_col: ColumnNumber,
) -> Option<CandidateSubgraph> {
    const MAX_SUBGRAPH_NODES: usize = 64;
    let nodes = &program.as_ref().nodes;
    let target_node = nodes.get(plan_index(target_id).0)?;
    let target_step = partition_inputs(target_node, target_col)?;
    let mut cols = std::collections::BTreeMap::new();
    let mut steps = std::collections::BTreeMap::new();
    let mut queue = vec![target_id];
    let _inserted_col = cols.insert(target_id, target_col);
    let _inserted_step = steps.insert(target_id, target_step);
    while let Some(current_id) = queue.pop() {
        let current_node = nodes.get(plan_index(current_id).0)?;
        let current_step = *steps.get(&current_id)?;
        for edge in current_step.edges.into_iter().flatten() {
            let Some(Producer::Node(up_id)) = current_node.producers.get(usize::from(edge.ordinal))
            else {
                continue;
            };
            if let Some(&existing_col) = cols.get(up_id) {
                if existing_col != edge.column {
                    return None;
                }
                continue;
            }
            if cols.len() >= MAX_SUBGRAPH_NODES {
                continue;
            }
            let Some(up_node) = nodes.get(plan_index(*up_id).0) else {
                continue;
            };
            if static_eligible_subgraph_node(up_node) != SubgraphEligibility::Eligible {
                continue;
            }
            if let Some(up_step) = partition_inputs(up_node, edge.column) {
                let _c = cols.insert(*up_id, edge.column);
                let _s = steps.insert(*up_id, up_step);
                queue.push(*up_id);
            }
        }
    }
    Some(CandidateSubgraph { cols, steps })
}

/// Fixed-point prune nodes from `candidate` that have any consumer outside `candidate`,
/// or any unpartitioned consumer edge inside `candidate`.
fn prune_non_closed(
    program: &PreparedProgram,
    target_id: PlanNodeId,
    candidate: &mut CandidateSubgraph,
) {
    let nodes = &program.as_ref().nodes;
    let mut internal_refs: rustc_hash::FxHashMap<PlanNodeId, usize> =
        rustc_hash::FxHashMap::default();
    for (&id, &step) in &candidate.steps {
        let Some(node) = nodes.get(plan_index(id).0) else {
            continue;
        };
        for edge in step.edges.into_iter().flatten() {
            if let Some(Producer::Node(up_id)) = node.producers.get(usize::from(edge.ordinal))
                && candidate.cols.contains_key(up_id)
            {
                *internal_refs.entry(*up_id).or_insert(0) += 1;
            }
        }
    }
    loop {
        let to_remove = candidate
            .cols
            .keys()
            .copied()
            .filter(|&id| {
                if id == target_id {
                    return false;
                }
                let expected = nodes
                    .get(plan_index(id).0)
                    .map_or(usize::MAX, |node| usize::from(node.consumer_count));
                internal_refs.get(&id).copied().unwrap_or(0) < expected
            })
            .collect::<Vec<_>>();
        if to_remove.is_empty() {
            break;
        }
        for id in to_remove {
            let _removed_col = candidate.cols.remove(&id);
            let removed_step = candidate.steps.remove(&id);
            if let (Some(node), Some(step)) = (nodes.get(plan_index(id).0), removed_step) {
                for edge in step.edges.into_iter().flatten() {
                    if let Some(Producer::Node(up_id)) =
                        node.producers.get(usize::from(edge.ordinal))
                        && let Some(count) = internal_refs.get_mut(up_id)
                    {
                        *count = count.saturating_sub(1);
                    }
                }
            }
        }
    }
}

/// Extract the unique partitioned boundary edge leaving `candidate`, if exactly one exists.
fn single_boundary_entry(
    program: &PreparedProgram,
    candidate: &CandidateSubgraph,
) -> Option<BoundaryEdge> {
    let nodes = &program.as_ref().nodes;
    let mut found: Option<BoundaryEdge> = None;
    for (&id, &step) in &candidate.steps {
        let node = nodes.get(plan_index(id).0)?;
        for edge in step.edges.into_iter().flatten() {
            let stays_inside = matches!(
                node.producers.get(usize::from(edge.ordinal)),
                Some(Producer::Node(up_id)) if candidate.cols.contains_key(up_id)
            );
            if !stays_inside {
                if found.is_some() {
                    return None;
                }
                found = Some(BoundaryEdge { entry_id: id, edge });
            }
        }
    }
    found
}

/// Compute the static closed partition-keyed subgraph entry rooted at `(target_id, target_col)`.
pub(crate) fn compute_static_partition_entry(
    program: &PreparedProgram,
    target_id: PlanNodeId,
    target_col: ColumnNumber,
) -> Option<StaticPartitionEntry> {
    if program.as_ref().emission != crate::prepare::types::EmissionMode::Declared {
        return None;
    }
    let nodes = &program.as_ref().nodes;
    let target_node = nodes.get(plan_index(target_id).0)?;
    let target_ok = target_node.consumers == Consumers::Single
        || (target_node.consumers == Consumers::Shared
            && usize::from(target_node.consumer_count) <= SHARED_PROBE_MAX_CONSUMERS
            && target_node.profile.subgraph_weight.0 >= SHARED_PROBE_MIN_WEIGHT);
    if !target_ok || static_eligible_subgraph_node(target_node) != SubgraphEligibility::Eligible {
        return None;
    }
    let mut candidate = discover_static_partition_subgraph(program, target_id, target_col)?;
    prune_non_closed(program, target_id, &mut candidate);
    let boundary = single_boundary_entry(program, &candidate)?;
    let entry_node = nodes.get(plan_index(boundary.entry_id).0)?;
    let OperatorCall::Select(entry_args) = &entry_node.call else {
        return None;
    };
    if entry_args.count == CountMark::Counted || !(1..=2).contains(&entry_node.producers.len()) {
        return None;
    }
    let mut external_nodes = Vec::new();
    for &id in candidate.cols.keys() {
        let Some(node) = nodes.get(plan_index(id).0) else {
            continue;
        };
        for producer in &node.producers {
            if let Producer::Node(ext_id) = producer
                && !candidate.cols.contains_key(ext_id)
            {
                external_nodes.push(*ext_id);
            }
        }
    }
    external_nodes.sort_unstable();
    external_nodes.dedup();
    let subgraph_nodes = candidate.cols.keys().copied().collect::<Box<[_]>>();
    Some(StaticPartitionEntry {
        entry_id: boundary.entry_id,
        keyed_source: boundary.edge.ordinal,
        keyed_col: boundary.edge.column,
        external_nodes: external_nodes.into_boxed_slice(),
        subgraph_nodes,
    })
}

impl<Owner: crate::operator_catalog::concepts::observation::interface::OperationInstruments>
    super::interface::PartitionPlanning for Owner
{
    fn precompute_partition_subgraphs(
        &self,
        program: &PreparedProgram,
    ) -> rustc_hash::FxHashMap<PartitionTarget, StaticPartitionEntry> {
        use instrumentation::Instruments as _;
        let kit = self.operation_observer();
        let point = concat!(module_path!(), stringify!(::precompute_partition_subgraphs)).into();
        let start = kit.enter(point);
        let entries = discover_partitions(program);
        kit.leave(
            start,
            &[
                instrumentation::MeasurementCount {
                    name: crate::prepare::constants::ROWS_IN.into(),
                    value: u64::try_from(program.as_ref().nodes.len())
                        .unwrap_or(u64::MAX)
                        .into(),
                },
                instrumentation::MeasurementCount {
                    name: crate::prepare::constants::ROWS_OUT.into(),
                    value: u64::try_from(entries.len()).unwrap_or(u64::MAX).into(),
                },
            ],
        );
        entries
    }
}

/// Precompute static closed partition-keyed subgraph entries once at `prepare` time for every
/// two-source `Select` equijoin partner and `Antijoin` right producer in `program`.
fn discover_partitions(
    program: &PreparedProgram,
) -> rustc_hash::FxHashMap<PartitionTarget, StaticPartitionEntry> {
    use crate::kernels::concepts::recipe::types::BoundOperation;
    let mut entries = rustc_hash::FxHashMap::default();
    if program.as_ref().emission != crate::prepare::types::EmissionMode::Declared {
        return entries;
    }
    let mut seen = rustc_hash::FxHashSet::default();
    let mut try_register = |node: PlanNodeId, column: ColumnNumber| {
        let target = PartitionTarget { node, column };
        if !seen.insert(target) {
            return;
        }
        if let Some(entry) = compute_static_partition_entry(program, node, column) {
            let _prior = entries.insert(target, entry);
        }
    };
    for node in &program.as_ref().nodes {
        match &node.call {
            OperatorCall::Select(_) if node.producers.len() == 2 => {
                if let Some(step) = node.binding.as_deref()
                    && let BoundOperation::Select(selection) = &step.as_ref().data
                    && let select::types::Candidates::Pair { left, right } = selection.candidates
                {
                    if let Some(Producer::Node(id0)) = node.producers.first() {
                        try_register(*id0, left);
                    }
                    if let Some(Producer::Node(id1)) = node.producers.get(1) {
                        try_register(*id1, right);
                    }
                }
            }
            OperatorCall::Antijoin(args) => {
                if let (Some(right_name), Some(Producer::Node(right_id)), Some(right_shape)) = (
                    args.right_on.first(),
                    node.producers.get(1),
                    node.source_shapes.get(1),
                ) && let Some(right_col) = find_column_ordinal(right_shape, right_name)
                {
                    try_register(*right_id, right_col);
                }
            }
            OperatorCall::AsOf(_)
            | OperatorCall::Axis(_)
            | OperatorCall::Base(_)
            | OperatorCall::Capture(_)
            | OperatorCall::Closure(_)
            | OperatorCall::Cycles(_)
            | OperatorCall::Difference(_)
            | OperatorCall::Extend(_)
            | OperatorCall::FitsRendered(_)
            | OperatorCall::Follow(_)
            | OperatorCall::GroupCount(_)
            | OperatorCall::GroupDigest(_)
            | OperatorCall::GroupMax(_)
            | OperatorCall::GroupMin(_)
            | OperatorCall::GroupOrdinal(_)
            | OperatorCall::Intersection(_)
            | OperatorCall::Order(_)
            | OperatorCall::OrderedDfs(_)
            | OperatorCall::OrderedMatch(_)
            | OperatorCall::Prefixes(_)
            | OperatorCall::Project(_)
            | OperatorCall::Rank(_)
            | OperatorCall::RenderSyntax(_)
            | OperatorCall::Replace(_)
            | OperatorCall::Rows(_)
            | OperatorCall::Select(_)
            | OperatorCall::SourceMatches(_)
            | OperatorCall::SpanBetween(_)
            | OperatorCall::SpanBounds(_)
            | OperatorCall::SubtreeClass(_)
            | OperatorCall::Union(_)
            | OperatorCall::Words(_)
            | OperatorCall::Worklist(_) => {}
        }
    }
    entries
}

/// Propagate `ProbeReachability::HeavyPartition` forward in topological order from heavy closed
/// partition-keyed subgraphs through pushable two-source `Select` and `Antijoin` operators.
pub(crate) fn propagate_probe_reachability(program: &mut PreparedProgram) {
    use crate::prepare::types::{FaultRisk, ProbeReachability};
    let heavy_roots: Vec<PlanNodeId> = program
        .as_ref()
        .partition_subgraphs
        .iter()
        .filter_map(|(target, entry)| {
            (entry.subgraph_nodes.len() >= HEAVY_PARTITION_MIN_NODES).then_some(target.node)
        })
        .collect();
    let nodes = &mut program.as_mut().nodes;
    for root in heavy_roots {
        if let Some(node) = nodes.get_mut(plan_index(root).0) {
            node.profile.probe_reachable = ProbeReachability::HeavyPartition;
        }
    }
    for index in 0..nodes.len() {
        let Some(node) = nodes.get(index) else {
            continue;
        };
        if node.profile.probe_reachable == ProbeReachability::HeavyPartition
            || node.lifetime != StepScope::PerFile
            || node.fault.is_some()
            || node.profile.subgraph_may_fault != FaultRisk::Clean
        {
            continue;
        }
        let consumer_ok = node.consumers == Consumers::Single
            || (node.consumers == Consumers::Shared
                && usize::from(node.consumer_count) <= SHARED_PROBE_MAX_CONSUMERS);
        if !consumer_ok {
            continue;
        }
        let reaches_heavy = if matches!(node.call, OperatorCall::Antijoin(_)) {
            matches!(
                node.producers.get(1),
                Some(Producer::Node(right_id))
                    if nodes
                        .get(plan_index(*right_id).0)
                        .is_some_and(|up| up.profile.probe_reachable == ProbeReachability::HeavyPartition)
            )
        } else if let OperatorCall::Select(args) = &node.call
            && args.count != CountMark::Counted
            && node.producers.len() == 2
        {
            node.producers.iter().any(|producer| {
                matches!(
                    producer,
                    Producer::Node(up_id)
                        if nodes
                            .get(plan_index(*up_id).0)
                            .is_some_and(|up| up.profile.probe_reachable == ProbeReachability::HeavyPartition)
                )
            })
        } else {
            false
        };
        if reaches_heavy && let Some(slot) = nodes.get_mut(index) {
            slot.profile.probe_reachable = ProbeReachability::HeavyPartition;
        }
    }
}
