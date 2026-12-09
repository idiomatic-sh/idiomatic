//! Pull the live rows required by each hierarchy or graph traversal.
use crate::kernels::interface::Kernels;
use crate::operator_catalog::collections::operators;
use crate::operator_catalog::collections::operators::axis::item::AxisArguments;
use crate::operator_catalog::collections::operators::ordered_dfs::item::OrderedDfsArguments;
use crate::operator_catalog::collections::operators::subtree_class::item::SubtreeClassArguments;
use crate::operator_catalog::collections::operators::worklist::item::WorklistArguments;
use crate::operator_catalog::concepts::columns::service::position;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorCall as Call;
use crate::prepare::types::BoundNode;
use crate::prepare::types::{BoundSource, TreeForm};
use crate::run::concepts::inputs::service::read_input;
use crate::run::concepts::resources::interface::Resources;
use crate::run::concepts::writers::service::writer;
use crate::run::interface::PlanInputs;
use crate::run::schema::publish;
use crate::run::service::RunService;
use crate::run::types::{NativeExtent, RunPhase};
use crate::stops::interface::Stops;

use instrumentation::Instruments;
use ryo_table::StoredRead as _;
use ryo_table::TableWrite as _;
use ryo_table::Tables;

/// Walk the requested direction over the native tree or supplied edges.
pub(crate) fn axis<S, P>(
    run: &mut crate::kernels::types::Evaluation<
        '_,
        RunService<impl Kernels<S>, impl Stops<S>, impl Instruments>,
        S,
        P,
        impl Resources,
    >,
    node: &BoundNode,
    arguments: &AxisArguments,
) -> Result<(), OperatorFault>
where
    S: Tables,
    P: PlanInputs<S>,
{
    let shapes = &node.source_shapes;
    let result = {
        use operators::axis::item as axis;
        let input = crate::run::concepts::inputs::service::primary(run, 0.into())?;
        let source = input;
        let mut out = writer(run.buffers, run.node, source.rows())?;
        if usize::from(source.rows()) > 0 {
            let domain_handle = std::cell::OnceCell::new();
            let domain = read_input(run, 2.into(), &domain_handle)?;
            if usize::from(domain.rows()) > 0 {
                let edge_input = match node.sources.get(1) {
                    Some(BoundSource::Tree {
                        form: TreeForm::Edges,
                        ..
                    }) => node.producers.get(1),
                    Some(BoundSource::Node(id)) => {
                        let parent = run
                            .program
                            .as_ref()
                            .nodes
                            .get(crate::prepare::schema::plan_index(*id).0)
                            .ok_or(OperatorFault::NotRun)?;
                        if matches!(
                            (&parent.call, parent.sources.first()),
                            (
                                Call::Base(_),
                                Some(BoundSource::Tree {
                                    form: TreeForm::Edges,
                                    ..
                                })
                            )
                        ) {
                            parent.producers.first()
                        } else {
                            None
                        }
                    }
                    _ => None,
                };
                let extent = match (run.inputs.phase(), edge_input) {
                    (RunPhase::File(_), Some(crate::prepare::types::Producer::Relation(id))) => {
                        run.inputs.native_extent(*id)
                    }
                    _ => NativeExtent::Filled,
                };
                if let NativeExtent::Filled = extent {
                    let edge_rows_handle = std::cell::OnceCell::new();
                    let edge_rows = read_input(run, 1.into(), &edge_rows_handle)?;
                    let links = axis::row_links::<P::Tree, _>(
                        edge_rows,
                        shapes.get(1).ok_or(OperatorFault::MissingInput)?,
                    )?;
                    axis::run(
                        arguments,
                        &source,
                        shapes.first().ok_or(OperatorFault::MissingInput)?,
                        &domain,
                        shapes.get(2).ok_or(OperatorFault::MissingInput)?,
                        &links,
                        &mut out,
                    )?;
                } else {
                    let links = axis::tree_links::<_, S::Reader<'_>>(run.inputs.tree(), extent);
                    axis::run(
                        arguments,
                        &source,
                        shapes.first().ok_or(OperatorFault::MissingInput)?,
                        &domain,
                        shapes.get(2).ok_or(OperatorFault::MissingInput)?,
                        &links,
                        &mut out,
                    )?;
                }
            }
        }
        out.finish()
    };
    publish(run, result);
    Ok(())
}

/// Enumerate the live subtrees and their equivalence classes.
pub(crate) fn subtree_class<S, P>(
    run: &mut crate::kernels::types::Evaluation<
        '_,
        RunService<impl Kernels<S>, impl Stops<S>, impl Instruments>,
        S,
        P,
        impl Resources,
    >,
    node: &BoundNode,
    arguments: &SubtreeClassArguments,
) -> Result<(), OperatorFault>
where
    S: Tables,
    P: PlanInputs<S>,
{
    let shapes = &node.source_shapes;
    let result = {
        let input = crate::run::concepts::inputs::service::primary(run, 0.into())?;
        let mut out = writer(run.buffers, run.node, input.rows())?;
        if usize::from(input.rows()) > 0 {
            let edge_rows_handle = std::cell::OnceCell::new();
            let edge_rows = read_input(run, 1.into(), &edge_rows_handle)?;
            let n_handle = std::cell::OnceCell::new();
            let n = read_input(run, 2.into(), &n_handle)?;
            let leaf_rows_handle = std::cell::OnceCell::new();
            let leaf_rows = read_input(run, 3.into(), &leaf_rows_handle)?;
            operators::subtree_class::item::run(
                arguments, &input, &edge_rows, &n, &leaf_rows, shapes, &mut out,
            )?;
        }
        out.finish()
    };
    publish(run, result);
    Ok(())
}

/// Visit the ordered depth-first frontier.
pub(crate) fn ordered_dfs<S, P>(
    run: &mut crate::kernels::types::Evaluation<
        '_,
        RunService<impl Kernels<S>, impl Stops<S>, impl Instruments>,
        S,
        P,
        impl Resources,
    >,
    node: &BoundNode,
    arguments: &OrderedDfsArguments,
) -> Result<(), OperatorFault>
where
    S: Tables,
    P: PlanInputs<S>,
{
    let shapes = &node.source_shapes;
    let result = {
        let roots = crate::run::concepts::inputs::service::primary(run, 0.into())?;
        let edges_handle = std::cell::OnceCell::new();
        let edges = read_input(run, 1.into(), &edges_handle)?;
        let mut out = writer(run.buffers, run.node, roots.rows())?;
        operators::ordered_dfs::item::run(
            arguments,
            &roots,
            &edges,
            shapes.first().ok_or(OperatorFault::MissingInput)?,
            shapes.get(1).ok_or(OperatorFault::MissingInput)?,
            &mut out,
            &mut run.buffers.as_mut().ordered_walk,
        )?;
        out.finish()
    };
    publish(run, result);
    Ok(())
}

/// Propagate changes through the lattice until its work queue is empty.
pub(crate) fn worklist<S, P>(
    run: &mut crate::kernels::types::Evaluation<
        '_,
        RunService<impl Kernels<S>, impl Stops<S>, impl Instruments>,
        S,
        P,
        impl Resources,
    >,
    node: &BoundNode,
    arguments: &WorklistArguments,
) -> Result<(), OperatorFault>
where
    S: Tables,
    P: PlanInputs<S>,
{
    let shapes = &node.source_shapes;
    let result = {
        let roots_position = position(&arguments.written_inputs, arguments.from)?;
        let edges_position = position(&arguments.written_inputs, arguments.edges)?;
        let lattice_position = position(&arguments.written_inputs, arguments.lattice)?;
        let edges_handle = std::cell::OnceCell::new();
        let edges = read_input(run, edges_position, &edges_handle)?;
        let lattice_handle = std::cell::OnceCell::new();
        let lattice = read_input(run, lattice_position, &lattice_handle)?;
        let roots_handle = std::cell::OnceCell::new();
        let roots = read_input(run, roots_position, &roots_handle)?;
        let mut out = writer(run.buffers, run.node, roots.rows())?;
        operators::worklist::item::run(
            arguments,
            operators::worklist::item::Input {
                rows: &roots,
                shape: shapes
                    .get(usize::from(roots_position))
                    .ok_or(OperatorFault::ShapeMismatch)?,
            },
            operators::worklist::item::Input {
                rows: &edges,
                shape: shapes
                    .get(usize::from(edges_position))
                    .ok_or(OperatorFault::ShapeMismatch)?,
            },
            operators::worklist::item::Input {
                rows: &lattice,
                shape: shapes
                    .get(usize::from(lattice_position))
                    .ok_or(OperatorFault::ShapeMismatch)?,
            },
            &mut out,
            &mut run.buffers.as_mut().worklist,
        )?;
        out.finish()
    };
    publish(run, result);
    Ok(())
}
