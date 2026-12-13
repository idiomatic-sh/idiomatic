//! Arguments of the group-min operator.
use crate::operator_catalog::concepts::arguments::types::{SortDirection, StepInputs};
use crate::operator_catalog::concepts::input_shapes::interface::InputShapes as _;
use crate::operator_catalog::concepts::read_columns::interface::ReadColumns as _;
use crate::operator_catalog::concepts::row_numbers::interface::RowNumbers as _;
use crate::operator_catalog::concepts::shape_columns::interface::ShapeColumns as _;
use crate::prepare::concepts::steps::types::StepNumber;
use crate::run::concepts::resources::service as groups;

/// `group-min` and `group-max`: one row per key, the one with the least (or the greatest) order.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct GroupOrderArguments {
    /// The rows.
    pub from: StepNumber,
    /// The key columns.
    pub keys: Vec<ryo_table::ColumnName>,
    /// The order column.
    pub order: ryo_table::ColumnName,
}

/// The input steps read by this call, in written order.
fn inputs(arguments: &GroupOrderArguments) -> StepInputs {
    StepInputs(vec![arguments.from])
}

use crate::operator_catalog::errors::OperatorFault;
use crate::run::concepts::row_groups::schema::Groups;
use ryo_table::Shape;
/// Derive this operator’s output columns without reading any rows.
fn shape(_: &GroupOrderArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    Ok(shapes.primary()?.clone())
}

/// Retain all rows tied for the group's extreme signed order value, in encounter order.
pub(in crate::operator_catalog::collections::operators) fn extreme(
    source: &impl ryo_table::TableColumns,
    shape: &Shape,
    arguments: &GroupOrderArguments,
    order_by: SortDirection,
    file_domain: crate::operator_catalog::concepts::arguments::types::FileDomain,
    writer: &mut impl crate::operator_catalog::concepts::columns::interface::RowWrite,
) -> Result<(), OperatorFault> {
    use ryo_table::{CellKind, ColumnRead as _};
    let key_ords = shape.ordinals(&arguments.keys)?;
    let shape_cols = ryo_table::table::service::columns(shape);
    let non_file: Vec<ryo_table::ColumnNumber> = if file_domain
        == crate::operator_catalog::concepts::arguments::types::FileDomain::SingleFileClean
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
                .map(ryo_table::ColumnNumber::from)
                .map_err(|_overflow| OperatorFault::ShapeMismatch)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let order = source.column(shape.ordinal(&arguments.order)?);
    let mut groups = Groups::<Option<i64>>::default();
    let mut selected = Vec::new();
    for number in source.rows().row_numbers()? {
        let group = groups::position(&mut groups, &keys, number);
        let value = u64::from(order.at(number)).cast_signed();
        let best = groups::data(&mut groups, group)?;
        *best = Some(best.map_or(value, |previous| match order_by {
            SortDirection::Descending => previous.max(value),
            SortDirection::Ascending => previous.min(value),
        }));
    }
    for number in source.rows().row_numbers()? {
        let group = groups::position(&mut groups, &keys, number);
        if *groups::data(&mut groups, group)? == Some(u64::from(order.at(number)).cast_signed()) {
            selected.push(number);
        }
    }
    writer.gather(source, &selected, &columns);
    Ok(())
}

item!(GroupMin, GroupOrderArguments);

impl<Owner: crate::operator_catalog::concepts::observation::interface::OperationInstruments>
    super::super::interface::GroupMinKernel for Owner
{
    type Arguments = GroupOrderArguments;
    /// Retain every row tied for the minimum signed order in its group.
    fn group_min(
        &self,
        source: &impl ryo_table::TableColumns,
        shape: &Shape,
        arguments: &GroupOrderArguments,
        file_domain: crate::operator_catalog::concepts::arguments::types::FileDomain,
        writer: &mut impl crate::operator_catalog::concepts::columns::interface::RowWrite,
    ) -> Result<(), OperatorFault> {
        use instrumentation::Instruments as _;
        self.operation_observer()
            .measure(concat!(module_path!(), stringify!(::run)).into(), || {
                extreme(
                    source,
                    shape,
                    arguments,
                    SortDirection::Ascending,
                    file_domain,
                    writer,
                )
            })
    }
}
