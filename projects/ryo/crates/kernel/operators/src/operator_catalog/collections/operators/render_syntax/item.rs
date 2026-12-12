//! Arguments of the render-syntax operator.
use crate::compare::types::LiteralText;
use crate::operator_catalog::concepts::arguments::types::StepInputs;
use crate::prepare::concepts::steps::types::StepNumber;
use crate::run::concepts::resources::interface::Resources;

/// `render-syntax`: every input row with the source text of a node rendered for a context.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct RenderSyntaxArguments {
    /// The rows.
    pub from: StepNumber,
    /// The node column.
    pub node: ryo_table::ColumnName,
    /// The context it is rendered for.
    pub context: LiteralText,
    /// The column the text is written to.
    pub output: ryo_table::ColumnName,
}

/// The input steps read by this call, in written order.
pub(crate) fn inputs(arguments: &RenderSyntaxArguments) -> StepInputs {
    StepInputs(vec![arguments.from])
}

use crate::operator_catalog::concepts::columns::service::{append, field, first};
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::{CellKind, Shape};
/// Derive this operator’s output columns without reading any rows.
pub(crate) fn shape(
    arguments: &RenderSyntaxArguments,
    shapes: &[&Shape],
) -> Result<Shape, OperatorFault> {
    Ok(append(
        first(shapes)?,
        [field(&arguments.output, CellKind::Symbol)],
    ))
}

impl<Owner: crate::operator_catalog::concepts::observation::interface::OperationInstruments>
    super::super::interface::RenderSyntaxKernel for Owner
{
    type Arguments = RenderSyntaxArguments;
    /// Request syntax renderings as a batch, keeping their input row order.
    fn render_syntax(
        &self,
        arguments: &RenderSyntaxArguments,
        input: &impl ryo_table::TableColumns,
        shape: &Shape,
        resources: &mut impl Resources,
        writer: &mut impl ryo_table::TableWrite,
    ) -> Result<(), OperatorFault> {
        use instrumentation::Instruments as _;
        self.operation_observer()
            .measure(concat!(module_path!(), stringify!(::run)).into(), || {
                use crate::operator_catalog::concepts::columns::service::{
                    all_columns, ordinal, row_numbers,
                };
                use crate::operator_catalog::errors::RenderContext;
                use crate::run::concepts::resources::interface::RenderRows as _;
                use crate::run::types::{RenderOutcome, RenderRequest};
                use ryo_table::ColumnRead as _;
                let output_columns = all_columns(input)?;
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
                            crate::operator_catalog::concepts::columns::service::with_field(
                                writer,
                                input,
                                &output_columns,
                                at,
                                CellKind::Symbol,
                                u64::from(u32::from(id)).into(),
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
            })
    }
}

item!(RenderSyntax, RenderSyntaxArguments);
