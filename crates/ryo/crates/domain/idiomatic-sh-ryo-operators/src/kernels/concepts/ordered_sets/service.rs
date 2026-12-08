//! Execute ordered-pair and set-algebra kernels on worker buffers.
use crate::kernels::interface::Kernels;
use crate::operator_catalog::collections::operators;
use crate::operator_catalog::collections::operators::as_of::item::AsOfArguments;
use crate::operator_catalog::collections::operators::ordered_match::item::OrderedMatchArguments;
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::types::BoundNode;
use crate::run::concepts::inputs::service::read_input;
use crate::run::concepts::resources::interface::Resources;
use crate::run::concepts::writers::service::writer;
use crate::run::interface::PlanInputs;
use crate::run::schema::publish;
use crate::run::service::RunService;
use crate::stops::interface::Stops;

use instrumentation::Instruments;
use ryo_table::StoredRead as _;
use ryo_table::TableWrite as _;
use ryo_table::Tables;

/// Pair rows at their nearest eligible positions.
pub(crate) fn as_of<S, P>(
    run: &mut crate::kernels::types::Evaluation<
        '_,
        RunService<impl Kernels<S>, impl Stops<S>, impl Instruments>,
        S,
        P,
        impl Resources,
    >,
    node: &BoundNode,
    arguments: &AsOfArguments,
) -> Result<(), OperatorFault>
where
    S: Tables,
    P: PlanInputs<S>,
{
    let shapes = &node.source_shapes;
    let result = {
        let left = crate::run::concepts::inputs::service::primary(run, 0.into())?;
        let right = read_input(run, 1.into(), &run.frame_slots[1])?;
        let mut out = writer(run.buffers, run.node, left.rows())?;
        operators::ordered_match::item::run(
            &operators::ordered_match::types::Input {
                rows: &left,
                shape: shapes.first().ok_or(OperatorFault::ShapeMismatch)?,
                keys: &arguments.left_on,
                order: &arguments.left_order,
            },
            &operators::ordered_match::types::Input {
                rows: &right,
                shape: shapes.get(1).ok_or(OperatorFault::ShapeMismatch)?,
                keys: &arguments.right_on,
                order: &arguments.right_order,
            },
            &arguments.output,
            operators::ordered_match::item::Pairing::Nearest(arguments.bound),
            run.excluded,
            &mut out,
        )?;
        out.finish()
    };
    publish(run, result);
    Ok(())
}

/// Publish consumed pairs of ordered input rows.
pub(crate) fn ordered_match<S, P>(
    run: &mut crate::kernels::types::Evaluation<
        '_,
        RunService<impl Kernels<S>, impl Stops<S>, impl Instruments>,
        S,
        P,
        impl Resources,
    >,
    node: &BoundNode,
    arguments: &OrderedMatchArguments,
) -> Result<(), OperatorFault>
where
    S: Tables,
    P: PlanInputs<S>,
{
    let shapes = &node.source_shapes;
    let result = {
        let left = crate::run::concepts::inputs::service::primary(run, 0.into())?;
        let right = read_input(run, 1.into(), &run.frame_slots[1])?;
        let mut out = writer(run.buffers, run.node, left.rows())?;
        operators::ordered_match::item::run(
            &operators::ordered_match::types::Input {
                rows: &left,
                shape: shapes.first().ok_or(OperatorFault::ShapeMismatch)?,
                keys: &arguments.left_on,
                order: &arguments.left_order,
            },
            &operators::ordered_match::types::Input {
                rows: &right,
                shape: shapes.get(1).ok_or(OperatorFault::ShapeMismatch)?,
                keys: &arguments.right_on,
                order: &arguments.right_order,
            },
            &arguments.output,
            operators::ordered_match::item::Pairing::Consume(run.resources.symbols()),
            None,
            &mut out,
        )?;
        out.finish()
    };
    publish(run, result);
    Ok(())
}

use crate::compare::interface::Compare;
use crate::kernels::concepts::recipe::types::{BoundOperation, StepRecipe};
use crate::operator_catalog::collections::operators::antijoin::item::AntijoinArguments;
use crate::operator_catalog::collections::operators::difference::item::SetArguments;
use crate::operator_catalog::concepts::columns::service::position;
use crate::run::types::NodeTable;

/// Write the rows encoded in the shared literal recipe.
pub(crate) fn rows<S, P>(
    run: &mut crate::kernels::types::Evaluation<
        '_,
        RunService<impl Kernels<S>, impl Stops<S>, impl Instruments>,
        S,
        P,
        impl Resources,
    >,
    step: &StepRecipe,
) -> Result<(), OperatorFault>
where
    S: Tables,
    P: PlanInputs<S>,
{
    let result = {
        let BoundOperation::Rows(rows) = &step.data else {
            return Err(OperatorFault::Unbound);
        };
        let mut out = writer(run.buffers, run.node, rows.len().into())?;
        for row in rows {
            crate::kernels::concepts::columns::schema::append(
                &mut out,
                row.len().into(),
                |_| ryo_table::CellKind::Symbol,
                |column| {
                    usize::try_from(u32::from(column)).map_or_else(
                        |_| 0.into(),
                        |index| {
                            row.get(index)
                                .map_or_else(|| 0.into(), |id| u64::from(u32::from(*id)).into())
                        },
                    )
                },
            );
        }
        out.finish()
    };
    publish(run, result);
    Ok(())
}

/// Combine the two inputs with aligned column names.
pub(crate) fn union<S, P>(
    run: &mut crate::kernels::types::Evaluation<
        '_,
        RunService<impl Kernels<S>, impl Stops<S>, impl Instruments>,
        S,
        P,
        impl Resources,
    >,
    step: &StepRecipe,
) -> Result<(), OperatorFault>
where
    S: Tables,
    P: PlanInputs<S>,
{
    let result = {
        let BoundOperation::Columns(columns) = &step.data else {
            return Err(OperatorFault::Unbound);
        };
        let left_handle = std::cell::OnceCell::new();
        let right_handle = std::cell::OnceCell::new();
        let left = read_input(run, 0.into(), &left_handle)?;
        let right = read_input(run, 1.into(), &right_handle)?;
        let state = run.buffers.as_mut();
        operators::union::item::union(
            &mut state.store,
            state
                .prepared
                .get(crate::prepare::schema::plan_index(run.node).0)
                .and_then(Option::as_ref)
                .ok_or(OperatorFault::NotRun)?,
            &left,
            &right,
            columns,
            &mut state.numbers,
        )?
    };
    publish(run, result);
    Ok(())
}

/// Test left rows for whole-row membership on the right.
pub(crate) fn membership<S, P>(
    run: &mut crate::kernels::types::Evaluation<
        '_,
        RunService<impl Kernels<S>, impl Stops<S>, impl Instruments>,
        S,
        P,
        impl Resources,
    >,
    step: &StepRecipe,
    arguments: &SetArguments,
    expected: ryo_table::RowHit,
) -> Result<(), OperatorFault>
where
    S: Tables,
    P: PlanInputs<S>,
{
    let BoundOperation::Columns(order) = &step.data else {
        return Err(OperatorFault::Unbound);
    };
    let result = {
        let left_position = position(&arguments.written_inputs, arguments.left)?;
        let right_position = position(&arguments.written_inputs, arguments.right)?;
        let right_handle = std::cell::OnceCell::new();
        let left = crate::run::concepts::inputs::service::primary(run, left_position)?;
        let right = read_input(run, right_position, &right_handle)?;
        let mut out = writer(run.buffers, run.node, left.rows())?;
        operators::difference::item::run(&left, &right, order, expected, &mut out)?;
        out.finish()
    };
    publish(run, result);
    Ok(())
}

/// Pull the right side only if a left row needs a membership test.
pub(crate) fn antijoin<S, P>(
    compare: &impl Compare,
    instruments: &impl Instruments,
    run: &mut crate::kernels::types::Evaluation<
        '_,
        RunService<impl Kernels<S>, impl Stops<S>, impl Instruments>,
        S,
        P,
        impl Resources,
    >,
    node: &BoundNode,
    arguments: &AntijoinArguments,
) -> Result<(), OperatorFault>
where
    S: Tables,
    P: PlanInputs<S>,
{
    let shapes = &node.source_shapes;
    let result = {
        let left = crate::run::concepts::inputs::service::primary(run, 0.into())?;
        if usize::from(left.rows()) == 0 {
            run.output = NodeTable::Empty;
            return Ok(());
        }
        let start = instruments.enter(crate::kernels::constants::ANTI_PROBE);
        let right_slot = std::cell::OnceCell::new();
        let right = crate::run::concepts::keyed::service::anti_right(
            run,
            run.node,
            arguments,
            run.frame_slots[0].get().ok_or(OperatorFault::NotRun)?,
            compare,
            &right_slot,
        );
        instruments.leave(start, &[]);
        let right = right?;
        let mut out = writer(run.buffers, run.node, left.rows())?;
        let answer = operators::antijoin::item::run(
            arguments,
            &left,
            &right,
            shapes.first().ok_or(OperatorFault::MissingInput)?,
            shapes.get(1).ok_or(OperatorFault::MissingInput)?,
            &mut out,
        );
        crate::run::concepts::writers::service::finish(
            &mut run.buffers.as_mut().store,
            out,
            answer,
        )?
    };
    publish(run, result);
    Ok(())
}
