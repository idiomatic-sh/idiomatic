//! Keyed antijoin right-side recognition and restricted union/antijoin helpers.
use super::schema::{
    Form, PairEquijoinColumns, PairTarget, ProbeEligibility, ProbeTarget, SelectedKey,
};
use crate::kernels::concepts::keyed::interface::KeyedServicePort;
use crate::kernels::concepts::partition_binding::schema::PartitionLookup;
use crate::kernels::concepts::partition_probe::interface::PartitionProbeServicePort;
use crate::kernels::concepts::recipe::types::BoundOperation;
use crate::operands::types::{CountMark, ProbeMark};
use crate::operator_catalog::collections::operators::select::types::ProjectedColumn;
use crate::operator_catalog::collections::operators::select::types::{Candidates, Selection};

use crate::operator_catalog::concepts::columns::schema::DeclaredFieldIndex;
use crate::operator_catalog::concepts::select_execution::schema::ProjectionKey;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::{AntijoinArguments, OperatorCall};
use crate::prepare::types::PreparedNode;
use crate::prepare::types::{
    BoundNode, Consumers, FaultRisk, PreparedProgram, ProbeReachability, Producer, StepScope,
};
use crate::run::types::{FileBuffers, NodeRows, RunPhase};
use crate::steps::types::NodeAddress;
use crate::steps::types::{PlanNodeId, SourceOrdinal};
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use instrumentation::Instruments;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{CellKind, RowCount};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Resolve a key column through supported producer shapes.
fn form<'a>(
    program: &PreparedProgram,
    node: &'a BoundNode,
    column: ColumnNumber,
) -> Option<Form<'a>> {
    match (&node.call, &node.binding.as_deref()?.as_ref().data) {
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
                    && crate::prepare::concepts::subgraph::service::equijoin_partner_column(
                        bound,
                        term.source,
                        term.column,
                    )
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

/// Read-only view of the current worker when deciding whether to probe.
pub(super) struct KeyedService<'work, I, S: Tables, Q> {
    /// Worker recorder.
    kit: &'work I,
    /// Current materializations and protected nodes.
    buffers: &'work FileBuffers<S>,
    /// Selected closed-partition reader for this frame.
    partitions: Q,
}
impl<'work, I: Instruments, S: Tables, Q: PartitionProbeServicePort> KeyedService<'work, I, S, Q> {
    /// Reuse the active materializations without taking an exclusive borrow.
    pub(super) const fn new(kit: &'work I, buffers: &'work FileBuffers<S>, partitions: Q) -> Self {
        Self {
            kit,
            buffers,
            partitions,
        }
    }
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
        if node.profile.probe_reachable != ProbeReachability::HeavyPartition
            || node.profile.subgraph_weight.0 < PAIR_PROBE_MIN_WEIGHT
        {
            return Ok(ProbeEligibility::Skip);
        }
        if driver_count <= DIRECT_PROBE_MAX_DRIVER_ROWS
            && self
                .pair_probe_target(program, phase, target_id, target_col, driver_rows)?
                .is_some()
        {
            return Ok(ProbeEligibility::Eligible);
        }
        if let PartitionLookup::Ready(entry) =
            self.partitions
                .lookup(program, phase, target_id, target_col, driver_rows)
            && entry.subgraph_nodes.len()
                >= crate::prepare::concepts::subgraph::service::HEAVY_PARTITION_MIN_NODES
        {
            Ok(ProbeEligibility::Eligible)
        } else {
            Ok(ProbeEligibility::Skip)
        }
    }
}
impl<I: Instruments, S: Tables, Q: PartitionProbeServicePort> KeyedServicePort<S>
    for KeyedService<'_, I, S, Q>
{
    /// Check whether the right side of an antijoin admits keyed restriction for `left`.
    fn probe_target<'a>(
        &self,
        program: &'a PreparedProgram,
        phase: &RunPhase<'_>,
        owner: PlanNodeId,
        arguments: &AntijoinArguments,
        left: &S::Table,
    ) -> Result<Option<ProbeTarget<'a, S>>, OperatorFault> {
        let Some(parent) = program.as_ref().nodes.get(NodeAddress::from(owner).0) else {
            return Err(OperatorFault::MissingInput);
        };
        let (Some(left_name), Some(right_name), Some(Producer::Node(id)), RunPhase::File(_)) = (
            arguments.left_on.first(),
            arguments.right_on.first(),
            parent.producers.get(1),
            phase,
        ) else {
            return Ok(None);
        };
        let Some(producer) = program.as_ref().nodes.get(NodeAddress::from(*id).0) else {
            return Err(OperatorFault::MissingInput);
        };
        if producer.consumers != Consumers::Single
            || producer.lifetime != StepScope::PerFile
            || producer.fault.is_some()
            || self.buffers.scratch.protected.contains(id)
            || !matches!(self.buffers.rows(*id), NodeRows::Absent)
        {
            return Ok(None);
        }
        let column = ColumnNumber::try_from(DeclaredFieldIndex(&producer.shape, right_name))?;
        let Some(form) = form(program, producer, column) else {
            return Ok(None);
        };
        let Some(left_shape) = parent.source_shapes.first() else {
            return Err(OperatorFault::MissingInput);
        };
        let key = ColumnNumber::try_from(DeclaredFieldIndex(left_shape, left_name))?;
        let keys = self.buffers.store.each_key(left, key);
        Ok(Some(ProbeTarget {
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
        selection: &Selection,
        partner: SourceOrdinal,
        source_shapes: &[Shape],
    ) -> Option<PairEquijoinColumns> {
        let Candidates::Pair { left, right } = selection.candidates else {
            return None;
        };
        let (kept_ord, kept_col, partner_col) = if usize::from(partner) == 0 {
            (1_usize, right, left)
        } else {
            (0_usize, left, right)
        };
        let kept_kind = source_shapes
            .get(kept_ord)
            .and_then(|shape| {
                shape
                    .as_ref()
                    .get(usize::try_from(u32::from(kept_col)).unwrap_or(usize::MAX))
            })
            .map(|col| col.kind)?;
        let partner_kind = source_shapes
            .get(usize::from(partner))
            .and_then(|shape| {
                shape
                    .as_ref()
                    .get(usize::try_from(u32::from(partner_col)).unwrap_or(usize::MAX))
            })
            .map(|col| col.kind)?;
        if kept_kind != partner_kind || kept_kind == CellKind::File {
            return None;
        }
        Some(PairEquijoinColumns {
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
    ) -> Result<Option<PairTarget<'a>>, OperatorFault> {
        if !matches!(phase, RunPhase::File(_)) {
            return Ok(None);
        }
        let Some(producer) = program.as_ref().nodes.get(NodeAddress::from(target_id).0) else {
            return Err(OperatorFault::MissingInput);
        };
        let consumer_ok = producer.consumers == Consumers::Single
            || (producer.consumers == Consumers::Shared
                && usize::from(producer.consumer_count)
                    <= crate::prepare::concepts::subgraph::service::SHARED_PROBE_MAX_CONSUMERS
                && producer.profile.subgraph_weight.0
                    >= crate::prepare::concepts::subgraph::service::SHARED_PROBE_MIN_WEIGHT
                && usize::from(driver_rows)
                    <= crate::prepare::concepts::subgraph::service::SHARED_PROBE_MAX_DRIVER_ROWS);
        if !consumer_ok
            || producer.lifetime != StepScope::PerFile
            || producer.fault.is_some()
            || producer.profile.subgraph_may_fault != FaultRisk::Clean
            || self.buffers.scratch.protected.contains(&target_id)
            || !matches!(self.buffers.rows(target_id), NodeRows::Absent)
        {
            return Ok(None);
        }
        let Some(form) = form(program, producer, target_col) else {
            return Ok(None);
        };
        let supported = match form {
            Form::Anti(_) => true,
            Form::Select(_) => producer.producers.len() == 2,
            Form::Union(_) => false,
        };
        if !supported {
            return Ok(None);
        }
        Ok(Some(PairTarget {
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
