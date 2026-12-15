//! Catalog and execution behavior for the group-min operator.
use crate::kernels::concepts::unary::interface::UnaryIo;
use crate::operands::types::{SortDirection, StepInputs};
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort as _;
use crate::run::concepts::resources::service as groups;

use crate::operator_catalog::types::GroupOrderArguments;

/// The input steps read by this call, in written order.
fn inputs(arguments: &GroupOrderArguments) -> StepInputs {
    StepInputs(vec![arguments.from])
}

use crate::operator_catalog::concepts::columns::service::first;
use crate::operator_catalog::errors::OperatorFault;
use crate::run::concepts::row_groups::schema::Groups;
use ryo_table::table::schema::Shape;
/// Derive this operator’s output columns without reading any rows.
fn shape(_: &GroupOrderArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    Ok(first(shapes)?.clone())
}

item!(GroupMinItem, GroupMin, GroupOrderArguments);

impl<'scan, Session>
    crate::kernels::concepts::group_min_kernel::interface::GroupMinKernelServicePort for Session
where
    Session: crate::kernels::concepts::unary::interface::UnaryServicePort<'scan>,
{
    type Arguments = GroupOrderArguments;
    /// Retain every row tied for the minimum signed order in its group.
    fn group_min(
        &mut self,
        shape: &Shape,
        arguments: &GroupOrderArguments,
        file_domain: crate::operands::types::FileDomain,
    ) -> Result<(), OperatorFault> {
        use crate::operator_catalog::concepts::observation::interface::ObservationServicePort as _;
        use instrumentation::Instruments as _;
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
        file_domain: crate::operands::types::FileDomain,
    ) -> Result<(), OperatorFault> {
        use crate::operator_catalog::concepts::columns::interface::RowWriteServicePort as _;
        use ryo_table::stored_read::interface::StoredReadServicePort as _;
        use ryo_table::table_columns::interface::TableColumnsServicePort as _;

        use crate::operator_catalog::concepts::columns::service::{ordinal, ordinals, row_numbers};
        use ryo_table::{
            column_read::interface::ColumnReadServicePort as _, table::types::CellKind,
        };
        let UnaryIo { source, writer, .. } = self.active_io();
        let key_ords = ordinals(shape, &arguments.keys)?;
        let shape_cols = shape.as_ref();
        let non_file: Vec<ryo_table::table::schema::ColumnNumber> = if file_domain
            == crate::operands::types::FileDomain::SingleFileClean
            && key_ords.len() >= 2
        {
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
        let keys = source.cursors(hash_ords);
        let columns = (0..usize::from(source.width()))
            .map(|n| {
                u32::try_from(n)
                    .map(ryo_table::table::schema::ColumnNumber::from)
                    .map_err(|_overflow| OperatorFault::ShapeMismatch)
            })
            .collect::<Result<Vec<_>, _>>()?;
        let order = source.column(ordinal(shape, &arguments.order)?);
        let mut groups = Groups::<Option<i64>>::default();
        let mut selected = Vec::new();
        for number in row_numbers(source.rows())? {
            let group = groups::position(&mut groups, &keys, number);
            let value = u64::from(order.at(number)).cast_signed();
            let best = groups::data(&mut groups, group)?;
            *best = Some(best.map_or(value, |previous| match order_by {
                SortDirection::Descending => previous.max(value),
                SortDirection::Ascending => previous.min(value),
            }));
        }
        for number in row_numbers(source.rows())? {
            let group = groups::position(&mut groups, &keys, number);
            if *groups::data(&mut groups, group)? == Some(u64::from(order.at(number)).cast_signed())
            {
                selected.push(number);
            }
        }
        writer.gather(source, &selected, &columns);
        Ok(())
    }
}
