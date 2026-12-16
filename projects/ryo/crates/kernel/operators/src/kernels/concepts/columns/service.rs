//! Row and single-row column cursor trait implementations.
use super::interface::ColumnsServicePort;
use super::schema::{OpenedColumns, Pick, ProjectedColumn, Row, Single};
use crate::operands::types::{OutputColumn, Side};
use crate::operator_catalog::collections::operators::ordered_match::types::Input;
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort as _;
use crate::operator_catalog::concepts::columns::interface::ColumnsServicePort as Paired;
use crate::operator_catalog::concepts::columns::schema::DeclaredFieldIndex;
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

impl<'scan, S> ColumnsServicePort<'scan> for S
where
    S: Paired<'scan, 0, Right = <S as Paired<'scan, 0>>::Left>,
{
    fn bind_projection(
        &mut self,
        left: &Input<'_>,
        right: &Input<'_>,
        output: &[OutputColumn],
        left_opened: &mut OpenedColumns<<Self::Left as TableColumns>::Cursor<'scan>>,
        right_opened: &mut OpenedColumns<<Self::Left as TableColumns>::Cursor<'scan>>,
    ) -> Result<Vec<ProjectedColumn<<Self::Left as TableColumns>::Cursor<'scan>>>, OperatorFault>
    {
        let kit = self.recorder();
        let pair = self.active_pair();
        kit.measure_result(
            concat!(module_path!(), stringify!(::bind_projection)).into(),
            || {
                let mut picks = Vec::with_capacity(output.len());
                for column in output {
                    let (kind, source) = match column.side {
                        Side::Left => {
                            let at = ColumnNumber::try_from(DeclaredFieldIndex(
                                left.shape,
                                &column.column,
                            ))?;
                            (
                                pair.left.kind(at),
                                Pick::Left(pair.left.open_column(left_opened, at)),
                            )
                        }
                        Side::Right => {
                            let at = ColumnNumber::try_from(DeclaredFieldIndex(
                                right.shape,
                                &column.column,
                            ))?;
                            (
                                pair.right.kind(at),
                                Pick::Right(pair.right.open_column(right_opened, at)),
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
