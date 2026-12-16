//! Row and single-row column cursor trait implementations.
use super::interface::ColumnsServicePort;
use super::schema::{OpenedColumns, Pick, ProjectedColumn, Row, Single};
use crate::operands::types::{OutputColumn, Side};
use crate::operator_catalog::collections::operators::ordered_match::types::Input;
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort as _;
use crate::operator_catalog::concepts::columns::schema::FieldIndex;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::errors::OperatorFault;
use instrumentation::Instruments as _;
use ryo_table::column_read::interface::ColumnReadServicePort as ColumnRead;
use ryo_table::stored_read::interface::StoredReadServicePort as StoredRead;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{CellKind, CellWord, Count, DirectSlice, RowCount, RowNumber};
use ryo_table::table_columns::interface::TableColumnsServicePort as TableColumns;

impl<K, V> StoredRead for Row<K, V>
where
    K: Fn(ColumnNumber) -> CellKind,
    V: Fn(ColumnNumber) -> CellWord,
{
    fn width(&self) -> Count {
        self.width
    }
    fn rows(&self) -> RowCount {
        1.into()
    }
    fn kind(&self, column: ColumnNumber) -> CellKind {
        (self.kind)(column)
    }
    fn cell(&self, _: RowNumber, column: ColumnNumber) -> CellWord {
        (self.value)(column)
    }
}

impl<V> ColumnRead for Single<'_, V>
where
    V: Fn(ColumnNumber) -> CellWord,
{
    fn at(&self, _: RowNumber) -> CellWord {
        (self.read)(self.column)
    }
    fn direct_slice(&self) -> DirectSlice<'_> {
        DirectSlice::Translated
    }
}

impl<K, V> TableColumns for Row<K, V>
where
    K: Fn(ColumnNumber) -> CellKind,
    V: Fn(ColumnNumber) -> CellWord,
{
    type Cursor<'a>
        = Single<'a, V>
    where
        Self: 'a;
    fn column(&self, column: ColumnNumber) -> Self::Cursor<'_> {
        Single {
            read: &self.value,
            column,
        }
    }
}

impl<Owner: ObservationServicePort> ColumnsServicePort for Owner {
    fn bind_projection<'a, Rows>(
        &self,
        left: &Input<'a, Rows>,
        right: &Input<'a, Rows>,
        output: &[OutputColumn],
        left_opened: &mut OpenedColumns<Rows::Cursor<'a>>,
        right_opened: &mut OpenedColumns<Rows::Cursor<'a>>,
    ) -> Result<Vec<ProjectedColumn<Rows::Cursor<'a>>>, OperatorFault>
    where
        Rows: TableColumns,
    {
        self.operation_observer().measure_result(
            concat!(module_path!(), stringify!(::bind_projection)).into(),
            || {
                let mut picks = Vec::with_capacity(output.len());
                for column in output {
                    let (kind, source) = match column.side {
                        Side::Left => {
                            let at =
                                ColumnNumber::try_from(FieldIndex(left.shape, &column.column))?;
                            (
                                left.rows.kind(at),
                                Pick::Left(left.rows.open_column(left_opened, at)),
                            )
                        }
                        Side::Right => {
                            let at =
                                ColumnNumber::try_from(FieldIndex(right.shape, &column.column))?;
                            (
                                right.rows.kind(at),
                                Pick::Right(right.rows.open_column(right_opened, at)),
                            )
                        }
                    };
                    picks.push(ProjectedColumn { kind, source });
                }
                Ok(picks)
            },
        )
    }
}
