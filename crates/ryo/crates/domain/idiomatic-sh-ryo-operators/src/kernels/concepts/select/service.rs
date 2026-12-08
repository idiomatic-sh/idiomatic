//! Pull and project the driving relation and the rows matching its predicate.

use crate::compare::interface::Compare;
use crate::kernels::concepts::recipe::types::{BoundOperation, StepRecipe};
use crate::kernels::interface::Kernels;
use crate::operator_catalog::collections::operators;
use crate::operator_catalog::collections::operators::select::types::SelectArguments;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorCall as Call;
use crate::operator_catalog::types::{EdgeKeys, ProbeMark};
use crate::prepare::types::BoundNode;
use crate::run::concepts::inputs::service::read_input;
use crate::run::concepts::resources::interface::Resources;
use crate::run::concepts::writers::service::writer;
use crate::run::interface::PlanInputs;
use crate::run::schema::publish;
use crate::run::service::RunService;
use crate::run::types::{NodeRows, NodeTable};
use crate::stops::interface::Stops;

use instrumentation::Instruments;
use ryo_table::StoredRead as _;
use ryo_table::Tables;

/// Read selected rows using native or stored keys when applicable.
pub(crate) fn run<S, P>(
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
    step: &StepRecipe,
    arguments: &SelectArguments,
) -> Result<(), OperatorFault>
where
    S: Tables,
    P: PlanInputs<S>,
{
    let shapes = &node.source_shapes;
    let result = {
        let BoundOperation::Select(select) = &step.data else {
            return Err(OperatorFault::Unbound);
        };
        if seeded(instruments, run, node, select, arguments)? == SeedResult::Published {
            return Ok(());
        }
        let handles = std::iter::repeat_with(std::cell::OnceCell::new)
            .take(shapes.len())
            .collect::<Vec<_>>();
        let mut sources = Vec::with_capacity(handles.len());
        if let [first_slot, second_slot] = handles.as_slice() {
            let probed = match arguments.probe {
                ProbeMark::Probed(id) if usize::from(id) < 2 => Some(usize::from(id)),
                ProbeMark::Unmarked | ProbeMark::Filtered(_) | ProbeMark::Probed(_) => None,
            };
            let partner = probed.unwrap_or(1);
            let (kept_slot, partner_slot) = if partner == 0 {
                (second_slot, first_slot)
            } else {
                (first_slot, second_slot)
            };
            let retained = read_input(run, (1 - partner).into(), kept_slot)?;
            if usize::from(retained.rows()) == 0 {
                run.output = NodeTable::Empty;
                return Ok(());
            }
            let matched = match crate::run::concepts::native_keyed::service::partner(
                run,
                operators::select::item::condition(select),
                partner.into(),
                &retained,
                partner_slot,
            )? {
                Some(reader) => reader,
                None => read_input(run, partner.into(), partner_slot)?,
            };
            if partner == 0 {
                sources.extend([matched, retained]);
            } else {
                sources.extend([retained, matched]);
            }
        } else {
            for (position, slot) in handles.iter().enumerate() {
                sources.push(read_input(run, position.into(), slot)?);
            }
        }
        let mut out = writer(
            run.buffers,
            run.node,
            sources
                .first()
                .map_or(0.into(), ryo_table::StoredRead::rows),
        )?;
        let band = matches!(arguments.probe, ProbeMark::Probed(_))
            .then(|| instruments.enter(crate::kernels::constants::SELECT_BAND));
        let state = run.buffers.as_mut();
        let answer = operators::select::item::run(
            select,
            arguments,
            &sources,
            run.resources,
            compare,
            &mut out,
            &mut state.projected,
        );
        if let Some(start) = band {
            instruments.leave(start, &[]);
        }
        crate::run::concepts::writers::service::finish(
            &mut run.buffers.as_mut().store,
            out,
            answer,
        )?
    };
    publish(run, result);
    Ok(())
}

/// Whether the specialized seed traversal installed the requested result.
#[derive(PartialEq, Eq)]
enum SeedResult {
    /// The ordinary two-input select must run.
    Declined,
    /// The seed traversal has already published the complete answer.
    Published,
}

/// Execute a closure only for its selected origins when it has no other live consumer.
fn seeded<S, P>(
    instruments: &impl Instruments,
    run: &mut crate::kernels::types::Evaluation<
        '_,
        RunService<impl Kernels<S>, impl Stops<S>, impl Instruments>,
        S,
        P,
        impl Resources,
    >,
    node: &BoundNode,
    select: &operators::select::types::Selection,
    arguments: &SelectArguments,
) -> Result<SeedResult, OperatorFault>
where
    S: Tables,
    P: PlanInputs<S>,
{
    if let Some(projection) =
        crate::operator_catalog::concepts::select_execution::service::seed_projection(
            select, arguments,
        )
        && let [_, crate::prepare::types::Producer::Node(closure_id)] = node.producers.as_slice()
        && let Some(closure_node) = run
            .program
            .as_ref()
            .nodes
            .get(crate::prepare::schema::plan_index(*closure_id).0)
        && closure_node.consumers == crate::prepare::types::Consumers::Single
        && run
            .buffers
            .as_ref()
            .protected
            .get(crate::prepare::schema::plan_index(*closure_id).0)
            != Some(&crate::run::types::Retention::Complete)
        && matches!(
            crate::run::service::rows(run.buffers, *closure_id),
            NodeRows::Absent
        )
        && let Call::Closure(closure) = &closure_node.call
        && match &closure.keys {
            EdgeKeys::Unwritten => true,
            EdgeKeys::Written(keys) => keys.is_empty(),
        }
        && let [edge_shape] = closure_node.source_shapes.as_slice()
        && closure_node.fault.is_none()
    {
        let driving_slot = std::cell::OnceCell::new();
        let driving = read_input(run, 0.into(), &driving_slot)?;
        if usize::from(driving.rows()) == 0 {
            run.output = NodeTable::Empty;
            return Ok(SeedResult::Published);
        }
        let edge_slot = std::cell::OnceCell::new();
        let edges = crate::run::concepts::inputs::service::read_source(
            run,
            *closure_id,
            0.into(),
            &edge_slot,
        )?;
        let start = instruments.enter(crate::kernels::constants::ADJACENCY);
        let destination = crate::kernels::schema::index_reachable(
            &mut run.buffers.as_mut().graph,
            crate::kernels::schema::Endpoints {
                start: &closure.source,
                end: &closure.destination,
            },
            &[],
            &edges,
            edge_shape,
        );
        instruments.leave(start, &[]);
        let destination = destination.map_err(crate::kernels::schema::graph_fault)?;
        let writer = writer(run.buffers, run.node, driving.rows())?;
        let state = run.buffers.as_mut();
        let table = crate::operator_catalog::concepts::select_execution::service::seeded(
            &projection,
            &driving,
            &destination,
            &mut state.graph,
            &mut state.store,
            writer,
        )?;
        publish(run, table);
        return Ok(SeedResult::Published);
    }
    Ok(SeedResult::Declined)
}
