//! Catalog and execution behavior for the group-count operator.
use crate::kernels::concepts::group_count_kernel::interface::GroupCountKernelServicePort;
use crate::kernels::concepts::group_worker::interface::GroupWorkerServicePort;
use crate::kernels::concepts::unary::interface::UnaryServicePort;
use crate::observation::interface::ObservationServicePort as _;
use crate::operands::types::{CountedRows, FileDomain, StepInputs};
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort as _;
use crate::operator_catalog::concepts::paired_columns::schema::{
    DeclaredFieldIndex, DeclaredFieldIndices, SelectedFields,
};
use crate::operator_catalog::concepts::paired_columns::schema::{InputShapes, RowNumbers};
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort as _;
use crate::operator_catalog::concepts::row_write::schema::ProjectedRow;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::GroupCountArguments;
use crate::run::concepts::group_keys::interface::GroupKeysServicePort as _;
use crate::run::concepts::row_groups::interface::RowGroupsServicePort;
use crate::run::concepts::row_groups::schema::{AggregateCount, Group, Groups};
use instrumentation::Instruments as _;
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{CellKind, CellWord, ShapeColumn};
use ryo_table::table_columns::interface::TableColumnsServicePort as _;

/// The input steps read by this call, in written order.
fn inputs(arguments: &GroupCountArguments) -> StepInputs {
    StepInputs(vec![arguments.from])
}

/// Derive this operator’s output columns without reading any rows.
fn shape(arguments: &GroupCountArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    let mut output = Vec::from(SelectedFields::try_from((
        <&Shape>::try_from(InputShapes(shapes))?,
        arguments.keys.as_slice(),
    ))?);
    output.push(ShapeColumn {
        name: arguments.count.clone(),
        kind: CellKind::Number,
    });
    Ok(output.into())
}

impl<'scan, Session> GroupCountKernelServicePort for Session
where
    Session: UnaryServicePort<'scan>,
{
    type Arguments = GroupCountArguments;
    /// Count in first-encounter group order, optionally counting distinct raw values.
    fn group_count(
        &mut self,
        shape: &Shape,
        arguments: &GroupCountArguments,
        file_domain: FileDomain,
    ) -> Result<(), OperatorFault> {
        let owner = self.worker();
        let grouping = owner.row_groups();
        let (source, _, writer) = self.active_io();

        owner.operation_observer().measure(
            concat!(module_path!(), stringify!(::run)).into(),
            || {
                let columns = Vec::from(DeclaredFieldIndices::try_from((shape, arguments.keys.as_slice()))?);
                let keys = source.cursors(&columns);
                let shape_cols = shape.as_ref();
                let non_file_columns: Vec<ColumnNumber> =
                    if file_domain == FileDomain::SingleFileClean && columns.len() >= 2 {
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
                    CountedRows::Distinct(name) => Some(
                        source.column(ColumnNumber::from(DeclaredFieldIndex::try_from((shape, name))?)),
                    ),
                };
                let mut groups = Groups::<usize>::default();
                let projected = <<Session::Worker as GroupWorkerServicePort>::Groups as RowGroupsServicePort>::Keys::from((grouping, &hash_keys));
                if let Some(value) = distinct {
                    let mut distinct_rows = Groups::<()>::default();
                    let mut distinct_keys = hash_keys.clone();
                    distinct_keys.push(value);
                    let mut distinct_count = 0;
                    let unique = <<Session::Worker as GroupWorkerServicePort>::Groups as RowGroupsServicePort>::Keys::from((grouping, &distinct_keys));
                    for index in RowNumbers::try_from(source.rows())? {
                        let distinct_group = unique.position(&mut distinct_rows, index);
                        if distinct_group.0 < distinct_count {
                            continue;
                        }
                        distinct_count += 1;
                        let group = projected.position(&mut groups, index);
                        *grouping.data(&mut groups, group)? += 1;
                    }
                } else {
                    for index in RowNumbers::try_from(source.rows())? {
                        let group = projected.position(&mut groups, index);
                        *grouping.data(&mut groups, group)? += 1;
                    }
                }
                let mut output_kinds = Vec::with_capacity(columns.len() + 1);
                for &column in &columns {
                    output_kinds.push(source.kind(column));
                }
                output_kinds.push(CellKind::Number);
                for Group {
                    first,
                    value: count,
                } in groups
                {
                    let count_word = CellWord::from(AggregateCount(count.into()));
                    let key_count = keys.len() + 1;
                    writer.project_row(ProjectedRow {
                        kinds: output_kinds.iter().copied(),
                        values: (0..key_count).map(|index| {
                            keys.get(index)
                                .map_or(count_word, |cursor| cursor.at(first))
                        }),
                    });
                }
                Ok(())
            },
        )
    }
}

item!(GroupCountItem, GroupCount, GroupCountArguments);
