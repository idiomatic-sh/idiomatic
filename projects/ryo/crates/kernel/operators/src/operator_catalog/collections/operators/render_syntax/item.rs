//! Catalog and execution behavior for the render-syntax operator.
use crate::file_resources::interface::FileResourcesServicePort as _;
use crate::kernels::concepts::render_syntax_kernel::interface::RenderSyntaxKernelServicePort;
use crate::kernels::concepts::unary::interface::{UnaryIo, UnaryServicePort};
use crate::operands::types::StepInputs;
use crate::operator_catalog::concepts::column_access::factory as column_access;
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort as _;
use crate::operator_catalog::concepts::columns::schema::{DeclaredFieldIndex, ExtendedFields};
use crate::operator_catalog::concepts::columns::schema::{InputShapes, LowOrdinal, RowNumbers};
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort as _;
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort;
use crate::operator_catalog::errors::{OperatorFault, RenderContext, UnsupportedRenderFault};
use crate::operator_catalog::types::RenderSyntaxArguments;
use crate::render_rows::interface::RenderRowsServicePort as _;
use crate::render_rows::types::RenderOutcome;
use crate::render_rows::types::RenderRequest;
use instrumentation::Instruments as _;
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};
use ryo_table::table_columns::interface::TableColumnsServicePort as _;
use ryo_table::table_write::interface::TableWriteServicePort;

/// The input steps read by this call, in written order.
fn inputs(arguments: &RenderSyntaxArguments) -> StepInputs {
    StepInputs(vec![arguments.from])
}

/// Derive this operator’s output columns without reading any rows.
fn shape(arguments: &RenderSyntaxArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    Ok(Shape::from(ExtendedFields(
        <&Shape>::try_from(InputShapes(shapes))?,
        [ShapeColumn {
            name: arguments.output.clone(),
            kind: CellKind::Symbol,
        }],
    )))
}

impl<'scan, Session> RenderSyntaxKernelServicePort for Session
where
    Session: UnaryServicePort<'scan>,
    Session::Writer: TableWriteServicePort,
{
    type Arguments = RenderSyntaxArguments;
    /// Request syntax renderings as a batch, keeping their input row order.
    fn render_syntax(
        &mut self,
        arguments: &RenderSyntaxArguments,
        shape: &Shape,
    ) -> Result<(), OperatorFault> {
        let owner = self.worker();
        let UnaryIo {
            source: input,
            resources,
            writer,
        } = self.active_io();

        owner.operation_observer().measure(
            concat!(module_path!(), stringify!(::run)).into(),
            || {
                let access = column_access::new(input);
                let output_columns = access.all_columns()?;
                let nodes = input.column(ColumnNumber::try_from(DeclaredFieldIndex(
                    shape,
                    &arguments.node,
                ))?);
                if usize::from(input.rows()) == 0 {
                    return Ok(());
                }
                let context = RenderContext::from(arguments.context.as_ref().to_owned());
                let mut results = RowNumbers::try_from(input.rows())?;
                let requests =
                    RowNumbers::try_from(input.rows())?.map(|row_number| RenderRequest {
                        node: LowOrdinal::from(nodes.at(row_number)).0.into(),
                        context: &context,
                    });
                resources.renderer().render(requests, |result| {
                    let Some(at) = results.next() else {
                        return Err(OperatorFault::WrongBinding);
                    };
                    match result {
                        RenderOutcome::NotApplicable => (),
                        RenderOutcome::Rendered(id) => {
                            RowWriteServicePort::project_row(
                                writer,
                                access.with_field(
                                    &output_columns,
                                    at,
                                    CellKind::Symbol,
                                    u64::from(u32::from(id)).into(),
                                ),
                            );
                        }
                        RenderOutcome::Unsupported(reason) => {
                            return Err(OperatorFault::UnsupportedRender(Box::new(
                                UnsupportedRenderFault {
                                    context: context.clone(),
                                    reason,
                                },
                            )));
                        }
                    }
                    Ok(())
                })?;
                if results.next().is_some() {
                    return Err(OperatorFault::MissingInput);
                }
                Ok(())
            },
        )
    }
}

item!(RenderSyntaxItem, RenderSyntax, RenderSyntaxArguments);
