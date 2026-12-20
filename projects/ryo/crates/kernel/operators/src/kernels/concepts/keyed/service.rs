//! Keyed antijoin right-side recognition and restricted union/antijoin helpers.
use super::interface::{KeyedProbeServicePort, KeyedServicePort};
use super::schema::{
    Form, PairEquijoinColumns, PairTarget, ProbeEligibility, ProbePlan, ProbeTarget, SelectedKey,
};
use crate::kernels::concepts::partition_binding::interface::PartitionBindingServicePort;
use crate::kernels::concepts::partition_binding::schema::PartitionLookup;
use crate::kernels::concepts::partition_probe::interface::PartitionProbeServicePort;
use crate::kernels::concepts::recipe::types::BoundOperation;
use crate::operands::types::{CountMark, ProbeMark};
use crate::operator_catalog::collections::operators::select::types::Candidates;
use crate::operator_catalog::collections::operators::select::types::ProjectedColumn;
use crate::prepare::constants::{
    HEAVY_PARTITION_MIN_NODES, SHARED_PROBE_MAX_CONSUMERS, SHARED_PROBE_MAX_DRIVER_ROWS,
    SHARED_PROBE_MIN_WEIGHT,
};
use crate::prepare::schema::EquijoinKey;

use crate::operator_catalog::concepts::paired_columns::schema::DeclaredFieldIndex;
use crate::operator_catalog::concepts::select_execution::schema::ProjectionKey;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::{AntijoinArguments, OperatorCall};
use crate::prepare::types::PreparedNode;
use crate::prepare::types::{
    BoundNode, BoundSource, Consumers, FaultRisk, PreparedProgram, ProbeReachability, Producer,
    ScanSelectivity, StepScope,
};
use crate::run::types::{FileBuffers, NodeRows, RunPhase};
use crate::steps::schema::NodeAddress;
use crate::steps::types::{PlanNodeId, SourceOrdinal};
use instrumentation::Instruments;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{CellKind, RowCount};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Resolve a key column through supported producer shapes.
fn form<'a>(
    program: &PreparedProgram,
    node: &'a BoundNode,
    column: ColumnNumber,
) -> Option<Form<'a>> {
    match (&node.call, &node.binding.as_deref()?.0.data) {
        (OperatorCall::Select(arguments), BoundOperation::Select(bound))
            if arguments.count != CountMark::Counted
                && (1..=2).contains(&node.producers.len())
                && !node.producers.iter().any(|producer| {
                    matches!(producer, Producer::Node(id) if matches!(PreparedNode::from((program, *id)).call, OperatorCall::Closure(_)))
                })
                && !matches!(node.producers.as_slice(), [Producer::Node(first), Producer::Node(other)] if first == other) =>
        {
            let term = Option::<ProjectedColumn>::from(ProjectionKey(bound, column))?;
            if let ProbeMark::Probed(probed) = arguments.probe
                && term.source == probed
            {
                let equijoined = node.producers.len() == 2
                    && Option::<ColumnNumber>::from(EquijoinKey(
                        bound,
                        term.source,
                        term.column,
                    ))
                    .is_some();
                if !equijoined {
                    return None;
                }
            }
            Some(Form::Select(SelectedKey { arguments, term }))
        }
        (OperatorCall::Union(args), BoundOperation::Columns(mapping)) if args.extra.is_empty() => {
            Some(Form::Union(mapping))
        }
        (OperatorCall::Antijoin(arguments), _) => Some(Form::Anti(arguments)),
        _ => None,
    }
}

/// Minimum static subgraph weight required before attempting two-source `Select` keyed pushdown.
const PAIR_PROBE_MIN_WEIGHT: u16 = 48;

/// Whether `producer` is a single-source `Select` directly over a native tree or `Base(Tree)`.
fn is_tree_unary_select(program: &PreparedProgram, producer: &BoundNode) -> bool {
    if !matches!(producer.call, OperatorCall::Select(_)) || producer.producers.len() != 1 {
        return false;
    }
    match (producer.sources.first(), producer.producers.first()) {
        (Some(BoundSource::Tree { .. }), Some(Producer::Relation(_))) => true,
        (Some(BoundSource::Node(base_id)), Some(Producer::Node(prod_id))) if base_id == prod_id => {
            program
                .as_ref()
                .nodes
                .get(NodeAddress::from(*base_id).0)
                .is_some_and(|base| {
                    matches!(base.call, OperatorCall::Base(_))
                        && matches!(base.sources.as_slice(), [BoundSource::Tree { .. }])
                })
        }
        _ => false,
    }
}

/// The selected probe policy, optionally bound to one read-only scan.
#[derive(Clone)]
pub(super) struct KeyedService<I, Frame = (), Q = ()> {
    /// Recorder supplied by the caller.
    kit: I,
    /// Materializations and protected nodes for a borrowed scan.
    buffers: Frame,
    /// Selected closed-partition reader.
    partitions: Q,
}

impl<I: Instruments> KeyedService<I> {
    /// Bind the recorder once, before any file is opened.
    pub(super) const fn new(kit: I) -> Self {
        Self {
            kit,
            buffers: (),
            partitions: (),
        }
    }
}

impl<I: Instruments> KeyedServicePort for KeyedService<I> {
    type Kit = I;
    fn observer(&self) -> &I {
        &self.kit
    }
    type Probe<'a, S, B>
        = KeyedService<&'a I, &'a FileBuffers<S>, B::Probe<'a, S>>
    where
        Self: 'a,
        S: Tables + 'a,
        B: PartitionBindingServicePort + 'a;
}

impl<'a, W: KeyedServicePort, S: Tables, B: PartitionBindingServicePort>
    From<(&'a W, &'a FileBuffers<S>, &'a B)>
    for KeyedService<&'a W::Kit, &'a FileBuffers<S>, B::Probe<'a, S>>
{
    fn from((worker, buffers, partitions): (&'a W, &'a FileBuffers<S>, &'a B)) -> Self {
        Self {
            kit: worker.observer(),
            buffers,
            partitions: B::Probe::from((partitions, buffers)),
        }
    }
}

impl<I: Instruments, S: Tables, Q: PartitionProbeServicePort> KeyedService<&I, &FileBuffers<S>, Q> {
    /// Decide cheaply whether `(target_id, target_col)` merits keyed pushdown for `driver_rows`.
    fn probe_decision(
        &self,
        program: &PreparedProgram,
        phase: &RunPhase<'_>,
        target_id: PlanNodeId,
        target_col: ColumnNumber,
        driver_rows: RowCount,
    ) -> Result<ProbeEligibility, OperatorFault> {
        const DIRECT_PROBE_MAX_DRIVER_ROWS: usize = 64;
        const SUBGRAPH_MAX_DRIVER_ROWS: usize = 128;
        let driver_count = usize::from(driver_rows);
        if driver_count > SUBGRAPH_MAX_DRIVER_ROWS {
            return Ok(ProbeEligibility::Skip);
        }
        let Some(node) = program.as_ref().nodes.get(NodeAddress::from(target_id).0) else {
            return Err(OperatorFault::MissingInput);
        };
        let direct_native_candidate = (node.profile.unfiltered_scan == ScanSelectivity::Unfiltered
            || is_tree_unary_select(program, node))
            && driver_count <= DIRECT_PROBE_MAX_DRIVER_ROWS;
        let heavy_partition = node.profile.probe_reachable == ProbeReachability::HeavyPartition
            && node.profile.subgraph_weight.0 >= PAIR_PROBE_MIN_WEIGHT;
        if !direct_native_candidate && !heavy_partition {
            return Ok(ProbeEligibility::Skip);
        }
        if driver_count <= DIRECT_PROBE_MAX_DRIVER_ROWS
            && let ProbePlan::Keyed(_) =
                self.pair_probe_target(program, phase, target_id, target_col, driver_rows)?
        {
            return Ok(ProbeEligibility::Eligible);
        }
        if let PartitionLookup::Ready(entry) =
            self.partitions
                .lookup(program, phase, target_id, target_col, driver_rows)
            && entry.subgraph_nodes.len() >= HEAVY_PARTITION_MIN_NODES
        {
            Ok(ProbeEligibility::Eligible)
        } else {
            Ok(ProbeEligibility::Skip)
        }
    }
}
impl<I: Instruments, S: Tables, Q: PartitionProbeServicePort> KeyedProbeServicePort<S>
    for KeyedService<&I, &FileBuffers<S>, Q>
{
    /// Check whether the right side of an antijoin admits keyed restriction for `left`.
    fn probe_target<'a>(
        &self,
        program: &'a PreparedProgram,
        phase: &RunPhase<'_>,
        owner: PlanNodeId,
        arguments: &AntijoinArguments,
        left: &S::Table,
    ) -> Result<ProbePlan<ProbeTarget<'a, S>>, OperatorFault> {
        let Some(parent) = program.as_ref().nodes.get(NodeAddress::from(owner).0) else {
            return Err(OperatorFault::MissingInput);
        };
        let (Some(left_name), Some(right_name), Some(Producer::Node(id)), RunPhase::File(_)) = (
            arguments.left_on.first(),
            arguments.right_on.first(),
            parent.producers.get(1),
            phase,
        ) else {
            return Ok(ProbePlan::Fallback);
        };
        let Some(producer) = program.as_ref().nodes.get(NodeAddress::from(*id).0) else {
            return Err(OperatorFault::MissingInput);
        };
        let unfiltered_or_tree = producer.profile.unfiltered_scan == ScanSelectivity::Unfiltered
            || is_tree_unary_select(program, producer);
        let left_rows = usize::from(self.buffers.store.read(left).rows());
        let consumer_ok = producer.consumers == Consumers::Single
            || (producer.consumers == Consumers::Shared
                && unfiltered_or_tree
                && left_rows <= SHARED_PROBE_MAX_DRIVER_ROWS
                && producer.profile.subgraph_may_fault == FaultRisk::Clean);
        if !consumer_ok
            || producer.lifetime != StepScope::PerFile
            || producer.fault.is_some()
            || self.buffers.scratch.protected.contains(id)
            || !matches!(NodeRows::from((self.buffers, *id)), NodeRows::Absent)
        {
            return Ok(ProbePlan::Fallback);
        }
        let column =
            ColumnNumber::from(DeclaredFieldIndex::try_from((&producer.shape, right_name))?);
        let Some(form) = form(program, producer, column) else {
            return Ok(ProbePlan::Fallback);
        };
        let Some(left_shape) = parent.source_shapes.first() else {
            return Err(OperatorFault::MissingInput);
        };
        let key = ColumnNumber::from(DeclaredFieldIndex::try_from((left_shape, left_name))?);
        let keys = self.buffers.store.each_key(left, key);
        Ok(ProbePlan::Keyed(ProbeTarget {
            id: *id,
            node: producer,
            form,
            column,
            keys,
        }))
    }

    /// Extract oriented non-`File` equijoin columns `(kept, partner)` for a two-source `Select`.
    fn pair_equijoin_columns(
        &self,
        candidates: &Candidates,
        partner: SourceOrdinal,
        source_shapes: &[Shape],
    ) -> ProbePlan<PairEquijoinColumns> {
        let Candidates::Pair { left, right } = *candidates else {
            return ProbePlan::Fallback;
        };
        let (kept_ord, kept_col, partner_col) = if usize::from(partner) == 0 {
            (1_usize, right, left)
        } else {
            (0_usize, left, right)
        };
        let Some(kept_kind) = source_shapes
            .get(kept_ord)
            .and_then(|shape| {
                shape
                    .as_ref()
                    .get(usize::try_from(u32::from(kept_col)).unwrap_or(usize::MAX))
            })
            .map(|col| col.kind)
        else {
            return ProbePlan::Fallback;
        };
        let Some(partner_kind) = source_shapes
            .get(usize::from(partner))
            .and_then(|shape| {
                shape
                    .as_ref()
                    .get(usize::try_from(u32::from(partner_col)).unwrap_or(usize::MAX))
            })
            .map(|col| col.kind)
        else {
            return ProbePlan::Fallback;
        };
        if kept_kind != partner_kind || kept_kind == CellKind::File {
            return ProbePlan::Fallback;
        }
        ProbePlan::Keyed(PairEquijoinColumns {
            kept: kept_col,
            partner: partner_col,
        })
    }

    /// Check whether derived producer `target_id` supports keyed restriction on `target_col`.
    fn pair_probe_target<'a>(
        &self,
        program: &'a PreparedProgram,
        phase: &RunPhase<'_>,
        target_id: PlanNodeId,
        target_col: ColumnNumber,
        driver_rows: RowCount,
    ) -> Result<ProbePlan<PairTarget<'a>>, OperatorFault> {
        if !matches!(phase, RunPhase::File(_)) {
            return Ok(ProbePlan::Fallback);
        }
        let Some(producer) = program.as_ref().nodes.get(NodeAddress::from(target_id).0) else {
            return Err(OperatorFault::MissingInput);
        };
        let unfiltered_or_tree = producer.profile.unfiltered_scan == ScanSelectivity::Unfiltered
            || is_tree_unary_select(program, producer);
        let consumer_ok = producer.consumers == Consumers::Single
            || (producer.consumers == Consumers::Shared
                && usize::from(driver_rows) <= SHARED_PROBE_MAX_DRIVER_ROWS
                && (unfiltered_or_tree
                    || (usize::from(producer.consumer_count) <= SHARED_PROBE_MAX_CONSUMERS
                        && producer.profile.subgraph_weight.0 >= SHARED_PROBE_MIN_WEIGHT)));
        if !consumer_ok
            || producer.lifetime != StepScope::PerFile
            || producer.fault.is_some()
            || producer.profile.subgraph_may_fault != FaultRisk::Clean
            || self.buffers.scratch.protected.contains(&target_id)
            || !matches!(NodeRows::from((self.buffers, target_id)), NodeRows::Absent)
        {
            return Ok(ProbePlan::Fallback);
        }
        let Some(form) = form(program, producer, target_col) else {
            return Ok(ProbePlan::Fallback);
        };
        let supported = match form {
            Form::Anti(_) => true,
            Form::Select(_) => {
                producer.producers.len() == 2
                    || (producer.producers.len() == 1 && is_tree_unary_select(program, producer))
            }
            Form::Union(_) => false,
        };
        if !supported {
            return Ok(ProbePlan::Fallback);
        }
        Ok(ProbePlan::Keyed(PairTarget {
            id: target_id,
            node: producer,
            form,
        }))
    }

    /// Decide whether keyed pushdown is eligible for the supplied driver size.
    fn pair_probe_eligibility(
        &self,
        program: &PreparedProgram,
        phase: &RunPhase<'_>,
        target_id: PlanNodeId,
        target_col: ColumnNumber,
        driver_rows: RowCount,
    ) -> Result<ProbeEligibility, OperatorFault> {
        let kit = self.kit;
        let point = concat!(module_path!(), stringify!(::pair_probe_eligibility)).into();
        let start = kit.enter(point);
        let answer = self.probe_decision(program, phase, target_id, target_col, driver_rows);
        let outcome = match &answer {
            Ok(ProbeEligibility::Eligible) => stringify!(Eligible),
            Ok(ProbeEligibility::Skip) => stringify!(Skip),
            Err(_fault) => stringify!(Failed),
        };
        kit.outcome(point, outcome.into());
        kit.leave(start, &[]);
        answer
    }
}
