//! Arguments of the rows operator.
use crate::compare::concepts::binding::interface::ScalarCompare;
use crate::operator_catalog::concepts::arguments::types::ConstantRow;
use crate::operator_catalog::concepts::arguments::types::StepInputs;
use crate::operator_catalog::concepts::name::types::OperatorName;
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
use crate::operator_catalog::concepts::columns::service::field;

use ryo_symbols::Intern;
use ryo_table::{CellKind, Shape};

/// A literal table has no upstream relation and obtains its symbols once during binding.
pub(crate) struct Rows;
impl OperatorsItem for Rows {
    type Arguments = SharedRows;
    const NAME: OperatorName = OperatorName::Rows;
    fn inputs(_: &SharedRows) -> StepInputs {
        StepInputs(Vec::new())
    }
    fn shape(arguments: &SharedRows, _: &[&Shape]) -> Result<Shape, OperatorFault> {
        let rows = arguments.as_ref().0.as_ref();
        Ok(rows
            .columns
            .iter()
            .map(|name| field(name, CellKind::Symbol))
            .collect::<Vec<_>>()
            .into())
    }
    fn prepare<C>(
        arguments: &SharedRows,
        _: &[&Shape],
        _: &C,
        symbols: &mut impl Intern,
    ) -> Result<BoundOperation, OperatorFault>
    where
        C: ScalarCompare,
    {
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
