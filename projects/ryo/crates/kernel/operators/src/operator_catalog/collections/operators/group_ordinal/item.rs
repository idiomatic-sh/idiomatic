//! Catalog and execution behavior for the group-ordinal operator.
use crate::kernels::concepts::unary::interface::UnaryIo;
use crate::operands::types::StepInputs;
use crate::run::concepts::resources::service as groups;

use crate::operator_catalog::types::GroupOrdinalArguments;

/// The input steps read by this call, in written order.
fn inputs(arguments: &GroupOrdinalArguments) -> StepInputs {
    StepInputs(vec![arguments.from])
}

use crate::operator_catalog::concepts::columns::service::{append, field, first};
use crate::operator_catalog::errors::OperatorFault;
use crate::run::concepts::row_groups::schema::Groups;
use ryo_table::table::{schema::Shape, types::CellKind};
/// Derive this operator’s output columns without reading any rows.
fn shape(arguments: &GroupOrdinalArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    Ok(append(
        first(shapes)?,
        [field(&arguments.output, CellKind::Number)],
    ))
}

impl<'scan, Session>
    crate::kernels::concepts::group_ordinal_kernel::interface::GroupOrdinalKernelServicePort
    for Session
where
    Session: crate::kernels::concepts::unary::interface::UnaryServicePort<'scan>,
{
    type Arguments = GroupOrdinalArguments;
    /// For each first distinct row, append the number of distinct rows in its group at a lower order.
    fn group_ordinal(
        &mut self,
        shape: &Shape,
        arguments: &GroupOrdinalArguments,
    ) -> Result<(), OperatorFault> {
        use crate::operator_catalog::concepts::observation::interface::ObservationServicePort as _;
        use instrumentation::Instruments as _;
        use ryo_table::stored_read::interface::StoredReadServicePort as _;
        use ryo_table::table_columns::interface::TableColumnsServicePort as _;
        let owner = self.worker();
        let UnaryIo { source, writer, .. } = self.active_io();

        owner.operation_observer().measure(
            concat!(module_path!(), stringify!(::run)).into(),
            || {
                use crate::operator_catalog::concepts::columns::service::{
                    all_columns, cursors, ordinal, ordinals, row_numbers,
                };
                use ryo_table::column_read::interface::ColumnReadServicePort as _;
                let whole = all_columns(source)?;
                let key = cursors(source, &ordinals(shape, &arguments.keys)?);
                let order = source.column(ordinal(shape, &arguments.order)?);
                let mut distinct = Groups::<()>::default();
                let mut groups = Groups::<Vec<i64>>::default();
                let mut emitted = Vec::new();
                for index in row_numbers(source.rows())? {
                    if groups::position(&mut distinct, &whole, index).0 < emitted.len() {
                        continue;
                    }
                    let group = groups::position(&mut groups, &key, index);
                    groups::data(&mut groups, group)?
                        .push(u64::from(order.at(index)).cast_signed());
                    emitted.push((index, group));
                }
                let ranks = groups::ordered(groups)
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
                    crate::operator_catalog::concepts::columns::service::with_field(
                        writer,
                        source,
                        &whole,
                        index,
                        CellKind::Number,
                        suffix,
                    );
                }
                Ok(())
            },
        )
    }
}

item!(GroupOrdinalItem, GroupOrdinal, GroupOrdinalArguments);
