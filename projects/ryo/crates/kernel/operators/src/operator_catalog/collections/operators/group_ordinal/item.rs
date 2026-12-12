//! Arguments of the group-ordinal operator.
use crate::operator_catalog::concepts::arguments::types::StepInputs;
use crate::prepare::concepts::steps::types::StepNumber;
use crate::run::concepts::resources::service as groups;

/// `group-ordinal`: every row with its place among the rows of its key, in the order column's order.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct GroupOrdinalArguments {
    /// The rows.
    pub from: StepNumber,
    /// The key columns.
    pub keys: Vec<ryo_table::ColumnName>,
    /// The order column.
    pub order: ryo_table::ColumnName,
    /// The column the place is written to.
    pub output: ryo_table::ColumnName,
}

/// The input steps read by this call, in written order.
pub(crate) fn inputs(arguments: &GroupOrdinalArguments) -> StepInputs {
    StepInputs(vec![arguments.from])
}

use crate::operator_catalog::concepts::columns::service::{append, field, first};
use crate::operator_catalog::errors::OperatorFault;
use crate::run::concepts::row_groups::schema::Groups;
use ryo_table::{CellKind, Shape};
/// Derive this operator’s output columns without reading any rows.
pub(crate) fn shape(
    arguments: &GroupOrdinalArguments,
    shapes: &[&Shape],
) -> Result<Shape, OperatorFault> {
    Ok(append(
        first(shapes)?,
        [field(&arguments.output, CellKind::Number)],
    ))
}

impl<Owner: crate::operator_catalog::concepts::observation::interface::OperationInstruments>
    super::super::interface::GroupOrdinalKernel for Owner
{
    type Arguments = GroupOrdinalArguments;
    /// For each first distinct row, append the number of distinct rows in its group at a lower order.
    fn group_ordinal(
        &self,
        source: &impl ryo_table::TableColumns,
        shape: &Shape,
        arguments: &GroupOrdinalArguments,
        writer: &mut impl crate::operator_catalog::concepts::columns::interface::RowWrite,
    ) -> Result<(), OperatorFault> {
        use instrumentation::Instruments as _;
        self.operation_observer()
            .measure(concat!(module_path!(), stringify!(::run)).into(), || {
                use crate::operator_catalog::concepts::columns::service::{
                    all_columns, cursors, ordinal, ordinals, row_numbers,
                };
                use ryo_table::ColumnRead as _;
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
            })
    }
}

item!(GroupOrdinal, GroupOrdinalArguments);
