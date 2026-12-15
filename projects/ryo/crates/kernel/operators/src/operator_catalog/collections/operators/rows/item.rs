//! Catalog and execution behavior for the rows operator.
use crate::operands::types::StepInputs;
use crate::operator_catalog::concepts::row_output::interface::RowOutputServicePort as _;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorName;

use crate::operator_catalog::types::SharedRows;

use super::super::interface::OperatorsItem;

use crate::operator_catalog::concepts::columns::service::field;

use ryo_table::table::{schema::Shape, types::CellKind};

/// A literal table has no upstream relation and obtains its symbols once during binding.
#[derive(Clone, Debug)]
pub(super) struct RowsItem<'a>(pub(super) &'a SharedRows);
impl OperatorsItem for RowsItem<'_> {
    const NAME: OperatorName = OperatorName::Rows;
    fn name(&self) -> OperatorName {
        Self::NAME
    }
    fn inputs(&self) -> StepInputs {
        StepInputs(Vec::new())
    }
    fn shape(&self, _: &[&Shape]) -> Result<Shape, OperatorFault> {
        let rows = self.0.as_ref().0.as_ref();
        Ok(rows
            .columns
            .iter()
            .map(|name| field(name, CellKind::Symbol))
            .collect::<Vec<_>>()
            .into())
    }
    fn prepare(
        &self,
        _: &[&Shape],
    ) -> Result<crate::operator_catalog::types::SelectedRecipe, OperatorFault> {
        Ok(crate::operator_catalog::types::SelectedRecipe::Rows(
            self.0.clone(),
        ))
    }
}

impl<Owner: crate::operator_catalog::concepts::observation::interface::ObservationServicePort>
    crate::kernels::concepts::rows_kernel::interface::RowsKernelServicePort for Owner
{
    /// Write a bound table of symbol literals.
    fn write_rows(
        &self,
        rows: &[Box<[ryo_symbols::lookup::types::TextId]>],
        out: &mut impl crate::operator_catalog::concepts::columns::interface::RowWriteServicePort,
    ) {
        use instrumentation::Instruments as _;
        self.operation_observer().measure(
            concat!(module_path!(), stringify!(::run)).into(),
            || {
                for row in rows {
                    out.append_row(
                        row.len().into(),
                        |_| CellKind::Symbol,
                        |column| {
                            usize::try_from(u32::from(column)).map_or_else(
                                |_| 0.into(),
                                |index| {
                                    row.get(index).map_or_else(
                                        || 0.into(),
                                        |id| u64::from(u32::from(*id)).into(),
                                    )
                                },
                            )
                        },
                    );
                }
            },
        );
    }
}
