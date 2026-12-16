//! Catalog and execution behavior for the group-min operator.
use crate::kernels::concepts::group_min_kernel::interface::GroupMinKernelServicePort;
use crate::kernels::concepts::group_worker::interface::GroupWorkerServicePort as _;
use crate::kernels::concepts::unary::interface::{UnaryIo, UnaryServicePort};
use crate::operands::types::{FileDomain, SortDirection, StepInputs};
use crate::operator_catalog::concepts::column_access::factory as column_access;
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort as _;
use crate::operator_catalog::concepts::columns::schema::{
    DeclaredFieldIndex, DeclaredFieldIndices,
};
use crate::operator_catalog::concepts::columns::schema::{InputShapes, RowNumbers};
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort as _;
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort as _;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::GroupOrderArguments;
use crate::run::concepts::group_keys::interface::GroupKeysServicePort as _;
use crate::run::concepts::row_groups::interface::RowGroupsServicePort as _;
use crate::run::concepts::row_groups::schema::Groups;
use instrumentation::Instruments as _;
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::CellKind;
use ryo_table::table_columns::interface::TableColumnsServicePort as _;

/// The input steps read by this call, in written order.
fn inputs(arguments: &GroupOrderArguments) -> StepInputs {
    StepInputs(vec![arguments.from])
}

/// Derive this operator’s output columns without reading any rows.
fn shape(_: &GroupOrderArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    Ok(<&Shape>::try_from(InputShapes(shapes))?.clone())
}

item!(GroupMinItem, GroupMin, GroupOrderArguments);

impl<'scan, Session> GroupMinKernelServicePort for Session
where
    Session: UnaryServicePort<'scan>,
{
    type Arguments = GroupOrderArguments;
    /// Retain every row tied for the minimum signed order in its group.
    fn group_min(
        &mut self,
        shape: &Shape,
        arguments: &GroupOrderArguments,
        file_domain: FileDomain,
    ) -> Result<(), OperatorFault> {
        let owner = self.worker();

        owner
            .operation_observer()
            .measure(concat!(module_path!(), stringify!(::run)).into(), || {
                self.extreme(shape, arguments, SortDirection::Ascending, file_domain)
            })
    }
    /// Retain all rows tied for the group's extreme signed order value, in encounter order.
    fn extreme(
        &mut self,
        shape: &Shape,
        arguments: &GroupOrderArguments,
        order_by: SortDirection,
        file_domain: FileDomain,
    ) -> Result<(), OperatorFault> {
        let grouping = self.worker().row_groups();
        let UnaryIo { source, writer, .. } = self.active_io();
        let key_ords = Vec::try_from(DeclaredFieldIndices(shape, &arguments.keys))?;
        let shape_cols = shape.as_ref();
        let non_file: Vec<ColumnNumber> =
            if file_domain == FileDomain::SingleFileClean && key_ords.len() >= 2 {
                key_ords
                    .iter()
                    .copied()
                    .filter(|&col| {
                        shape_cols
                            .get(usize::try_from(u32::from(col)).unwrap_or(usize::MAX))
                            .is_none_or(|field| field.kind != CellKind::File)
                    })
                    .collect()
            } else {
                Vec::new()
            };
        let hash_ords = if non_file.is_empty() {
            key_ords.as_slice()
        } else {
            non_file.as_slice()
        };
        let keys = column_access::new(source).cursors(hash_ords);
        let columns = (0..usize::from(source.width()))
            .map(|n| {
                u32::try_from(n)
                    .map(ColumnNumber::from)
                    .map_err(|_overflow| OperatorFault::ShapeMismatch)
            })
            .collect::<Result<Vec<_>, _>>()?;
        let order = source.column(ColumnNumber::try_from(DeclaredFieldIndex(
            shape,
            &arguments.order,
        ))?);
        let projected = grouping.bind_columns(&keys);
        let mut groups = Groups::<Option<i64>>::default();
        let mut selected = Vec::new();
        for number in RowNumbers::try_from(source.rows())? {
            let group = projected.position(&mut groups, number);
            let value = u64::from(order.at(number)).cast_signed();
            let best = grouping.data(&mut groups, group)?;
            *best = Some(best.map_or(value, |previous| match order_by {
                SortDirection::Descending => previous.max(value),
                SortDirection::Ascending => previous.min(value),
            }));
        }
        for number in RowNumbers::try_from(source.rows())? {
            let group = projected.position(&mut groups, number);
            if *grouping.data(&mut groups, group)?
                == Some(u64::from(order.at(number)).cast_signed())
            {
                selected.push(number);
            }
        }
        writer.gather(
            column_access::new(source).gathered(&selected, &columns),
            selected.len().into(),
        );
        Ok(())
    }
}
