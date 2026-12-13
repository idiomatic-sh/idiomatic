//! Arguments of the group-count operator.
use crate::operator_catalog::concepts::arguments::types::CountedRows;
use crate::operator_catalog::concepts::arguments::types::StepInputs;
use crate::operator_catalog::concepts::column_field::interface::ColumnField as _;
use crate::operator_catalog::concepts::input_shapes::interface::InputShapes as _;
use crate::operator_catalog::concepts::read_columns::interface::ReadColumns as _;
use crate::operator_catalog::concepts::row_numbers::interface::RowNumbers as _;
use crate::operator_catalog::concepts::shape_columns::interface::ShapeColumns as _;
use crate::prepare::concepts::steps::types::StepNumber;
use crate::run::concepts::resources::service as groups;

/// `group-count`: one row per key, with how many rows (or distinct values of a column) it has.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct GroupCountArguments {
    /// The rows counted.
    pub from: StepNumber,
    /// The key columns.
    pub keys: Vec<ryo_table::ColumnName>,
    /// The column the count is written to.
    pub count: ryo_table::ColumnName,
    /// What is counted.
    pub distinct: CountedRows,
}

/// The input steps read by this call, in written order.
fn inputs(arguments: &GroupCountArguments) -> StepInputs {
    StepInputs(vec![arguments.from])
}

use crate::operator_catalog::errors::OperatorFault;
use crate::run::concepts::row_groups::schema::Groups;
use ryo_table::{CellKind, Shape};
/// Derive this operator’s output columns without reading any rows.
fn shape(arguments: &GroupCountArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    let mut output = shapes.primary()?.pick(&arguments.keys)?;
    output.push(arguments.count.field(CellKind::Number));
    Ok(output.into())
}

impl<Owner: crate::operator_catalog::concepts::observation::interface::OperationInstruments>
    super::super::interface::GroupCountKernel for Owner
{
    type Arguments = GroupCountArguments;
    /// Count in first-encounter group order, optionally counting distinct raw values.
    fn group_count(
        &self,
        source: &impl ryo_table::TableColumns,
        shape: &Shape,
        arguments: &GroupCountArguments,
        file_domain: crate::operator_catalog::concepts::arguments::types::FileDomain,
        writer: &mut impl crate::operator_catalog::concepts::columns::interface::RowWrite,
    ) -> Result<(), OperatorFault> {
        use instrumentation::Instruments as _;
        self.operation_observer()
            .measure(concat!(module_path!(), stringify!(::run)).into(), || {
                let columns = shape.ordinals(&arguments.keys)?;
                let keys = source.cursors(&columns);
                let shape_cols = ryo_table::table::service::columns(shape);
                let non_file_columns: Vec<ryo_table::ColumnNumber> = if file_domain
        == crate::operator_catalog::concepts::arguments::types::FileDomain::SingleFileClean
        && columns.len() >= 2
    {
        columns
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
                let hash_keys =
                    if non_file_columns.is_empty() || non_file_columns.len() == columns.len() {
                        keys.clone()
                    } else {
                        source.cursors(&non_file_columns)
                    };
                let distinct = match &arguments.distinct {
                    CountedRows::Every => None,
                    CountedRows::Distinct(name) => Some(source.column(shape.ordinal(name)?)),
                };
                let mut groups = Groups::<usize>::default();
                let mut distinct_rows = Groups::<()>::default();
                let mut distinct_keys = hash_keys.clone();
                if let Some(value) = distinct {
                    distinct_keys.push(value);
                }
                let mut distinct_count = 0;
                for index in source.rows().row_numbers()? {
                    if distinct.is_some() {
                        let group = groups::position(&mut distinct_rows, &distinct_keys, index);
                        if group.0 < distinct_count {
                            continue;
                        }
                        distinct_count += 1;
                    }
                    let group = groups::position(&mut groups, &hash_keys, index);
                    *groups::data(&mut groups, group)? += 1;
                }
                for crate::run::concepts::row_groups::schema::Group {
                    first,
                    value: count,
                } in groups::ordered(groups)
                {
                    groups::write_numbers(
                        source,
                        first,
                        &columns,
                        &keys,
                        &[groups::count_word(count.into())],
                        writer,
                    );
                }
                Ok(())
            })
    }
}

item!(GroupCount, GroupCountArguments);
