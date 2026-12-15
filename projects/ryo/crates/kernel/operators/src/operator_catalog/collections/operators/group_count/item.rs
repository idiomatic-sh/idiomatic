//! Catalog and execution behavior for the group-count operator.
use crate::kernels::concepts::unary::interface::UnaryIo;
use crate::operands::types::CountedRows;
use crate::operands::types::StepInputs;
use crate::run::concepts::resources::service as groups;

use crate::operator_catalog::types::GroupCountArguments;

/// The input steps read by this call, in written order.
fn inputs(arguments: &GroupCountArguments) -> StepInputs {
    StepInputs(vec![arguments.from])
}

use crate::operator_catalog::concepts::columns::service::{field, first, pick};
use crate::operator_catalog::errors::OperatorFault;
use crate::run::concepts::row_groups::schema::Groups;
use ryo_table::table::{schema::Shape, types::CellKind};
/// Derive this operator’s output columns without reading any rows.
fn shape(arguments: &GroupCountArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    let mut output = pick(first(shapes)?, &arguments.keys)?;
    output.push(field(&arguments.count, CellKind::Number));
    Ok(output.into())
}

impl<'scan, Session>
    crate::kernels::concepts::group_count_kernel::interface::GroupCountKernelServicePort for Session
where
    Session: crate::kernels::concepts::unary::interface::UnaryServicePort<'scan>,
{
    type Arguments = GroupCountArguments;
    /// Count in first-encounter group order, optionally counting distinct raw values.
    fn group_count(
        &mut self,
        shape: &Shape,
        arguments: &GroupCountArguments,
        file_domain: crate::operands::types::FileDomain,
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
                    cursors, ordinal, ordinals, row_numbers,
                };
                let columns = ordinals(shape, &arguments.keys)?;
                let keys = cursors(source, &columns);
                let shape_cols = shape.as_ref();
                let non_file_columns: Vec<ryo_table::table::schema::ColumnNumber> = if file_domain
                    == crate::operands::types::FileDomain::SingleFileClean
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
                        cursors(source, &non_file_columns)
                    };
                let distinct = match &arguments.distinct {
                    CountedRows::Every => None,
                    CountedRows::Distinct(name) => Some(source.column(ordinal(shape, name)?)),
                };
                let mut groups = Groups::<usize>::default();
                let mut distinct_rows = Groups::<()>::default();
                let mut distinct_keys = hash_keys.clone();
                if let Some(value) = distinct {
                    distinct_keys.push(value);
                }
                let mut distinct_count = 0;
                for index in row_numbers(source.rows())? {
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
                    crate::operator_catalog::concepts::columns::service::write_numbers(
                        source,
                        first,
                        &columns,
                        &keys,
                        &[groups::count_word(count.into())],
                        writer,
                    );
                }
                Ok(())
            },
        )
    }
}

item!(GroupCountItem, GroupCount, GroupCountArguments);
