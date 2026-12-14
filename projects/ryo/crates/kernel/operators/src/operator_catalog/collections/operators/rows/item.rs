//! Catalog and execution behavior for the rows operator.
use crate::operator_catalog::concepts::arguments::types::StepInputs;
use crate::operator_catalog::concepts::name::types::OperatorName;
use crate::operator_catalog::errors::OperatorFault;

use crate::operator_catalog::types::SharedRows;

use super::super::interface::OperatorsItem;
use crate::kernels::concepts::recipe::types::BoundOperation;
use crate::operator_catalog::concepts::columns::service::field;

use ryo_symbols::Intern;
use ryo_table::{CellKind, Shape};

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
        symbols: &mut impl Intern,
    ) -> Result<BoundOperation, OperatorFault> {
        let arguments = self.0.as_ref().0.as_ref();
        let mut rows = Vec::with_capacity(arguments.rows.len());
        for row in &arguments.rows {
            if row.cells.len() != arguments.columns.len() {
                return Err(OperatorFault::LiteralRowWidth);
            }
            rows.push(
                row.cells
                    .iter()
                    .map(|text| symbols.intern(text.as_ref().as_bytes().into()))
                    .collect(),
            );
        }
        Ok(BoundOperation::Rows(rows.into()))
    }
}

impl<Owner: crate::operator_catalog::concepts::observation::interface::OperationInstruments>
    super::super::interface::RowsKernel for Owner
{
    /// Write a bound table of symbol literals.
    fn write_rows(
        &self,
        rows: &[Box<[ryo_symbols::TextId]>],
        out: &mut impl crate::operator_catalog::concepts::columns::interface::RowWrite,
    ) {
        use instrumentation::Instruments as _;
        self.operation_observer().measure(
            concat!(module_path!(), stringify!(::run)).into(),
            || {
                for row in rows {
                    crate::operator_catalog::concepts::columns::service::append_row(
                        out,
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
