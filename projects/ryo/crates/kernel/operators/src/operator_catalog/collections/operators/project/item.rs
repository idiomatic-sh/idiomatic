//! Catalog and execution behavior for the project operator.
use super::types::ProjectWriter;
use crate::kernels::concepts::group_worker::interface::GroupWorkerServicePort;
use crate::kernels::concepts::project_kernel::interface::ProjectKernelServicePort;
use crate::kernels::concepts::recipe::types::BoundOperation;
use crate::observation::interface::ObservationServicePort;
use crate::operands::types::StepInputs;
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort as _;
use crate::operator_catalog::concepts::paired_columns::schema::{
    DeclaredFieldIndices, SelectedFields,
};
use crate::operator_catalog::concepts::paired_columns::schema::{InputShapes, RowNumbers};
use crate::operator_catalog::concepts::projection_binding::interface::ProjectionOutput;
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::ProjectArguments;
use crate::run::concepts::group_keys::interface::GroupKeysServicePort as _;
use crate::run::concepts::row_groups::interface::RowGroupsServicePort;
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
    let source = <&Shape>::try_from(InputShapes(shapes))?;
    let fields = SelectedFields::try_from((source, arguments.columns.as_slice()))?;
    Ok(Vec::from(fields).into())
}

item!(ProjectItem, Project, ProjectArguments, bind_recipe);

/// Resolve this operation's immutable fields while its input schemas and query dictionary are available.
fn bind_recipe(
    arguments: &ProjectArguments,
    inputs: &[&Shape],
) -> Result<BoundOperation, OperatorFault> {
    let [input] = inputs else {
        return Err(OperatorFault::MissingInput);
    };
    let indices = DeclaredFieldIndices::try_from((*input, arguments.columns.as_slice()))?;
    Ok(BoundOperation::Columns(Vec::from(indices).into()))
}

impl ProjectionOutput for ProjectWriter {
    type Writer<'a, Worker, Source, Writer>
        = ProjectWriter<
        &'a Worker,
        &'a Source,
        &'a mut Writer,
        &'a mut DistinctRows,
        &'a mut Vec<RowNumber>,
    >
    where
        Self: 'a,
        Worker: GroupWorkerServicePort<Groups: AsRef<Self>> + ObservationServicePort + 'a,
        Source: TableColumnsServicePort + 'a,
        Writer: RowWriteServicePort + 'a;
}

impl<Owner, Source, Writer> ProjectKernelServicePort
    for ProjectWriter<&Owner, &Source, &mut Writer, &mut DistinctRows, &mut Vec<RowNumber>>
where
    Owner: ObservationServicePort + GroupWorkerServicePort,
    Source: TableColumnsServicePort,
    Writer: RowWriteServicePort,
{
    /// Emit the first occurrence of each projection using one store gather in input order.
    fn project_distinct(self, selected: &[ColumnNumber]) -> Result<(), OperatorFault> {
        let Self(owner, source, writer, seen, kept) = self;
        owner.operation_observer().measure(
            concat!(module_path!(), stringify!(::project)).into(),
            || {
                let rows = <Owner::Groups as RowGroupsServicePort>::Keys::from((
                    owner.row_groups(),
                    &source.cursors(selected),
                ))
                .first_rows(seen, RowNumbers::try_from(source.rows())?, kept);
                writer.gather(source.gathered(rows, selected), rows.len().into());
                Ok(())
            },
        )
    }
}

impl<'a, Owner, Source, Writer>
    From<(
        &'a Owner,
        &'a Source,
        &'a mut Writer,
        &'a mut DistinctRows,
        &'a mut Vec<RowNumber>,
    )>
    for ProjectWriter<
        &'a Owner,
        &'a Source,
        &'a mut Writer,
        &'a mut DistinctRows,
        &'a mut Vec<RowNumber>,
    >
{
    fn from(
        (owner, source, writer, seen, kept): (
            &'a Owner,
            &'a Source,
            &'a mut Writer,
            &'a mut DistinctRows,
            &'a mut Vec<RowNumber>,
        ),
    ) -> Self {
        Self(owner, source, writer, seen, kept)
    }
}
