//! The `columns` service.

use super::interface::{ColumnsServicePort, PairIo};
use super::schema::RowNumbers;
use crate::operator_catalog::concepts::column_access::factory as column_access;
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort as _;
use crate::operator_catalog::concepts::ordered_match_groups::interface::OrderedMatchGroupsServicePort;
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::run::concepts::group_keys::interface::GroupKeysServicePort as _;
use crate::run::concepts::row_groups::interface::RowGroupsServicePort;
use crate::run::concepts::row_groups::schema::{DistinctRows, Occurrence};
use instrumentation::Instruments;
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::RowHit;
use ryo_table::table_columns::interface::TableColumnsServicePort as TableColumns;

/// A single invocation over two independent column providers.
pub(super) struct ColumnsService<'a, I, M, G, L, R, W, const N: usize> {
    /// Recorder installed on the selected match worker.
    kit: &'a I,
    /// Ordered matching operations for these columns.
    matcher: &'a M,
    /// Membership and duplicate checks.
    groups: &'a G,
    /// Primary row stream.
    left: &'a L,
    /// Indexable or column-only right input.
    right: &'a R,
    /// Additional traversal readers, if required.
    related: [&'a R; N],
    /// Exclusive output sink for the step.
    writer: &'a mut W,
}
impl<'a, I, M, G, L, R, W, const N: usize> ColumnsService<'a, I, M, G, L, R, W, N>
where
    I: Instruments,
{
    /// Bind all sources before any cursor is opened.
    pub(super) fn new(
        kit: &'a I,
        matcher: &'a M,
        groups: &'a G,
        left: &'a L,
        right: &'a R,
        related: [&'a R; N],
        writer: &'a mut W,
    ) -> Self {
        Self {
            kit,
            matcher,
            groups,
            left,
            right,
            related,
            writer,
        }
    }
}
impl<'a, I, M, G, L, R, W, const N: usize> ColumnsServicePort<'a, N>
    for ColumnsService<'a, I, M, G, L, R, W, N>
where
    I: Instruments,
    M: OrderedMatchGroupsServicePort,
    G: RowGroupsServicePort,
    L: TableColumns,
    R: TableColumns,
    W: RowWriteServicePort,
{
    type Kit = I;
    type Matcher = M;
    type Left = L;
    type Right = R;
    type Writer = W;
    fn recorder(&self) -> &'a I {
        self.kit
    }
    fn matcher(&self) -> &'a M {
        self.matcher
    }
    fn active_pair(&mut self) -> PairIo<'a, '_, L, R, W, N> {
        PairIo {
            left: self.left,
            right: self.right,
            related: self.related,
            writer: self.writer,
        }
    }
    fn copy_matching(
        &mut self,
        order: &[ColumnNumber],
        expected: RowHit,
    ) -> Result<(), OperatorFault> {
        let kit = self.kit;
        let groups = self.groups;
        let PairIo {
            left,
            right,
            writer,
            ..
        } = self.active_pair();
        let right_columns = column_access::new(right).cursors(order);
        let access = column_access::new(left);
        let left_columns = access.all_columns()?;
        let stored = groups.bind_columns(&right_columns);
        let projected = groups.bind_columns(&left_columns);
        let mut members = DistinctRows::default();
        for row in RowNumbers::try_from(right.rows())? {
            let _new_member = stored.first(&mut members, row);
        }
        let mut emitted = DistinctRows::default();
        kit.measure_result(
            concat!(module_path!(), stringify!(::copy_matching)).into(),
            || {
                for row in RowNumbers::try_from(left.rows())? {
                    if stored.membership(&members, left_columns.iter().map(|column| column.at(row)))
                        == expected
                        && projected.first(&mut emitted, row) == Occurrence::First
                    {
                        RowWriteServicePort::project_row(
                            writer,
                            access.selected(&left_columns, row),
                        );
                    }
                }
                Ok(())
            },
        )
    }
}
