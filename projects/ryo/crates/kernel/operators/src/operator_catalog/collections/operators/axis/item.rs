//! Catalog and execution behavior for the axis operator.
use crate::operands::types::StepInputs;
use crate::operator_catalog::concepts::columns::service::append;
use crate::operator_catalog::constants::AXIS_RELATED;
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::{
    schema::Shape,
    types::{CellKind, ShapeColumn},
};

use crate::operator_catalog::types::AxisArguments;

/// The input steps read by this call, in written order.
fn inputs(arguments: &AxisArguments) -> StepInputs {
    StepInputs(vec![arguments.from, arguments.relation, arguments.domain])
}

/// Derive this operator’s output columns without reading any rows.
fn shape(_: &AxisArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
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

item!(AxisItem, Axis, AxisArguments);

impl<Owner: crate::operator_catalog::concepts::observation::interface::ObservationServicePort>
    crate::kernels::concepts::axis_kernel::interface::AxisKernelServicePort for Owner
{
    /// Walk a nonempty source over the supplied domain or a native tree domain.
    fn run_axis<T>(
        &self,
        source: &impl ryo_table::table_read::interface::TableReadServicePort,
        domain: Option<T>,
        walk: impl FnOnce(Option<T>) -> Result<(), OperatorFault>,
    ) -> Result<(), OperatorFault>
    where
        T: ryo_table::table_read::interface::TableReadServicePort,
    {
        use instrumentation::Instruments as _;
        self.operation_observer()
            .measure(concat!(module_path!(), stringify!(::run)).into(), || {
                if usize::from(source.rows()) == 0
                    || domain
                        .as_ref()
                        .is_some_and(|rows| usize::from(rows.rows()) == 0)
                {
                    return Ok(());
                }
                walk(domain)
            })
    }
}
