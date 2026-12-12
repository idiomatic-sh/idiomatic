//! Keyed antijoin right-side recognition and restricted union/antijoin helpers.
use super::schema::{AntiStep, Form, PendingAnti, ProbeTarget, RestrictedTarget, SelectedKey};
use crate::operator_catalog::collections::operators::antijoin::item::AntijoinArguments;
use crate::operator_catalog::collections::operators::{antijoin, select, union};
use crate::operator_catalog::concepts::arguments::types::CountMark;
use crate::operator_catalog::concepts::tokens::types::SourceOrdinal;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorCall;
use crate::prepare::concepts::steps::types::PlanNodeId;
use crate::prepare::types::{BoundNode, PreparedProgram, Producer, StepScope};
use crate::run::concepts::writers::service::{finish, gather_keys, output_shape, temporary_writer};
use crate::run::types::{FileBuffers, NodeRows, RunPhase, SourceSlot, WriterSlot};
use ryo_table::{ColumnNumber, StoredRead as _, TableRead, Tables};

/// Resolve a key column through supported producer shapes.
fn form<'a>(
    program: &PreparedProgram,
    node: &'a BoundNode,
    column: ColumnNumber,
) -> Option<Form<'a>> {
    use crate::kernels::concepts::recipe::types::BoundOperation;
    match (&node.call, &node.binding.as_deref()?.as_ref().data) {
        (OperatorCall::Select(arguments), BoundOperation::Select(bound))
            if arguments.count != CountMark::Counted
                && (1..=2).contains(&node.producers.len())
                && !node.producers.iter().any(|producer| {
                    matches!(producer, Producer::Node(id) if matches!(crate::prepare::service::call(program, *id), OperatorCall::Closure(_)))
                })
                && !matches!(node.producers.as_slice(), [Producer::Node(first), Producer::Node(other)] if first == other) =>
        {
            select::item::mapped(bound, column)
                .map(|term| Form::Select(SelectedKey { arguments, term }))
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
        || buffers
            .as_ref()
            .protected
            .get(crate::prepare::concepts::demands::service::plan_index(*id).0)
            == Some(&crate::run::types::Retention::Complete)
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
    let keys = buffers.as_ref().store.each_key(left, key);
    Ok(Some(ProbeTarget {
        id: *id,
        node: producer,
        form,
        column,
        keys,
    }))
}

/// Restrict both aligned union inputs before combining their retained rows.
pub(crate) fn finish_restricted_union<S>(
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
    let Some(&right_column) = mapping
        .get(usize::try_from(u32::from(column)).map_err(|_overflow| OperatorFault::ShapeMismatch)?)
    else {
        return Err(OperatorFault::ShapeMismatch);
    };
    let left = gather_keys(
        buffers,
        SourceSlot {
            node: id,
            input: 0.into(),
        },
        left_shape,
        lhs,
        column,
        keys.clone(),
    )?;
    let result = match gather_keys(
        buffers,
        SourceSlot {
            node: id,
            input: 1.into(),
        },
        right_shape,
        rhs,
        right_column,
        keys,
    ) {
        Ok(right) => {
            let state = buffers.as_mut();
            let combined = output_shape(&mut state.store, &mut state.prepared, id, &node.shape)
                .and_then(|prepared| {
                    let left_read = state.store.read(&left);
                    let right_read = state.store.read(&right);
                    union::item::union(
                        &mut state.store,
                        prepared,
                        &left_read,
                        &right_read,
                        mapping,
                        &mut state.numbers,
                    )
                });
            state.store.release(right);
            combined
        }
        Err(fault) => Err(fault),
    };
    buffers.as_mut().store.release(left);
    result.map(Some)
}

/// Gather the restricted left table for a nested antijoin if keys are smaller than `whole`.
pub(crate) fn gather_anti_left<S>(
    buffers: &mut FileBuffers<S>,
    id: PlanNodeId,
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
    let left = gather_keys(
        buffers,
        SourceSlot {
            node: id,
            input: 0.into(),
        },
        left_shape,
        whole,
        column,
        keys,
    )?;
    Ok(Some(left))
}

/// Complete a nested restricted antijoin once its right reader is available.
pub(crate) fn finish_restricted_anti<S>(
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
    let left_read = buffers.as_ref().store.read(left);
    let mut writer = temporary_writer(
        buffers,
        WriterSlot::Output(id),
        &node.shape,
        left_read.rows(),
    )?;
    let outcome = antijoin::item::run(
        args,
        &left_read,
        right,
        left_shape,
        right_shape,
        &mut writer,
    );
    finish(&mut buffers.as_mut().store, writer, outcome)
}

/// Complete a nested restricted antijoin against an owned right table, releasing that right table.
pub(crate) fn finish_restricted_anti_owned<S>(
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
        let right_read = buffers.as_ref().store.read(&right);
        finish_restricted_anti(buffers, id, node, args, left, &right_read)
    };
    buffers.as_mut().store.release(right);
    outcome
}

/// Gather the restricted table for one select input using already-opened readers (zero extra `read`).
pub(crate) fn gather_select_input<S>(
    buffers: &mut FileBuffers<S>,
    id: PlanNodeId,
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
    gather_keys(
        buffers,
        SourceSlot {
            node: id,
            input: term.source,
        },
        shape,
        selected,
        term.column,
        keys,
    )
    .map(Some)
}

/// Gather a nested antijoin's restricted left input and push it onto `stack` when non-empty.
pub(crate) fn push_anti_frame<'a, S>(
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
    if usize::from(buffers.as_ref().store.read(&inner_left).rows()) == 0 {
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
        buffers.as_mut().store.release(frame.left);
    }
}

/// Complete one popped antijoin frame against either an owned restricted right table or a fallback reader,
/// releasing the frame's restricted left table and counting the producer node.
pub(crate) fn unwind_anti_frame<S>(
    buffers: &mut FileBuffers<S>,
    frame: PendingAnti<'_, S>,
    right_owned: Option<S::Table>,
    right_fallback: Option<&S::Reader<'_>>,
) -> Result<S::Table, OperatorFault>
where
    S: Tables,
{
    let next = match (right_owned, right_fallback) {
        (Some(inner_right), _) => finish_restricted_anti_owned(
            buffers,
            frame.id,
            frame.node,
            frame.args,
            &frame.left,
            inner_right,
        ),
        (None, Some(fallback)) => finish_restricted_anti(
            buffers,
            frame.id,
            frame.node,
            frame.args,
            &frame.left,
            fallback,
        ),
        (None, None) => Err(OperatorFault::MissingInput),
    };
    buffers.as_mut().store.release(frame.left);
    let table = next?;
    crate::run::service::counted(buffers, frame.id);
    Ok(table)
}

/// Complete a restricted union probe and transition into unwind.
pub(crate) fn apply_union_probe<'r, S>(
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
    let ans = finish_restricted_union(buffers, target, mapping, lhs, rhs)?;
    if ans.is_some() {
        crate::run::service::counted(buffers, id);
    }
    Ok(crate::kernels::concepts::execute::schema::AntiPhase::Unwind { current: ans })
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

/// Finish an antijoin against an owned restricted right table, always releasing `owned`.
pub(crate) fn finish_anti_owned<D, S, P, R>(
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
        let right = run.buffers.as_ref().store.read(&owned);
        crate::kernels::concepts::ordered_sets::service::finish_antijoin(
            run, node, args, left, &right,
        )
    };
    run.buffers.as_mut().store.release(owned);
    outcome
}

/// Open readers for every select input handle, substituting `filtered` at `source`.
pub(crate) fn open_restricted_readers<'a, S>(
    store: &'a S,
    handles: &'a [std::cell::OnceCell<S::Table>],
    source: SourceOrdinal,
    filtered: &'a S::Table,
) -> Vec<S::Reader<'a>>
where
    S: Tables,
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
