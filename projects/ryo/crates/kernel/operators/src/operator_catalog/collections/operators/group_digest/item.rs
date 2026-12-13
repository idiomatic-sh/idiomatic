//! Arguments of the group-digest operator.
use crate::operator_catalog::concepts::arguments::types::StepInputs;
use crate::operator_catalog::concepts::column_field::interface::ColumnField as _;
use crate::operator_catalog::concepts::input_shapes::interface::InputShapes as _;
use crate::operator_catalog::concepts::read_columns::interface::ReadColumns as _;
use crate::operator_catalog::concepts::row_numbers::interface::RowNumbers as _;
use crate::operator_catalog::concepts::shape_columns::interface::ShapeColumns as _;
use crate::prepare::concepts::steps::types::StepNumber;
use crate::run::concepts::resources::interface::Resources;
use crate::run::concepts::resources::service as groups;

/// Partition keys and result names for distinct-value digests.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct GroupDigestArguments {
    /// Input step furnishing the source rows.
    pub from: StepNumber,
    /// Columns identifying each partition, in written order.
    pub keys: Vec<ryo_table::ColumnName>,
    /// Column containing the values to count and digest once.
    pub distinct: ryo_table::ColumnName,
    /// Name of the output digest column.
    pub digest: ryo_table::ColumnName,
    /// Name of the output count column.
    pub count: ryo_table::ColumnName,
}

/// The input steps read by this call, in written order.
fn inputs(arguments: &GroupDigestArguments) -> StepInputs {
    StepInputs(vec![arguments.from])
}

use crate::operator_catalog::errors::OperatorFault;
use crate::run::concepts::row_groups::schema::Groups;
use ryo_table::{CellKind, Shape};
/// Derive this operator’s output columns without reading any rows.
fn shape(arguments: &GroupDigestArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    let source = shapes.primary()?;
    let mut output = source.pick(&arguments.keys)?;
    let _distinct_column = source.named(&arguments.distinct)?;
    output.extend([
        arguments.digest.field(CellKind::Number),
        arguments.count.field(CellKind::Number),
    ]);
    Ok(output.into())
}

/// Digest of the original typed value bytes, kept distinct within a single group.
#[derive(Clone, Copy, Eq, Hash, Ord, PartialEq, PartialOrd)]
struct ValueDigest(u64);

impl<Owner: crate::operator_catalog::concepts::observation::interface::OperationInstruments>
    super::super::interface::GroupDigestKernel for Owner
{
    type Arguments = GroupDigestArguments;
    /// Hash typed values, sort the distinct hashes, then fold them in deterministic order.
    fn group_digest(
        &self,
        source: &impl ryo_table::TableColumns,
        shape: &Shape,
        arguments: &GroupDigestArguments,
        resources: &mut impl Resources,
        file: ryo_table::CellWord,
        writer: &mut impl crate::operator_catalog::concepts::columns::interface::RowWrite,
    ) -> Result<(), OperatorFault> {
        use instrumentation::Instruments as _;
        self.operation_observer()
            .measure(concat!(module_path!(), stringify!(::run)).into(), || {
                use ryo_symbols::Lookup as _;
                use ryo_table::ColumnRead as _;
                use std::hash::Hasher as _;
                let columns = shape.ordinals(&arguments.keys)?;
                let keys = source.cursors(&columns);
                let at = shape.ordinal(&arguments.distinct)?;
                let distinct = source.column(at);
                let kind = source.kind(at);
                let mut groups = Groups::<rustc_hash::FxHashSet<ValueDigest>>::default();
                for index in source.rows().row_numbers()? {
                    let word = distinct.at(index);
                    let value = u64::from(word);
                    let mut hash = rustc_hash::FxHasher::default();
                    match kind {
                        CellKind::Symbol => hash.write(<&[u8]>::from(
                            resources.symbols().text(
                                u32::try_from(value)
                                    .map_err(|_cause| OperatorFault::ShapeMismatch)?
                                    .into(),
                            ),
                        )),
                        CellKind::File => hash.write(<&[u8]>::from(resources.path(word))),
                        CellKind::Flag => hash.write_u8(u8::from(value == 1)),
                        CellKind::Number => hash.write_i64(value.cast_signed()),
                        CellKind::Node => hash.write_u64((u64::from(file) << 32) | value),
                        CellKind::Span if value == u64::MAX => {
                            hash.write(<&str>::from(ryo_relations::UNLOCATED).as_bytes());
                        }
                        CellKind::Span => hash.write_i64((value >> u32::BITS).cast_signed()),
                    }
                    let group = groups::position(&mut groups, &keys, index);
                    let _inserted =
                        groups::data(&mut groups, group)?.insert(ValueDigest(hash.finish()));
                }
                let mut hashes = Vec::new();
                for crate::run::concepts::row_groups::schema::Group {
                    first,
                    value: values,
                } in groups::ordered(groups)
                {
                    hashes.clear();
                    hashes.extend(values);
                    hashes.sort_unstable();
                    let mut digest = rustc_hash::FxHasher::default();
                    for value in &hashes {
                        digest.write_u64(value.0);
                    }
                    write_digest(
                        source,
                        first,
                        &columns,
                        &keys,
                        digest.finish().into(),
                        hashes.len().into(),
                        writer,
                    );
                }
                Ok(())
            })
    }
}

/// The aggregate emits the complete digest bit pattern before the signed count.
pub(crate) fn write_digest(
    source: &impl ryo_table::StoredRead,
    first: ryo_table::RowNumber,
    columns: &[ryo_table::ColumnNumber],
    keys: &[impl ryo_table::ColumnRead],
    digest: ryo_table::CellWord,
    count: ryo_table::RowCount,
    writer: &mut impl crate::operator_catalog::concepts::columns::interface::RowWrite,
) {
    groups::write_numbers(
        source,
        first,
        columns,
        keys,
        &[digest, groups::count_word(count)],
        writer,
    );
}

item!(GroupDigest, GroupDigestArguments);
