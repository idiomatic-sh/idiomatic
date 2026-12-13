//! Arguments of the rows operator.
use crate::operator_catalog::concepts::arguments::types::ConstantRow;
use crate::operator_catalog::concepts::arguments::types::StepInputs;
use crate::operator_catalog::concepts::column_field::interface::ColumnField as _;
use crate::operator_catalog::concepts::name::types::OperatorName;
use crate::operator_catalog::concepts::write_projection::interface::WriteProjection as _;
use crate::operator_catalog::errors::OperatorFault;

/// `rows`: a constant table.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct RowsArguments {
    /// The rows, each its cells in column order.
    pub rows: Vec<ConstantRow>,
    /// The columns.
    pub columns: Vec<ryo_table::ColumnName>,
}

/// Literal rows shared between plan records.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SharedRows(RowStorage);

/// Literal records shared between plans which read the same authored rows.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct RowStorage(pub std::sync::Arc<RowsArguments>);

impl AsRef<RowStorage> for SharedRows {
    fn as_ref(&self) -> &RowStorage {
        &self.0
    }
}

impl From<RowsArguments> for SharedRows {
    fn from(value: RowsArguments) -> Self {
        Self(RowStorage(std::sync::Arc::new(value)))
    }
}

use super::super::interface::OperatorsItem;
use crate::kernels::concepts::recipe::types::BoundOperation;

use ryo_symbols::Intern;
use ryo_table::{CellKind, Shape};

/// A literal table has no upstream relation and obtains its symbols once during binding.
#[derive(Clone, Debug)]
pub(crate) struct Rows;
impl OperatorsItem for Rows {
    type Arguments = SharedRows;
    const NAME: OperatorName = OperatorName::Rows;
    fn inputs(&self, _: &SharedRows) -> StepInputs {
        StepInputs(Vec::new())
    }
    fn shape(&self, arguments: &SharedRows, _: &[&Shape]) -> Result<Shape, OperatorFault> {
        let rows = arguments.as_ref().0.as_ref();
        Ok(rows
            .columns
            .iter()
            .map(|name| name.field(CellKind::Symbol))
            .collect::<Vec<_>>()
            .into())
    }
    fn prepare(
        &self,
        arguments: &SharedRows,
        _: &[&Shape],
        symbols: &mut impl Intern,
    ) -> Result<BoundOperation, OperatorFault> {
        let arguments = arguments.as_ref().0.as_ref();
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
