//! Catalog and execution behavior for the render-syntax operator.
use crate::kernels::concepts::unary::interface::UnaryIo;
use crate::operands::types::StepInputs;
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort as _;
use crate::operator_catalog::concepts::columns::interface::RowWriteServicePort;
use crate::run::concepts::resources::interface::Resources as _;

use crate::operator_catalog::types::RenderSyntaxArguments;

/// The input steps read by this call, in written order.
fn inputs(arguments: &RenderSyntaxArguments) -> StepInputs {
    StepInputs(vec![arguments.from])
}

use crate::operator_catalog::concepts::columns::service::{append, field, first};
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::table::{schema::Shape, types::CellKind};
/// Derive this operator’s output columns without reading any rows.
fn shape(arguments: &RenderSyntaxArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    Ok(append(
        first(shapes)?,
        [field(&arguments.output, CellKind::Symbol)],
    ))
}

impl<'scan, Session>
    crate::kernels::concepts::render_syntax_kernel::interface::RenderSyntaxKernelServicePort
    for Session
where
    Session: crate::kernels::concepts::unary::interface::UnaryServicePort<'scan>,
    Session::Writer: ryo_table::table_write::interface::TableWriteServicePort,
{
    type Arguments = RenderSyntaxArguments;
    /// Request syntax renderings as a batch, keeping their input row order.
    fn render_syntax(
        &mut self,
        arguments: &RenderSyntaxArguments,
        shape: &Shape,
    ) -> Result<(), OperatorFault> {
        use crate::operator_catalog::concepts::observation::interface::ObservationServicePort as _;
        use instrumentation::Instruments as _;
        use ryo_table::stored_read::interface::StoredReadServicePort as _;
        use ryo_table::table_columns::interface::TableColumnsServicePort as _;
        let owner = self.worker();
        let UnaryIo {
            source: input,
            resources,
            writer,
        } = self.active_io();

        owner.operation_observer().measure(
            concat!(module_path!(), stringify!(::run)).into(),
            || {
                use crate::operator_catalog::concepts::columns::service::{ordinal, row_numbers};
                use crate::operator_catalog::errors::RenderContext;
                use crate::run::concepts::resources::interface::RenderRows as _;
                use crate::run::types::{RenderOutcome, RenderRequest};
                use ryo_table::column_read::interface::ColumnReadServicePort as _;
                let output_columns = input.all_columns()?;
                let nodes = input.column(ordinal(shape, &arguments.node)?);
                if usize::from(input.rows()) == 0 {
                    return Ok(());
                }
                let context = RenderContext::from(arguments.context.as_ref().to_owned());
                let mut results = row_numbers(input.rows())?;
                let requests = row_numbers(input.rows())?.map(|row_number| RenderRequest {
                    node: crate::operator_catalog::concepts::columns::service::low_ordinal(
                        nodes.at(row_number),
                    ),
                    context: &context,
                });
                resources.renderer().render(requests, |result| {
                    let Some(at) = results.next() else {
                        return Err(OperatorFault::WrongBinding);
                    };
                    match result {
                        RenderOutcome::NotApplicable => (),
                        RenderOutcome::Rendered(id) => {
                            RowWriteServicePort::append(
                                writer,
                                &input.with_field(
                                    &output_columns,
                                    at,
                                    CellKind::Symbol,
                                    u64::from(u32::from(id)).into(),
                                ),
                            );
                        }
                        RenderOutcome::Unsupported(reason) => {
                            return Err(OperatorFault::UnsupportedRender(Box::new(
                                crate::operator_catalog::errors::UnsupportedRenderFault {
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
