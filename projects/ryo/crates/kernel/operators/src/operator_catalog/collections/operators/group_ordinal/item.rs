//! Catalog and execution behavior for the group-ordinal operator.
use crate::kernels::concepts::group_ordinal_kernel::interface::GroupOrdinalKernelServicePort;
use crate::kernels::concepts::group_worker::interface::GroupWorkerServicePort;
use crate::kernels::concepts::unary::interface::{UnaryIo, UnaryServicePort};
use crate::operands::types::StepInputs;
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort as _;
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort as _;
use crate::operator_catalog::concepts::paired_columns::schema::{
    DeclaredFieldIndex, DeclaredFieldIndices, ExtendedFields,
};
use crate::operator_catalog::concepts::paired_columns::schema::{InputShapes, RowNumbers};
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort as _;
use crate::operator_catalog::concepts::row_write::schema::ProjectedRow;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::GroupOrdinalArguments;
use crate::run::concepts::group_keys::interface::GroupKeysServicePort as _;
use crate::run::concepts::row_groups::interface::RowGroupsServicePort;
use crate::run::concepts::row_groups::schema::Groups;
use instrumentation::Instruments as _;
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};
use ryo_table::table_columns::interface::TableColumnsServicePort as _;

/// The input steps read by this call, in written order.
fn inputs(arguments: &GroupOrdinalArguments) -> StepInputs {
    StepInputs(vec![arguments.from])
}

/// Derive this operator’s output columns without reading any rows.
fn shape(arguments: &GroupOrdinalArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    Ok(Shape::from(ExtendedFields(
        <&Shape>::try_from(InputShapes(shapes))?,
        [ShapeColumn {
            name: arguments.output.clone(),
            kind: CellKind::Number,
        }],
    )))
}

impl<'scan, Session> GroupOrdinalKernelServicePort for Session
where
    Session: UnaryServicePort<'scan>,
{
    type Arguments = GroupOrdinalArguments;
    /// For each first distinct row, append the number of distinct rows in its group at a lower order.
    fn group_ordinal(
        &mut self,
        shape: &Shape,
        arguments: &GroupOrdinalArguments,
    ) -> Result<(), OperatorFault> {
        let owner = self.worker();
        let grouping = owner.row_groups();
        let UnaryIo { source, writer, .. } = self.active_io();

        owner.operation_observer().measure(
            concat!(module_path!(), stringify!(::run)).into(),
            || {
                let whole = source.all_columns()?;
                let key = source.cursors(&Vec::from(DeclaredFieldIndices::try_from((
                    shape,
                    arguments.keys.as_slice(),
                ))?));
                let order = source.column(ColumnNumber::from(DeclaredFieldIndex::try_from((
                    shape,
                    &arguments.order,
                ))?));
                let mut distinct = Groups::<()>::default();
                let mut groups = Groups::<Vec<i64>>::default();
                let mut emitted = Vec::new();
                let projected = <<Session::Worker as GroupWorkerServicePort>::Groups as RowGroupsServicePort>::Keys::from((grouping, &key));
                let unique = <<Session::Worker as GroupWorkerServicePort>::Groups as RowGroupsServicePort>::Keys::from((grouping, whole.as_ref()));
                for index in RowNumbers::try_from(source.rows())? {
                    if unique.position(&mut distinct, index).0 < emitted.len() {
                        continue;
                    }
                    let group = projected.position(&mut groups, index);
                    grouping
                        .data(&mut groups, group)?
                        .push(u64::from(order.at(index)).cast_signed());
                    emitted.push((index, group));
                }
                let ranks = groups
                    .into_iter()
                    .map(|mut record| {
                        record.value.sort_unstable();
                        record.value
                    })
                    .collect::<Vec<_>>();
                for (index, group) in emitted {
                    let value = u64::from(order.at(index)).cast_signed();
                    let Some(group_ranks) = ranks.get(group.0) else {
                        return Err(OperatorFault::NotRun);
                    };
                    let rank = group_ranks.partition_point(|other| *other < value);
                    let suffix = u64::try_from(rank)
                        .map_err(|_overflow| OperatorFault::ShapeMismatch)?
                        .into();
                    writer.project_row(ProjectedRow::from((
                        &whole,
                        index,
                        CellKind::Number,
                        suffix,
                    )));
                }
                Ok(())
            },
        )
    }
}

item!(GroupOrdinalItem, GroupOrdinal, GroupOrdinalArguments);
