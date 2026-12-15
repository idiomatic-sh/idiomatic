//! Keyed antijoin right-side recognition and restricted union/antijoin helpers.
use super::schema::{
    AntiStep, Form, PairEquijoinColumns, PairTarget, PendingAnti, PendingPairFrame,
    ProbeEligibility, ProbeTarget, RestrictedTarget, SelectedKey,
};
use crate::kernels::concepts::antijoin_kernel::interface::AntijoinKernelServicePort as _;
use crate::kernels::concepts::keyed::interface::KeyedServicePort;
use crate::kernels::concepts::ordered_sets::interface::OrderedSetsServicePort as _;
use crate::kernels::concepts::paired_binding::interface::PairedBindingServicePort;
use crate::kernels::concepts::union_kernel::interface::UnionKernelServicePort as _;
use crate::operands::types::CountMark;
use crate::operator_catalog::collections::operators::select;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::AntijoinArguments;
use crate::operator_catalog::types::OperatorCall;
use crate::prepare::types::{BoundNode, PreparedProgram, Producer, StepScope};
use crate::run::concepts::writers::service::{
    ensure_output_slot, finish, gather_keys, temporary_writer,
};
use crate::run::types::{FileBuffers, NodeRows, RunPhase, WriterSlot};
use crate::steps::types::PlanNodeId;
use crate::steps::types::SourceOrdinal;
use ryo_table::{
    stored_read::interface::StoredReadServicePort as _, table::schema::ColumnNumber,
    table_read::interface::TableReadServicePort as TableRead,
    worker_tables::interface::WorkerTablesServicePort as Tables,
};

/// Resolve a key column through supported producer shapes.
fn form<'a>(
    program: &PreparedProgram,
    node: &'a BoundNode,
    column: ColumnNumber,
) -> Option<Form<'a>> {
    use crate::kernels::concepts::recipe::types::BoundOperation;
    use crate::operands::types::ProbeMark;
    match (&node.call, &node.binding.as_deref()?.as_ref().data) {
        (OperatorCall::Select(arguments), BoundOperation::Select(bound))
            if arguments.count != CountMark::Counted
                && (1..=2).contains(&node.producers.len())
                && !node.producers.iter().any(|producer| {
                    matches!(producer, Producer::Node(id) if matches!(crate::prepare::service::call(program, *id), OperatorCall::Closure(_)))
                })
                && !matches!(node.producers.as_slice(), [Producer::Node(first), Producer::Node(other)] if first == other) =>
        {
            let term = crate::operator_catalog::concepts::select_execution::service::mapped(bound, column)?;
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

/// Check whether the right side of an antijoin admits keyed restriction for `left`.
pub(crate) fn probe_target<'a, S>(
    program: &'a PreparedProgram,
    buffers: &FileBuffers<S>,
    phase: &RunPhase<'_>,
    owner: PlanNodeId,
    arguments: &AntijoinArguments,
    left: &S::Table,
) -> Result<Option<ProbeTarget<'a, S>>, OperatorFault>
where
    S: Tables,
{
    let Some(parent) = program
        .as_ref()
        .nodes
        .get(crate::prepare::concepts::demands::service::plan_index(owner).0)
    else {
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
    let Some(producer) = program
        .as_ref()
        .nodes
        .get(crate::prepare::concepts::demands::service::plan_index(*id).0)
    else {
        return Err(OperatorFault::MissingInput);
    };
    if producer.consumers != crate::prepare::types::Consumers::Single
        || producer.lifetime != StepScope::PerFile
        || producer.fault.is_some()
        || buffers.scratch.protected.contains(id)
        || !matches!(crate::run::service::rows(buffers, *id), NodeRows::Absent)
    {
        return Ok(None);
    }
    let column =
        crate::operator_catalog::concepts::columns::service::ordinal(&producer.shape, right_name)?;
    let Some(form) = form(program, producer, column) else {
        return Ok(None);
    };
    let Some(left_shape) = parent.source_shapes.first() else {
        return Err(OperatorFault::MissingInput);
    };
    let key = crate::operator_catalog::concepts::columns::service::ordinal(left_shape, left_name)?;
    let keys = buffers.store.each_key(left, key);
    Ok(Some(ProbeTarget {
        id: *id,
        node: producer,
        form,
        column,
        keys,
    }))
}

/// Gather the restricted left table for a nested antijoin if keys are smaller than `whole`.
fn gather_anti_left<S>(
    buffers: &mut FileBuffers<S>,
    _id: PlanNodeId,
    node: &BoundNode,
    column: ColumnNumber,
    keys: S::DistinctKeys,
    whole: &S::Reader<'_>,
) -> Result<Option<S::Table>, OperatorFault>
where
    S: Tables,
{
    let source_rows = usize::from(whole.rows());
    if source_rows != 0 && keys.len() >= source_rows {
        return Ok(None);
    }
    let [left_shape, _] = node.source_shapes.as_slice() else {
        return Err(OperatorFault::MissingInput);
    };
    let left = gather_keys(buffers, left_shape, whole, column, keys)?;
    Ok(Some(left))
}

/// Gather the restricted table for one select input using already-opened readers (zero extra `read`).
pub(crate) fn gather_select_input<S>(
    buffers: &mut FileBuffers<S>,
    _id: PlanNodeId,
    node: &BoundNode,
    term: select::types::ProjectedColumn,
    keys: S::DistinctKeys,
    readers: &[S::Reader<'_>],
) -> Result<Option<S::Table>, OperatorFault>
where
    S: Tables,
{
    let source = usize::from(term.source);
    let Some(source_rows) = readers
        .iter()
        .map(|reader| usize::from(reader.rows()))
        .min()
    else {
        return Err(OperatorFault::MissingInput);
    };
    if source_rows != 0 && keys.len() >= source_rows {
        return Ok(None);
    }
    let Some(selected) = readers.get(source) else {
        return Err(OperatorFault::MissingInput);
    };
    let Some(shape) = node.source_shapes.get(source) else {
        return Err(OperatorFault::MissingInput);
    };
    gather_keys(buffers, shape, selected, term.column, keys).map(Some)
}

/// Gather a nested antijoin's restricted left input and push it onto `stack` when non-empty.
fn push_anti_frame<'a, S>(
    buffers: &mut FileBuffers<S>,
    target: RestrictedTarget<'a, S>,
    inner_args: &'a AntijoinArguments,
    whole: &S::Reader<'_>,
    stack: &mut Vec<PendingAnti<'a, S>>,
) -> Result<AntiStep<S::Table>, OperatorFault>
where
    S: Tables,
{
    let RestrictedTarget {
        id,
        node,
        column,
        keys,
    } = target;
    let Some(inner_left) = gather_anti_left(buffers, id, node, column, keys, whole)? else {
        return Ok(AntiStep::Fallback);
    };
    if usize::from(buffers.store.read(&inner_left).rows()) == 0 {
        crate::run::service::counted(buffers, id);
        return Ok(AntiStep::Empty(inner_left));
    }
    stack.push(PendingAnti {
        id,
        node,
        args: inner_args,
        left: inner_left,
    });
    Ok(AntiStep::Pushed)
}

/// Release any remaining left tables on an unwound antijoin stack.
pub(crate) fn release_pending<S>(buffers: &mut FileBuffers<S>, stack: Vec<PendingAnti<'_, S>>)
where
    S: Tables,
{
    for frame in stack {
        buffers.store.release(frame.left);
    }
}

/// Complete one nested antijoin probe step and return the next `AntiPhase`.
pub(crate) fn apply_anti_probe<'r, S>(
    buffers: &mut FileBuffers<S>,
    target: RestrictedTarget<'r, S>,
    inner_args: &'r AntijoinArguments,
    whole: &S::Reader<'_>,
    stack: &mut Vec<PendingAnti<'r, S>>,
) -> Result<crate::kernels::concepts::execute::schema::AntiPhase<'r, S>, OperatorFault>
where
    S: Tables,
{
    use crate::kernels::concepts::execute::schema::AntiPhase;
    let id = target.id;
    Ok(
        match push_anti_frame(buffers, target, inner_args, whole, stack)? {
            AntiStep::Fallback => AntiPhase::Unwind { current: None },
            AntiStep::Empty(empty) => AntiPhase::Unwind {
                current: Some(empty),
            },
            AntiStep::Pushed => AntiPhase::Probe {
                owner: id,
                args: inner_args,
            },
        },
    )
}

/// Open readers for every select input handle, substituting `filtered` at `source`.
pub(crate) fn open_restricted_readers<'a, S>(
    store: &S,
    handles: &'a [std::cell::OnceCell<S::Table>],
    source: SourceOrdinal,
    filtered: &'a S::Table,
) -> Vec<S::Reader<'a>>
where
    S: Tables + 'a,
{
    let target = usize::from(source);
    let mut readers = Vec::with_capacity(handles.len());
    for (index, slot) in handles.iter().enumerate() {
        if index == target {
            readers.push(store.read(filtered));
        } else if let Some(tbl) = slot.get() {
            readers.push(store.read(tbl));
        } else {
            // Unpopulated slots are excluded from the restricted select inputs.
        }
    }
    readers
}

/// Resolve the backing `S::Table` for the primary input of a two-source `Select`, if owned or materialized.
pub(crate) fn primary_table<'a, S>(
    buffers: &'a FileBuffers<S>,
    node: &BoundNode,
    kept_ord: SourceOrdinal,
    slot: &'a std::cell::OnceCell<S::Table>,
) -> Option<&'a S::Table>
where
    S: Tables,
{
    if let Some(table) = slot.get() {
        return Some(table);
    }
    if let Some(Producer::Node(id)) = node.producers.get(usize::from(kept_ord))
        && let crate::run::types::NodeTable::Materialized(table) =
            crate::run::concepts::inputs::service::stored(buffers, *id)
    {
        return Some(table.as_ref());
    }
    None
}

/// Extract oriented non-`File` equijoin columns `(kept, partner)` for a two-source `Select`.
pub(crate) fn pair_equijoin_columns(
    selection: &select::types::Selection,
    partner: SourceOrdinal,
    source_shapes: &[ryo_table::table::schema::Shape],
) -> Option<PairEquijoinColumns> {
    let select::types::Candidates::Pair { left, right } = selection.candidates else {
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
    if kept_kind != partner_kind || kept_kind == ryo_table::table::types::CellKind::File {
        return None;
    }
    Some(PairEquijoinColumns {
        kept: kept_col,
        partner: partner_col,
    })
}

/// Check whether derived producer `target_id` supports keyed restriction on `target_col`.
pub(crate) fn pair_probe_target<'a, S>(
    program: &'a PreparedProgram,
    buffers: &FileBuffers<S>,
    phase: &RunPhase<'_>,
    target_id: PlanNodeId,
    target_col: ColumnNumber,
    driver_rows: ryo_table::table::types::RowCount,
) -> Result<Option<PairTarget<'a>>, OperatorFault>
where
    S: Tables,
{
    if !matches!(phase, RunPhase::File(_)) {
        return Ok(None);
    }
    let Some(producer) = program
        .as_ref()
        .nodes
        .get(crate::prepare::concepts::demands::service::plan_index(target_id).0)
    else {
        return Err(OperatorFault::MissingInput);
    };
    let consumer_ok = producer.consumers == crate::prepare::types::Consumers::Single
        || (producer.consumers == crate::prepare::types::Consumers::Shared
            && usize::from(producer.consumer_count)
                <= crate::prepare::concepts::subgraph::service::SHARED_PROBE_MAX_CONSUMERS
            && producer.profile.subgraph_weight.0
                >= crate::prepare::concepts::subgraph::service::SHARED_PROBE_MIN_WEIGHT
            && usize::from(driver_rows)
                <= crate::prepare::concepts::subgraph::service::SHARED_PROBE_MAX_DRIVER_ROWS);
    if !consumer_ok
        || producer.lifetime != StepScope::PerFile
        || producer.fault.is_some()
        || producer.profile.subgraph_may_fault != crate::prepare::types::FaultRisk::Clean
        || buffers.scratch.protected.contains(&target_id)
        || !matches!(
            crate::run::service::rows(buffers, target_id),
            NodeRows::Absent
        )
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

/// Minimum static subgraph weight required before attempting two-source `Select` keyed pushdown.
pub(crate) const PAIR_PROBE_MIN_WEIGHT: u16 = 48;

/// Decide cheaply whether `(target_id, target_col)` merits keyed pushdown for `driver_rows`.
fn probe_decision<S>(
    program: &PreparedProgram,
    buffers: &FileBuffers<S>,
    phase: &RunPhase<'_>,
    target_id: PlanNodeId,
    target_col: ColumnNumber,
    driver_rows: ryo_table::table::types::RowCount,
) -> Result<ProbeEligibility, OperatorFault>
where
    S: Tables,
{
    const DIRECT_PROBE_MAX_DRIVER_ROWS: usize = 64;
    const SUBGRAPH_MAX_DRIVER_ROWS: usize = 128;
    let driver_count = usize::from(driver_rows);
    if driver_count > SUBGRAPH_MAX_DRIVER_ROWS {
        return Ok(ProbeEligibility::Skip);
    }
    let Some(node) = program
        .as_ref()
        .nodes
        .get(crate::prepare::concepts::demands::service::plan_index(target_id).0)
    else {
        return Err(OperatorFault::MissingInput);
    };
    if node.profile.probe_reachable != crate::prepare::types::ProbeReachability::HeavyPartition
        || node.profile.subgraph_weight.0 < PAIR_PROBE_MIN_WEIGHT
    {
        return Ok(ProbeEligibility::Skip);
    }
    if driver_count <= DIRECT_PROBE_MAX_DRIVER_ROWS
        && pair_probe_target(program, buffers, phase, target_id, target_col, driver_rows)?.is_some()
    {
        return Ok(ProbeEligibility::Eligible);
    }
    if let Some(entry) =
        crate::kernels::concepts::subgraph::service::lookup_partition_subgraph_entry(
            program,
            buffers,
            phase,
            target_id,
            target_col,
            driver_rows,
        )
        && entry.subgraph_nodes.len()
            >= crate::prepare::concepts::subgraph::service::HEAVY_PARTITION_MIN_NODES
    {
        Ok(ProbeEligibility::Eligible)
    } else {
        Ok(ProbeEligibility::Skip)
    }
}

/// Materialize a fresh empty temporary table with `shape` for `id` without touching memo slots.
pub(crate) fn empty_table_of<S>(
    buffers: &mut FileBuffers<S>,
    id: PlanNodeId,
    shape: &ryo_table::table::schema::Shape,
) -> Result<S::Table, OperatorFault>
where
    S: Tables,
{
    use ryo_table::table_write::interface::TableWriteServicePort as _;
    Ok(temporary_writer(buffers, WriterSlot::Output(id), shape, 0.into())?.finish())
}

/// Release all owned restricted tables held in `stack` during abort cleanup.
pub(crate) fn release_pending_pairs<S>(
    buffers: &mut FileBuffers<S>,
    stack: Vec<PendingPairFrame<'_, S>>,
) where
    S: Tables,
{
    for frame in stack {
        match frame {
            PendingPairFrame::Select {
                filtered_source, ..
            } => buffers.store.release(filtered_source),
            PendingPairFrame::Anti { filtered_left, .. } => {
                buffers.store.release(filtered_left);
            }
        }
    }
}

impl<Owner: ObservationServicePort + PairedBindingServicePort> KeyedServicePort for Owner {
    fn pair_probe_eligibility<S>(
        &self,
        program: &PreparedProgram,
        buffers: &FileBuffers<S>,
        phase: &RunPhase<'_>,
        target_id: PlanNodeId,
        target_col: ColumnNumber,
        driver_rows: ryo_table::table::types::RowCount,
    ) -> Result<ProbeEligibility, OperatorFault>
    where
        S: Tables,
    {
        use instrumentation::Instruments as _;
        let kit = self.operation_observer();
        let point = concat!(module_path!(), stringify!(::pair_probe_eligibility)).into();
        let start = kit.enter(point);
        let answer = probe_decision(program, buffers, phase, target_id, target_col, driver_rows);
        let outcome = match &answer {
            Ok(ProbeEligibility::Eligible) => stringify!(Eligible),
            Ok(ProbeEligibility::Skip) => stringify!(Skip),
            Err(_fault) => stringify!(Failed),
        };
        kit.outcome(point, outcome.into());
        kit.leave(start, &[]);
        answer
    }

    /// Restrict both aligned union inputs before combining their retained rows.
    fn finish_restricted_union<S>(
        &self,
        buffers: &mut FileBuffers<S>,
        target: RestrictedTarget<'_, S>,
        mapping: &[ColumnNumber],
        lhs: &S::Reader<'_>,
        rhs: &S::Reader<'_>,
    ) -> Result<Option<S::Table>, OperatorFault>
    where
        S: Tables,
    {
        let RestrictedTarget {
            id,
            node,
            column,
            keys,
        } = target;
        let source_rows = usize::from(lhs.rows()).saturating_add(usize::from(rhs.rows()));
        if source_rows != 0 && keys.len() >= source_rows {
            return Ok(None);
        }
        let [left_shape, right_shape] = node.source_shapes.as_slice() else {
            return Err(OperatorFault::MissingInput);
        };
        let Some(&right_column) = mapping.get(
            usize::try_from(u32::from(column)).map_err(|_overflow| OperatorFault::ShapeMismatch)?,
        ) else {
            return Err(OperatorFault::ShapeMismatch);
        };
        let left = gather_keys(buffers, left_shape, lhs, column, keys.clone())?;
        let result = match gather_keys(buffers, right_shape, rhs, right_column, keys) {
            Ok(right) => {
                let state = &mut buffers.scratch;
                let slot = ensure_output_slot(
                    &mut buffers.store,
                    state,
                    WriterSlot::Output(id),
                    &node.shape,
                );
                let combined = state
                    .prepared_shapes
                    .get(slot.0)
                    .ok_or(OperatorFault::NotRun)
                    .and_then(|prepared| {
                        use crate::operator_catalog::collections::operators::union::types::{
                            UnionColumns, UnionSource,
                        };
                        let sources = [
                            UnionSource {
                                input: 0.into(),
                                reader: buffers.store.read(&left),
                            },
                            UnionSource {
                                input: 1.into(),
                                reader: buffers.store.read(&right),
                            },
                        ];
                        self.union(
                            &mut buffers.store,
                            prepared,
                            &sources,
                            UnionColumns::Restricted(mapping),
                            &mut state.numbers,
                        )
                    });
                buffers.store.release(right);
                combined
            }
            Err(fault) => Err(fault),
        };
        buffers.store.release(left);
        result.map(Some)
    }
    /// Complete a nested restricted antijoin once its right reader is available.
    fn finish_restricted_anti<S>(
        &self,
        buffers: &mut FileBuffers<S>,
        id: PlanNodeId,
        node: &BoundNode,
        args: &AntijoinArguments,
        left: &S::Table,
        right: &impl TableRead,
    ) -> Result<S::Table, OperatorFault>
    where
        S: Tables,
    {
        let [left_shape, right_shape] = node.source_shapes.as_slice() else {
            return Err(OperatorFault::MissingInput);
        };
        let left_read = buffers.store.read(left);
        let mut writer = temporary_writer(
            buffers,
            WriterSlot::Output(id),
            &node.shape,
            left_read.rows(),
        )?;
        let outcome = self.paired(&left_read, right, [], &mut writer).antijoin(
            args,
            crate::operator_catalog::collections::operators::antijoin::types::AntijoinShapes {
                left: left_shape,
                right: right_shape,
            },
            crate::operands::types::FileDomain::General.into(),
        );
        finish(&mut buffers.store, writer, outcome)
    }
    /// Complete a nested restricted antijoin against an owned right table, releasing that right table.
    fn finish_restricted_anti_owned<S>(
        &self,
        buffers: &mut FileBuffers<S>,
        id: PlanNodeId,
        node: &BoundNode,
        args: &AntijoinArguments,
        left: &S::Table,
        right: S::Table,
    ) -> Result<S::Table, OperatorFault>
    where
        S: Tables,
    {
        let outcome = {
            let right_read = buffers.store.read(&right);
            self.finish_restricted_anti(buffers, id, node, args, left, &right_read)
        };
        buffers.store.release(right);
        outcome
    }
    /// Complete one popped antijoin frame against either an owned restricted right table or a fallback reader,
    /// releasing the frame's restricted left table and counting the producer node.
    fn unwind_anti_frame<S>(
        &self,
        buffers: &mut FileBuffers<S>,
        frame: PendingAnti<'_, S>,
        right_owned: Option<S::Table>,
        right_fallback: Option<&S::Reader<'_>>,
    ) -> Result<S::Table, OperatorFault>
    where
        S: Tables,
    {
        let next = match (right_owned, right_fallback) {
            (Some(inner_right), _) => self.finish_restricted_anti_owned(
                buffers,
                frame.id,
                frame.node,
                frame.args,
                &frame.left,
                inner_right,
            ),
            (None, Some(fallback)) => self.finish_restricted_anti(
                buffers,
                frame.id,
                frame.node,
                frame.args,
                &frame.left,
                fallback,
            ),
            (None, None) => Err(OperatorFault::MissingInput),
        };
        buffers.store.release(frame.left);
        let table = next?;
        crate::run::service::counted(buffers, frame.id);
        Ok(table)
    }
    /// Complete a restricted union probe and transition into unwind.
    fn apply_union_probe<'r, S>(
        &self,
        buffers: &mut FileBuffers<S>,
        target: RestrictedTarget<'r, S>,
        mapping: &[ColumnNumber],
        lhs: &S::Reader<'_>,
        rhs: &S::Reader<'_>,
    ) -> Result<crate::kernels::concepts::execute::schema::AntiPhase<'r, S>, OperatorFault>
    where
        S: Tables,
    {
        let id = target.id;
        let ans = self.finish_restricted_union(buffers, target, mapping, lhs, rhs)?;
        if ans.is_some() {
            crate::run::service::counted(buffers, id);
        }
        Ok(crate::kernels::concepts::execute::schema::AntiPhase::Unwind { current: ans })
    }
    /// Finish an antijoin against an owned restricted right table, always releasing `owned`.
    fn finish_anti_owned<D, S, P, R>(
        &self,
        run: &mut crate::kernels::types::Evaluation<'_, D, S, P, R>,
        node: &BoundNode,
        args: &AntijoinArguments,
        left: &S::Reader<'_>,
        owned: S::Table,
    ) -> Result<(), OperatorFault>
    where
        S: Tables,
        P: crate::run::interface::PlanInputs<S>,
    {
        let outcome = {
            let right = run.buffers.store.read(&owned);
            self.finish_antijoin(run, node, args, left, &right, Some(&owned))
        };
        run.buffers.store.release(owned);
        outcome
    }
    /// Complete a restricted antijoin using `node`'s file-domain elision guarantee.
    fn finish_restricted_anti_elided<S>(
        &self,
        buffers: &mut FileBuffers<S>,
        id: PlanNodeId,
        node: &BoundNode,
        args: &AntijoinArguments,
        left: &S::Table,
        right: &impl TableRead,
    ) -> Result<S::Table, OperatorFault>
    where
        S: Tables,
    {
        let [left_shape, right_shape] = node.source_shapes.as_slice() else {
            return Err(OperatorFault::MissingInput);
        };
        let left_read = buffers.store.read(left);
        let mut writer = temporary_writer(
            buffers,
            WriterSlot::Output(id),
            &node.shape,
            left_read.rows(),
        )?;
        let outcome = self.paired(&left_read, right, [], &mut writer).antijoin(
            args,
            crate::operator_catalog::collections::operators::antijoin::types::AntijoinShapes {
                left: left_shape,
                right: right_shape,
            },
            node.profile.file_domain.into(),
        );
        finish(&mut buffers.store, writer, outcome)
    }
}
