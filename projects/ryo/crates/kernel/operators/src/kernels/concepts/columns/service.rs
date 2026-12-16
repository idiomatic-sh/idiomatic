//! Row and single-row column cursor trait implementations.
use super::interface::ColumnsServicePort;
use super::schema::{OpenedColumns, Pick, ProjectedColumn};
use crate::operands::types::{OutputColumn, Side};
use crate::operator_catalog::collections::operators::ordered_match::types::Input;
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort as _;
use crate::operator_catalog::concepts::columns::interface::ColumnsServicePort as Paired;
use crate::operator_catalog::concepts::columns::schema::DeclaredFieldIndex;
use crate::operator_catalog::concepts::ordered_match_groups::interface::OrderedMatchGroupsServicePort;
use crate::operator_catalog::concepts::ordered_pair::interface::OrderedPairServicePort;
use crate::operator_catalog::errors::OperatorFault;
use instrumentation::Instruments as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table_columns::interface::TableColumnsServicePort as TableColumns;

impl<'scan, S> ColumnsServicePort<'scan> for S
where
    S: Paired<'scan, 0, Right = <S as Paired<'scan, 0>>::Left>,
{
    fn ordered_pair<'a>(&'a mut self) -> impl OrderedPairServicePort + 'a
    where
        'scan: 'a,
        Self::Matcher: OrderedMatchGroupsServicePort,
    {
        <Self::Matcher as OrderedMatchGroupsServicePort>::Pair::from((
            self.matcher().group_policy(),
            self,
        ))
    }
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
