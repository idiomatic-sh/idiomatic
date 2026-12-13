//! Row and single-row column cursor trait implementations.
use super::schema::ProjectedColumn;
use super::schema::{Pick, Row, Single};
use crate::operator_catalog::collections::operators::ordered_match::types::BoundInput;
use crate::operator_catalog::concepts::arguments::types::OutputColumn;
use crate::operator_catalog::concepts::arguments::types::Side;
use crate::operator_catalog::concepts::column_cache::interface::ColumnCache as _;
use crate::operator_catalog::concepts::shape_columns::interface::ShapeColumns as _;
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::{
    CellKind, CellWord, ColumnNumber, ColumnRead, Count, RowCount, RowNumber, StoredRead,
    TableColumns,
};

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
    fn direct_slice(&self) -> ryo_table::DirectSlice<'_> {
        ryo_table::DirectSlice::Translated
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

impl<Owner: crate::operator_catalog::concepts::observation::interface::OperationInstruments>
    super::interface::OrderedProjection for Owner
{
    fn bind_projection<'a, Rows>(
        &self,
        left: &mut BoundInput<'a, Rows>,
        right: &mut BoundInput<'a, Rows>,
        output: &[OutputColumn],
    ) -> Result<Vec<ProjectedColumn<Rows::Cursor<'a>>>, OperatorFault>
    where
        Rows: TableColumns,
    {
        use instrumentation::Instruments as _;
        self.operation_observer().measure_result(
            concat!(module_path!(), stringify!(::bind_projection)).into(),
            || {
                let mut picks = Vec::with_capacity(output.len());
                for column in output {
                    let (kind, source) = match column.side {
                        Side::Left => {
                            let at = left.shape.ordinal(&column.column)?;
                            (
                                left.columns.reader().kind(at),
                                Pick::Left(left.columns.open_column(at)),
                            )
                        }
                        Side::Right => {
                            let at = right.shape.ordinal(&column.column)?;
                            (
                                right.columns.reader().kind(at),
                                Pick::Right(right.columns.open_column(at)),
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
