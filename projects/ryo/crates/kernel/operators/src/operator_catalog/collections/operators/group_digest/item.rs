//! Catalog and execution behavior for the group-digest operator.
use crate::file_resources::interface::FileResourcesServicePort as _;
use crate::kernels::concepts::group_digest_kernel::interface::GroupDigestKernelServicePort;
use crate::kernels::concepts::group_worker::interface::GroupWorkerServicePort;
use crate::kernels::concepts::unary::interface::UnaryServicePort;
use crate::observation::interface::ObservationServicePort as _;
use crate::operands::types::StepInputs;
use crate::operator_catalog::concepts::column_access::interface::ColumnAccessServicePort as _;
use crate::operator_catalog::concepts::paired_columns::schema::{
    DeclaredFieldIndex, DeclaredFieldIndices, NamedField, SelectedFields,
};
use crate::operator_catalog::concepts::paired_columns::schema::{InputShapes, RowNumbers};
use crate::operator_catalog::concepts::row_write::interface::RowWriteServicePort as _;
use crate::operator_catalog::concepts::row_write::schema::ProjectedRow;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::GroupDigestArguments;
use crate::run::concepts::group_keys::interface::GroupKeysServicePort as _;
use crate::run::concepts::row_groups::interface::RowGroupsServicePort;
use crate::run::concepts::row_groups::schema::{AggregateCount, Group, Groups};
use instrumentation::Instruments as _;
use rustc_hash::{FxHashSet, FxHasher};
use ryo_relations::row_writer::types::ReportText;
use ryo_symbols::lookup::types::TextBytes;
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, CellWord, ShapeColumn};
use ryo_table::table_columns::interface::TableColumnsServicePort as _;
use std::hash::Hasher as _;

/// The input steps read by this call, in written order.
fn inputs(arguments: &GroupDigestArguments) -> StepInputs {
    StepInputs(vec![arguments.from])
}

/// Derive this operator’s output columns without reading any rows.
fn shape(arguments: &GroupDigestArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    let source = <&Shape>::try_from(InputShapes(shapes))?;
    let mut output = Vec::from(SelectedFields::try_from((
        source,
        arguments.keys.as_slice(),
    ))?);
    let _distinct_column = <&ShapeColumn>::try_from(NamedField(source, &arguments.distinct))?;
    output.extend([
        ShapeColumn {
            name: arguments.digest.clone(),
            kind: CellKind::Number,
        },
        ShapeColumn {
            name: arguments.count.clone(),
            kind: CellKind::Number,
        },
    ]);
    Ok(output.into())
}

/// Digest of the original typed value bytes, kept distinct within a single group.
#[derive(Clone, Copy, Eq, Hash, Ord, PartialEq, PartialOrd)]
struct ValueDigest(u64);

impl<'scan, Session> GroupDigestKernelServicePort for Session
where
    Session: UnaryServicePort<'scan>,
{
    type Arguments = GroupDigestArguments;
    /// Hash typed values, sort the distinct hashes, then fold them in deterministic order.
    fn group_digest(
        &mut self,
        shape: &Shape,
        arguments: &GroupDigestArguments,
        file: CellWord,
    ) -> Result<(), OperatorFault> {
        let owner = self.worker();
        let grouping = owner.row_groups();
        let (source, resources, writer) = self.active_io();

        owner.operation_observer().measure(
            concat!(module_path!(), stringify!(::run)).into(),
            || {
                let columns = Vec::from(DeclaredFieldIndices::try_from((shape, arguments.keys.as_slice()))?);
                let keys = source.cursors(&columns);
                let at = ColumnNumber::from(DeclaredFieldIndex::try_from((shape, &arguments.distinct))?);
                let distinct = source.column(at);
                let kind = source.kind(at);
                let projected = <<Session::Worker as GroupWorkerServicePort>::Groups as RowGroupsServicePort>::Keys::from((grouping, &keys));
                let mut groups = Groups::<FxHashSet<ValueDigest>>::default();
                for index in RowNumbers::try_from(source.rows())? {
                    let word = distinct.at(index);
                    let value = u64::from(word);
                    let mut hash = FxHasher::default();
                    match kind {
                        CellKind::Symbol => {
                            hash.write(<&[u8]>::from(TextBytes::from(
                                &resources.symbols()[u32::try_from(value)
                                    .map_err(|_cause| OperatorFault::ShapeMismatch)?
                                    .into()],
                            )));
                        }
                        CellKind::File => hash.write(<&[u8]>::from(resources.path(word))),
                        CellKind::Flag => hash.write_u8(u8::from(value == 1)),
                        CellKind::Number => hash.write_i64(value.cast_signed()),
                        CellKind::Node => hash.write_u64((u64::from(file) << 32) | value),
                        CellKind::Span if value == u64::MAX => {
                            hash.write(<&str>::from(ReportText::UNLOCATED).as_bytes());
                        }
                        CellKind::Span => hash.write_i64((value >> u32::BITS).cast_signed()),
                    }
                    let group = projected.position(&mut groups, index);
                    let _inserted = grouping
                        .data(&mut groups, group)?
                        .insert(ValueDigest(hash.finish()));
                }
                let mut hashes = Vec::new();
                for Group {
                    first,
                    value: values,
                } in groups
                {
                    hashes.clear();
                    hashes.extend(values);
                    hashes.sort_unstable();
                    let mut digest = FxHasher::default();
                    for value in &hashes {
                        digest.write_u64(value.0);
                    }

                    let digest_word = CellWord::from(digest.finish());
                    let count_word = CellWord::from(AggregateCount(hashes.len().into()));
                    let tail_kinds = [CellKind::Number, CellKind::Number];
                    let tail_values = [digest_word, count_word];
                    writer.project_row(ProjectedRow {
                        kinds: (0..columns.len() + tail_kinds.len()).map(|index| {
                            columns
                                .get(index)
                                .map(|&column| source.kind(column))
                                .or_else(|| {
                                    tail_kinds.get(index.saturating_sub(columns.len())).copied()
                                })
                                .unwrap_or(CellKind::Number)
                        }),
                        values: (0..keys.len() + tail_values.len()).map(|index| {
                            keys.get(index)
                                .map(|cursor| cursor.at(first))
                                .or_else(|| {
                                    tail_values.get(index.saturating_sub(keys.len())).copied()
                                })
                                .unwrap_or(count_word)
                        }),
                    });
                }
                Ok(())
            },
        )
    }
}

item!(GroupDigestItem, GroupDigest, GroupDigestArguments);
