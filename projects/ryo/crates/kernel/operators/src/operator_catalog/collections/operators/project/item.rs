//! Catalog and execution behavior for the project operator.
use crate::kernels::concepts::project_kernel::interface::ProjectKernelServicePort;
use crate::operands::types::StepInputs;
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort as _;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::run::concepts::row_groups::interface::RowGroupsServicePort as _;
use instrumentation::Instruments as _;

use crate::operator_catalog::types::ProjectArguments;

/// The input steps read by this call, in written order.
fn inputs(arguments: &ProjectArguments) -> StepInputs {
    StepInputs(vec![arguments.from])
}

use crate::operator_catalog::concepts::columns::service::{first, pick};
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::schema::Shape;
/// Derive this operator’s output columns without reading any rows.
fn shape(arguments: &ProjectArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    Ok(pick(first(shapes)?, &arguments.columns)?.into())
}

item!(ProjectItem, Project, ProjectArguments, bind_recipe);

/// Resolve this operation's immutable fields while its input schemas and query dictionary are available.
fn bind_recipe(
    arguments: &ProjectArguments,
    inputs: &[&Shape],
) -> Result<crate::kernels::concepts::recipe::types::BoundOperation, OperatorFault> {
    Ok({
        let [input] = inputs else {
            return Err(OperatorFault::MissingInput);
        };
        crate::kernels::concepts::recipe::types::BoundOperation::Columns(
            arguments
                .columns
                .iter()
                .map(|name| {
                    crate::operator_catalog::concepts::columns::service::ordinal(input, name)
                })
                .collect::<Result<_, _>>()?,
        )
    })
}

impl<Owner: ObservationServicePort> ProjectKernelServicePort for Owner {
    /// Emit the first occurrence of each projection using one store gather in input order.
    fn project<W>(
        &self,
        source: &impl ryo_table::table_columns::interface::TableColumnsServicePort,
        selected: &[ryo_table::table::schema::ColumnNumber],
        writer: &mut W,
        seen: &mut crate::run::concepts::row_groups::schema::DistinctRows,
        kept: &mut Vec<ryo_table::table::types::RowNumber>,
    ) -> Result<(), OperatorFault>
    where
        W: crate::operator_catalog::concepts::columns::interface::RowWriteServicePort,
    {
        self.operation_observer().measure(
            concat!(module_path!(), stringify!(::project)).into(),
            || {
                use crate::operator_catalog::concepts::columns::service::row_numbers;
                self.first_rows(
                    seen,
                    &source.cursors(selected),
                    row_numbers(source.rows())?,
                    kept,
                );
                writer.gather(source, kept, selected);
                Ok(())
            },
        )
    }
}
