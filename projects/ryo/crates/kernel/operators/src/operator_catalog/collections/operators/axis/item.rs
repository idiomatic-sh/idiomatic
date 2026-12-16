//! Catalog and execution behavior for the axis operator.
use crate::kernels::concepts::axis::interface::AxisServicePort;
use crate::kernels::concepts::axis::schema::AxisPlan;
use crate::kernels::concepts::axis_kernel::interface::AxisKernelServicePort;
use crate::operands::types::StepInputs;
use crate::operator_catalog::concepts::paired_columns::schema::ExtendedFields;
use crate::operator_catalog::constants::AXIS_RELATED;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::AxisArguments;
use crate::prepare::types::BoundNode;
use instrumentation::Instruments as _;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};

/// The input steps read by this call, in written order.
fn inputs(arguments: &AxisArguments) -> StepInputs {
    StepInputs(vec![arguments.from, arguments.relation, arguments.domain])
}

/// Derive this operator’s output columns without reading any rows.
fn shape(_: &AxisArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    let [starts, _, _] = shapes else {
        return Err(OperatorFault::MissingInput);
    };
    Ok(Shape::from(ExtendedFields(
        starts,
        [ShapeColumn {
            name: String::from(<&str>::from(AXIS_RELATED)).into(),
            kind: CellKind::Node,
        }],
    )))
}

item!(AxisItem, Axis, AxisArguments);

impl<'scan, Worker: AxisServicePort<'scan>> AxisKernelServicePort<'scan> for Worker {
    fn run_axis(
        self,
        plan: AxisPlan,
        node: &BoundNode,
        args: &AxisArguments,
    ) -> Result<(), OperatorFault> {
        self.observer()
            .measure(concat!(module_path!(), stringify!(::run)).into(), || {
                self.walk(plan, node, args)
            })
    }
}
