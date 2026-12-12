//! Arguments of the project operator.
use crate::operator_catalog::collections::operators::interface::ProjectKernel;
use crate::operator_catalog::concepts::arguments::types::StepInputs;
use crate::operator_catalog::concepts::observation::interface::OperationInstruments;
use crate::prepare::concepts::steps::types::StepNumber;
use crate::run::concepts::row_groups::interface::DistinctProjection as _;
use instrumentation::Instruments as _;

/// `project`: the distinct rows of some columns of the input.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ProjectArguments {
    /// The rows.
    pub from: StepNumber,
    /// The columns kept.
    pub columns: Vec<ryo_table::ColumnName>,
}

/// The input steps read by this call, in written order.
pub(crate) fn inputs(arguments: &ProjectArguments) -> StepInputs {
    StepInputs(vec![arguments.from])
}

use crate::operator_catalog::concepts::columns::service::{first, pick};
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::Shape;
/// Derive this operator’s output columns without reading any rows.
pub(crate) fn shape(
    arguments: &ProjectArguments,
    shapes: &[&Shape],
) -> Result<Shape, OperatorFault> {
    Ok(pick(first(shapes)?, &arguments.columns)?.into())
}

item!(Project, ProjectArguments, bind_recipe);

/// Resolve this operation's immutable fields while its input schemas and query dictionary are available.
fn bind_recipe(
    arguments: &ProjectArguments,
    inputs: &[&Shape],
    _symbols: &mut impl ryo_symbols::Intern,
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

impl<Owner: OperationInstruments> ProjectKernel for Owner {
    /// Emit the first occurrence of each projection using one store gather in input order.
    fn project<W>(
        &self,
        source: &impl ryo_table::TableColumns,
        selected: &[ryo_table::ColumnNumber],
        writer: &mut W,
        seen: &mut crate::run::concepts::row_groups::schema::DistinctRows,
        kept: &mut Vec<ryo_table::RowNumber>,
    ) -> Result<(), OperatorFault>
    where
        W: crate::operator_catalog::concepts::columns::interface::RowWrite,
    {
        self.operation_observer().measure(
            concat!(module_path!(), stringify!(::project)).into(),
            || {
                use crate::operator_catalog::concepts::columns::service::{cursors, row_numbers};
                self.first_rows(
                    seen,
                    &cursors(source, selected),
                    row_numbers(source.rows())?,
                    kept,
                );
                writer.gather(source, kept, selected);
                Ok(())
            },
        )
    }
}
