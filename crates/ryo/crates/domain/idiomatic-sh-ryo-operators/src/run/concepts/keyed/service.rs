//! A single consumer can ask a producer for a set of keys without populating its full-result slot.
use crate::compare::interface::Compare;
use crate::kernels::interface::Kernels;
use crate::operator_catalog::collections::operators::antijoin::item::AntijoinArguments;
use crate::operator_catalog::collections::operators::select::types::SelectArguments;
use crate::operator_catalog::collections::operators::{antijoin, select, union};
use crate::operator_catalog::concepts::arguments::types::CountMark;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorCall;
use crate::prepare::concepts::steps::types::PlanNodeId;
use crate::prepare::types::PreparedProgram;
use crate::prepare::types::StepScope;
use crate::prepare::types::{BoundNode, Producer};
use crate::run::concepts::inputs::service::read_source;
use crate::run::concepts::resources::interface::Resources;
use crate::run::concepts::writers::service::{finish, gather_keys, output_shape, temporary_writer};
use crate::run::interface::PlanInputs;
use crate::run::service::RunService;
use crate::run::types::{NodeRows, RunPhase, SourceSlot, WriterSlot};
use crate::stops::interface::Stops;

use instrumentation::Instruments;
use ryo_table::{ColumnNumber, StoredRead as _, Tables};

/// Build the right of an antijoin only for sorted distinct left keys when the producing operation
/// admits it. The iterator belongs to the store and outlives the borrow of the left reader.
pub(crate) fn anti_right<'t, S, K, T, I, P, R>(
    run: &mut crate::kernels::types::Evaluation<'_, RunService<K, T, I>, S, P, R>,
    owner: PlanNodeId,
    arguments: &AntijoinArguments,
    left: &S::Table,
    compare: &impl Compare,
    slot: &'t std::cell::OnceCell<S::Table>,
) -> Result<S::Reader<'t>, OperatorFault>
where
    S: Tables + 't,
    K: Kernels<S>,
    T: Stops<S>,
    I: Instruments,
    P: PlanInputs<S>,
    R: Resources,
{
    let parent = run
        .program
        .as_ref()
        .nodes
        .get(crate::prepare::schema::plan_index(owner).0)
        .ok_or(OperatorFault::MissingInput)?;
    if let (Some(left_name), Some(right_name), Some(Producer::Node(id)), RunPhase::File(_)) = (
        arguments.left_on.first(),
        arguments.right_on.first(),
        parent.producers.get(1),
        run.inputs.phase(),
    ) {
        let producer = run
            .program
            .as_ref()
            .nodes
            .get(crate::prepare::schema::plan_index(*id).0)
            .ok_or(OperatorFault::MissingInput)?;
        if producer.consumers == crate::prepare::types::Consumers::Single
            && producer.lifetime == StepScope::PerFile
            && producer.fault.is_none()
            && run
                .buffers
                .as_ref()
                .protected
                .get(crate::prepare::schema::plan_index(*id).0)
                != Some(&crate::run::types::Retention::Complete)
            && matches!(
                crate::run::service::rows(run.buffers, *id),
                NodeRows::Absent
            )
        {
            let column =
                crate::kernels::concepts::columns::schema::ordinal(&producer.shape, right_name)?;
            if let Some(form) = form(run.program, producer, column) {
                let key = crate::kernels::concepts::columns::schema::ordinal(
                    parent
                        .source_shapes
                        .first()
                        .ok_or(OperatorFault::MissingInput)?,
                    left_name,
                )?;
                let keys = run.buffers.as_ref().store.each_key(left, key);
                let answer = restricted(run, *id, form, column, keys, compare)?;
                if let Some(answer) = answer {
                    run.buffers.as_mut().temporaries.push(answer.clone());
                    return crate::run::schema::read_held(
                        &run.buffers.as_ref().store,
                        slot,
                        answer,
                    );
                }
            }
        }
    }
    read_source(run, owner, 1.into(), slot)
}

/// A supported way to evaluate a producer for the requested keys.
#[derive(Clone, Copy)]
enum Form<'a> {
    /// Evaluate a mapped projection over one restricted source.
    Select(SelectedKey<'a>),
    /// Restrict corresponding columns of both inputs.
    Union(&'a [ColumnNumber]),
    /// Restrict the retained left rows of the nested antijoin.
    Anti(&'a AntijoinArguments),
}

/// A key read pushed through the original projection into a single input column.
#[derive(Clone, Copy)]
struct SelectedKey<'a> {
    /// The primary selection, still responsible for its complete predicate and emitted rows.
    arguments: &'a SelectArguments,
    /// Which source supplies the requested result column.
    term: select::types::ProjectedColumn,
}

/// Resolve a key column through supported producer shapes.
fn form<'a>(
    program: &PreparedProgram,
    node: &'a BoundNode,
    column: ColumnNumber,
) -> Option<Form<'a>> {
    use crate::kernels::concepts::recipe::types::BoundOperation;
    match (&node.call, &node.binding.as_deref()?.as_ref().data) {
        (OperatorCall::Select(arguments),BoundOperation::Select(bound)) if arguments.count != CountMark::Counted
            && (1..=2).contains(&node.producers.len())
            && !node.producers.iter().any(|producer| matches!(producer,Producer::Node(id) if matches!(crate::prepare::service::call(program,*id),OperatorCall::Closure(_))))
            && !matches!(node.producers.as_slice(), [Producer::Node(first),Producer::Node(other)] if first == other) =>
            select::item::mapped(bound, column).map(|term| Form::Select(SelectedKey { arguments, term })),
        (OperatorCall::Union(_),BoundOperation::Columns(mapping)) => Some(Form::Union(mapping)),
        (OperatorCall::Antijoin(arguments),_) => Some(Form::Anti(arguments)),
        _ => None,
    }
}

/// Evaluate one producer for sorted distinct keys when that saves a whole-table read.
fn restricted<S, K, T, I, P, R>(
    run: &mut crate::kernels::types::Evaluation<'_, RunService<K, T, I>, S, P, R>,
    id: PlanNodeId,
    form: Form<'_>,
    column: ColumnNumber,
    keys: S::DistinctKeys,
    compare: &impl Compare,
) -> Result<Option<S::Table>, OperatorFault>
where
    S: Tables,
    K: Kernels<S>,
    T: Stops<S>,
    I: Instruments,
    P: PlanInputs<S>,
    R: Resources,
{
    let node = run
        .program
        .as_ref()
        .nodes
        .get(crate::prepare::schema::plan_index(id).0)
        .ok_or(OperatorFault::MissingInput)?;
    let answer = match form {
        Form::Union(mapping) => restricted_union(run, id, node, mapping, column, keys)?,
        Form::Anti(args) => {
            let slot = std::cell::OnceCell::new();
            let whole = read_source(run, id, 0.into(), &slot)?;
            let source_rows = usize::from(whole.rows());
            if source_rows != 0 && keys.len() >= source_rows {
                return Ok(None);
            }
            let [left_shape, right_shape] = node.source_shapes.as_slice() else {
                return Err(OperatorFault::MissingInput);
            };
            let left = gather_keys(
                run.buffers,
                SourceSlot {
                    node: id,
                    input: 0.into(),
                },
                left_shape,
                &whole,
                column,
                keys,
            )?;
            let left_read = run.buffers.as_ref().store.read(&left);
            Some(if usize::from(left_read.rows()) == 0 {
                left
            } else {
                let result = (|| {
                    let right_slot = std::cell::OnceCell::new();
                    let right = anti_right(run, id, args, &left, compare, &right_slot)?;
                    let mut writer = temporary_writer(
                        run.buffers,
                        WriterSlot::Output(id),
                        &node.shape,
                        left_read.rows(),
                    )?;
                    let outcome = antijoin::item::run(
                        args,
                        &left_read,
                        &right,
                        left_shape,
                        right_shape,
                        &mut writer,
                    );
                    finish(&mut run.buffers.as_mut().store, writer, outcome)
                })();
                run.buffers.as_mut().store.release(left);
                result?
            })
        }
        Form::Select(selection) => restricted_select(run, id, node, selection, keys, compare)?,
    };
    if answer.is_some() {
        crate::run::schema::counted(run.buffers, id);
    }
    Ok(answer)
}

/// Restrict both aligned union inputs before combining their retained rows.
fn restricted_union<S, K, T, I, P, R>(
    run: &mut crate::kernels::types::Evaluation<'_, RunService<K, T, I>, S, P, R>,
    id: PlanNodeId,
    node: &BoundNode,
    mapping: &[ColumnNumber],
    column: ColumnNumber,
    keys: S::DistinctKeys,
) -> Result<Option<S::Table>, OperatorFault>
where
    S: Tables,
    K: Kernels<S>,
    T: Stops<S>,
    I: Instruments,
    P: PlanInputs<S>,
    R: Resources,
{
    let left_slot = std::cell::OnceCell::new();
    let right_slot = std::cell::OnceCell::new();
    let lhs = read_source(run, id, 0.into(), &left_slot)?;
    let rhs = read_source(run, id, 1.into(), &right_slot)?;
    let source_rows = usize::from(lhs.rows()).saturating_add(usize::from(rhs.rows()));
    if source_rows != 0 && keys.len() >= source_rows {
        return Ok(None);
    }
    let [left_shape, right_shape] = node.source_shapes.as_slice() else {
        return Err(OperatorFault::MissingInput);
    };
    let right_column = *mapping
        .get(usize::try_from(u32::from(column)).map_err(|_overflow| OperatorFault::ShapeMismatch)?)
        .ok_or(OperatorFault::ShapeMismatch)?;
    let left = gather_keys(
        run.buffers,
        SourceSlot {
            node: id,
            input: 0.into(),
        },
        left_shape,
        &lhs,
        column,
        keys.clone(),
    )?;
    let result = (|| {
        let right = gather_keys(
            run.buffers,
            SourceSlot {
                node: id,
                input: 1.into(),
            },
            right_shape,
            &rhs,
            right_column,
            keys,
        )?;
        let state = run.buffers.as_mut();
        let result = output_shape(&mut state.store, &mut state.prepared, id, &node.shape).and_then(
            |prepared| {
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
            },
        );
        state.store.release(right);
        result
    })();
    run.buffers.as_mut().store.release(left);
    result.map(Some)
}

/// Read the eligible select through only the source rows whose indexed key was requested.
fn restricted_select<S, K, T, I, P, R>(
    run: &mut crate::kernels::types::Evaluation<'_, RunService<K, T, I>, S, P, R>,
    id: PlanNodeId,
    node: &BoundNode,
    selection_key: SelectedKey<'_>,
    keys: S::DistinctKeys,
    compare: &impl Compare,
) -> Result<Option<S::Table>, OperatorFault>
where
    S: Tables,
    K: Kernels<S>,
    T: Stops<S>,
    I: Instruments,
    P: PlanInputs<S>,
    R: Resources,
{
    let SelectedKey {
        arguments: args,
        term,
    } = selection_key;
    let source = usize::from(term.source);
    let filtered;
    let handles = std::iter::repeat_with(std::cell::OnceCell::new)
        .take(node.producers.len())
        .collect::<Vec<_>>();
    let mut readers = handles
        .iter()
        .enumerate()
        .map(|(ordinal, slot)| read_source(run, id, ordinal.into(), slot))
        .collect::<Result<Vec<_>, _>>()?;
    let source_rows = readers
        .iter()
        .map(|reader| usize::from(reader.rows()))
        .min()
        .ok_or(OperatorFault::MissingInput)?;
    if source_rows != 0 && keys.len() >= source_rows {
        return Ok(None);
    }
    let step = crate::run::concepts::inputs::service::worker_step(
        crate::run::service::kernels_of(run.driver),
        run.program,
        id,
        run.buffers,
        run.inputs,
        run.resources,
    )?;
    let crate::kernels::concepts::recipe::types::BoundOperation::Select(selection) =
        &step.as_ref().as_ref().data
    else {
        return Err(OperatorFault::WrongOperation);
    };
    let selected = readers.get_mut(source).ok_or(OperatorFault::MissingInput)?;
    filtered = gather_keys(
        run.buffers,
        SourceSlot {
            node: id,
            input: term.source,
        },
        node.source_shapes
            .get(source)
            .ok_or(OperatorFault::MissingInput)?,
        selected,
        term.column,
        keys,
    )?;
    *selected = run.buffers.as_ref().store.read(&filtered);
    let room = selected.rows();
    let result = (|| {
        let mut writer = crate::run::concepts::writers::service::writer(run.buffers, id, room)?;
        let state = run.buffers.as_mut();
        let outcome = select::item::run(
            selection,
            args,
            &readers,
            run.resources,
            compare,
            &mut writer,
            &mut state.projected,
        );
        finish(&mut state.store, writer, outcome)
    })();
    drop(readers);
    run.buffers.as_mut().store.release(filtered);
    result.map(Some)
}
