//! Arguments of the render-syntax operator.
use crate::compare::types::LiteralText;
use crate::operator_catalog::concepts::arguments::types::StepInputs;
use crate::operator_catalog::concepts::cell_ordinal::interface::CellOrdinal as _;
use crate::operator_catalog::concepts::column_field::interface::ColumnField as _;
use crate::operator_catalog::concepts::input_shapes::interface::InputShapes as _;
use crate::operator_catalog::concepts::read_columns::interface::ReadColumns as _;
use crate::operator_catalog::concepts::row_numbers::interface::RowNumbers as _;
use crate::operator_catalog::concepts::shape_columns::interface::ShapeColumns as _;
use crate::operator_catalog::concepts::write_projection::interface::WriteProjection as _;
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
fn inputs(arguments: &RenderSyntaxArguments) -> StepInputs {
    StepInputs(vec![arguments.from])
}

use crate::operator_catalog::errors::OperatorFault;
use ryo_table::{CellKind, Shape};
/// Derive this operator’s output columns without reading any rows.
fn shape(arguments: &RenderSyntaxArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    Ok(shapes
        .primary()?
        .append_fields([arguments.output.field(CellKind::Symbol)]))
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
                use crate::operator_catalog::errors::RenderContext;
                use crate::run::concepts::resources::interface::RenderRows as _;
                use crate::run::types::{RenderOutcome, RenderRequest};
                use ryo_table::ColumnRead as _;
                let output_columns = input.all_columns()?;
                let nodes = input.column(shape.ordinal(&arguments.node)?);
                if usize::from(input.rows()) == 0 {
                    return Ok(());
                }
                let context = RenderContext::from(arguments.context.as_ref().to_owned());
                let mut results = input.rows().row_numbers()?;
                let requests = input.rows().row_numbers()?.map(|row_number| RenderRequest {
                    node: nodes.at(row_number).low_ordinal(),
                    context: &context,
                });
                resources.renderer().render(requests, |result| {
                    let Some(at) = results.next() else {
                        return Err(OperatorFault::WrongBinding);
                    };
                    match result {
                        RenderOutcome::NotApplicable => (),
                        RenderOutcome::Rendered(id) => {
                            writer.with_field(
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
