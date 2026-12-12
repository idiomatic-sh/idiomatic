//! Arguments of the axis operator.
use crate::operator_catalog::concepts::arguments::types::{Direction, ExistsMark, StepInputs};
use crate::operator_catalog::concepts::columns::service::append;
use crate::operator_catalog::constants::AXIS_RELATED;
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::concepts::steps::types::StepNumber;
use ryo_table::{CellKind, Shape, ShapeColumn};

/// `axis`: each start with the relatives the tree relation's direction reaches, kept to those of the
/// domain.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Copy)]
pub struct AxisArguments {
    /// The starts.
    pub from: StepNumber,
    /// The tree relation walked.
    pub relation: StepNumber,
    /// Which way.
    pub direction: Direction,
    /// The relatives admitted.
    pub domain: StepNumber,
    /// Whether an existence check suffices for this traversal.
    pub exists: ExistsMark,
}

/// The input steps read by this call, in written order.
pub(crate) fn inputs(arguments: &AxisArguments) -> StepInputs {
    StepInputs(vec![arguments.from, arguments.relation, arguments.domain])
}

/// Derive this operator’s output columns without reading any rows.
pub(crate) fn shape(_: &AxisArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    let [starts, _, _] = shapes else {
        return Err(OperatorFault::MissingInput);
    };
    Ok(append(
        starts,
        [ShapeColumn {
            name: String::from(<&str>::from(AXIS_RELATED)).into(),
            kind: CellKind::Node,
        }],
    ))
}

item!(Axis, AxisArguments);

impl<Owner: crate::operator_catalog::concepts::observation::interface::OperationInstruments>
    super::super::interface::AxisKernel for Owner
{
    /// Run `Axis` over its already-opened primary `source` and optional `domain` / `edge_rows`.
    fn run_axis<'r, D, S, P, R>(
        &self,
        run: &mut crate::kernels::types::Evaluation<'_, D, S, P, R>,
        node: &crate::prepare::types::BoundNode,
        args: &AxisArguments,
        source: &S::Reader<'_>,
        domain: Option<S::Reader<'r>>,
        edge_rows: Option<S::Reader<'r>>,
    ) -> Result<(), OperatorFault>
    where
        S: ryo_table::Tables + 'r,
        P: crate::run::interface::PlanInputs<S>,
    {
        use crate::kernels::concepts::axis::service as axis_kernel;
        use crate::run::concepts::writers::service::{finish_lazy, lazy_writer};
        use crate::run::service::publish_optional;
        use crate::run::types::NativeExtent;
        use instrumentation::Instruments as _;
        use ryo_table::StoredRead as _;
        self.operation_observer()
            .measure(concat!(module_path!(), stringify!(::run)).into(), || {
                let result = {
                    let mut out = lazy_writer(run.buffers, run.node, 0.into())?;
                    let outcome = (|| -> Result<(), OperatorFault> {
                        if usize::from(source.rows()) > 0 {
                            if let Some(domain) = domain {
                                if usize::from(domain.rows()) > 0 {
                                    let extent =
                                        axis_kernel::axis_extent(run.program, node, run.inputs)?;
                                    if let NativeExtent::Filled = extent {
                                        let Some(edge_rows) = edge_rows else {
                                            return Err(OperatorFault::MissingInput);
                                        };
                                        axis_kernel::run_filled::<S, P>(
                                            args,
                                            &node.source_shapes,
                                            source,
                                            &domain,
                                            edge_rows,
                                            &mut out,
                                        )?;
                                    } else {
                                        axis_kernel::run_tree::<S, P>(
                                            args,
                                            &node.source_shapes,
                                            source,
                                            &domain,
                                            run.inputs,
                                            extent,
                                            &mut out,
                                        )?;
                                    }
                                }
                            } else {
                                let extent =
                                    axis_kernel::axis_extent(run.program, node, run.inputs)?;
                                if axis_kernel::is_universal_tree_domain(
                                    run.program,
                                    node,
                                    args,
                                    run.inputs,
                                    extent,
                                ) == axis_kernel::TreeDomainCoverage::Universal
                                {
                                    axis_kernel::run_tree_universal::<S, P>(
                                        args,
                                        &node.source_shapes,
                                        source,
                                        run.inputs,
                                        extent,
                                        &mut out,
                                    )?;
                                }
                            }
                        }
                        Ok(())
                    })();
                    finish_lazy(out, outcome)?
                };
                publish_optional(run, result);
                Ok(())
            })
    }
}
