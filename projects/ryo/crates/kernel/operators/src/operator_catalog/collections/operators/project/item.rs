//! Catalog and execution behavior for the project operator.
use crate::kernels::concepts::group_worker::interface::GroupWorkerServicePort;
use crate::kernels::concepts::project_kernel::interface::ProjectKernelServicePort;
use crate::kernels::concepts::recipe::types::BoundOperation;
use crate::operands::types::StepInputs;
use crate::operator_catalog::concepts::column_access::factory as column_access;
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort as _;
use crate::operator_catalog::concepts::columns::schema::{DeclaredFieldIndex, SelectedFields};
use crate::operator_catalog::concepts::columns::schema::{InputShapes, RowNumbers};
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::ProjectArguments;
use crate::run::concepts::group_keys::interface::GroupKeysServicePort as _;
use crate::run::concepts::row_groups::interface::RowGroupsServicePort as _;
use crate::run::concepts::row_groups::schema::DistinctRows;
use instrumentation::Instruments as _;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::RowNumber;
use ryo_table::table_columns::interface::TableColumnsServicePort;

/// The input steps read by this call, in written order.
fn inputs(arguments: &ProjectArguments) -> StepInputs {
    StepInputs(vec![arguments.from])
}

/// Derive this operator’s output columns without reading any rows.
fn shape(arguments: &ProjectArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    Ok(Vec::try_from(SelectedFields(
        <&Shape>::try_from(InputShapes(shapes))?,
        &arguments.columns,
    ))?
    .into())
}

item!(ProjectItem, Project, ProjectArguments, bind_recipe);

/// Resolve this operation's immutable fields while its input schemas and query dictionary are available.
fn bind_recipe(
    arguments: &ProjectArguments,
    inputs: &[&Shape],
) -> Result<BoundOperation, OperatorFault> {
    Ok({
        let [input] = inputs else {
            return Err(OperatorFault::MissingInput);
        };
        BoundOperation::Columns(
            arguments
                .columns
                .iter()
                .map(|name| ColumnNumber::try_from(DeclaredFieldIndex(input, name)))
                .collect::<Result<_, _>>()?,
        )
    })
}

impl<Owner: ObservationServicePort + GroupWorkerServicePort> ProjectKernelServicePort for Owner {
    /// Emit the first occurrence of each projection using one store gather in input order.
    fn project<W>(
        &self,
        source: &impl TableColumnsServicePort,
        selected: &[ColumnNumber],
        writer: &mut W,
        seen: &mut DistinctRows,
        kept: &mut Vec<RowNumber>,
    ) -> Result<(), OperatorFault>
    where
        W: RowWriteServicePort,
    {
        self.operation_observer().measure(
            concat!(module_path!(), stringify!(::project)).into(),
            || {
                let rows = self
                    .row_groups()
                    .bind_columns(&column_access::new(source).cursors(selected))
                    .first_rows(seen, RowNumbers::try_from(source.rows())?, kept);
                writer.gather(
                    column_access::new(source).gathered(rows, selected),
                    rows.len().into(),
                );
                Ok(())
            },
        )
    }
}
