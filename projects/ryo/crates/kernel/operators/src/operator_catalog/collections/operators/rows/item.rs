//! Catalog and execution behavior for the rows operator.
use super::super::interface::OperatorsItem;
use crate::kernels::concepts::rows_kernel::interface::RowsKernelServicePort;
use crate::operands::types::StepInputs;
use crate::operator_catalog::concepts::columns::interface::RowWriteServicePort;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::concepts::row_output::interface::RowOutputServicePort as _;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::{OperatorName, SelectedRecipe, SharedRows};
use instrumentation::Instruments as _;
use ryo_symbols::lookup::types::TextId;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};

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
        let rows = self.0.as_ref();
        Ok(rows
            .columns
            .iter()
            .map(|name| ShapeColumn {
                name: name.clone(),
                kind: CellKind::Symbol,
            })
            .collect::<Vec<_>>()
            .into())
    }
    fn prepare(&self, _: &[&Shape]) -> Result<SelectedRecipe, OperatorFault> {
        Ok(SelectedRecipe::Rows(self.0.clone()))
    }
}

impl<Owner: ObservationServicePort> RowsKernelServicePort for Owner {
    /// Write a bound table of symbol literals.
    fn write_rows(&self, rows: &[Box<[TextId]>], out: &mut impl RowWriteServicePort) {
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
