//! Catalog and execution behavior for the group-digest operator.
use crate::kernels::concepts::unary::interface::UnaryIo;
use crate::operands::types::StepInputs;
use crate::run::concepts::resources::interface::Resources as _;
use crate::run::concepts::resources::service as groups;

use crate::operator_catalog::types::GroupDigestArguments;

/// The input steps read by this call, in written order.
fn inputs(arguments: &GroupDigestArguments) -> StepInputs {
    StepInputs(vec![arguments.from])
}

use crate::operator_catalog::concepts::columns::service::{field, first, named, pick};
use crate::operator_catalog::errors::OperatorFault;
use crate::run::concepts::row_groups::schema::Groups;
use ryo_table::table::{schema::Shape, types::CellKind};
/// Derive this operator’s output columns without reading any rows.
fn shape(arguments: &GroupDigestArguments, shapes: &[&Shape]) -> Result<Shape, OperatorFault> {
    let source = first(shapes)?;
    let mut output = pick(source, &arguments.keys)?;
    let _distinct_column = named(source, &arguments.distinct)?;
    output.extend([
        field(&arguments.digest, CellKind::Number),
        field(&arguments.count, CellKind::Number),
    ]);
    Ok(output.into())
}

/// Digest of the original typed value bytes, kept distinct within a single group.
#[derive(Clone, Copy, Eq, Hash, Ord, PartialEq, PartialOrd)]
struct ValueDigest(u64);

impl<'scan, Session>
    crate::kernels::concepts::group_digest_kernel::interface::GroupDigestKernelServicePort
    for Session
where
    Session: crate::kernels::concepts::unary::interface::UnaryServicePort<'scan>,
{
    type Arguments = GroupDigestArguments;
    /// Hash typed values, sort the distinct hashes, then fold them in deterministic order.
    fn group_digest(
        &mut self,
        shape: &Shape,
        arguments: &GroupDigestArguments,
        file: ryo_table::table::types::CellWord,
    ) -> Result<(), OperatorFault> {
        use crate::operator_catalog::concepts::observation::interface::ObservationServicePort as _;
        use instrumentation::Instruments as _;
        use ryo_table::stored_read::interface::StoredReadServicePort as _;
        use ryo_table::table_columns::interface::TableColumnsServicePort as _;
        let owner = self.worker();
        let UnaryIo {
            source,
            resources,
            writer,
        } = self.active_io();

        owner.operation_observer().measure(
            concat!(module_path!(), stringify!(::run)).into(),
            || {
                use crate::operator_catalog::concepts::columns::service::{
                    cursors, ordinal, ordinals, row_numbers,
                };

                use ryo_table::column_read::interface::ColumnReadServicePort as _;
                use std::hash::Hasher as _;
                let columns = ordinals(shape, &arguments.keys)?;
                let keys = cursors(source, &columns);
                let at = ordinal(shape, &arguments.distinct)?;
                let distinct = source.column(at);
                let kind = source.kind(at);
                let mut groups = Groups::<rustc_hash::FxHashSet<ValueDigest>>::default();
                for index in row_numbers(source.rows())? {
                    let word = distinct.at(index);
                    let value = u64::from(word);
                    let mut hash = rustc_hash::FxHasher::default();
                    match kind {
                        CellKind::Symbol => {
                            hash.write(<&[u8]>::from(ryo_symbols::lookup::types::TextBytes::from(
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
                            hash.write(
                                <&str>::from(
                                    ryo_relations::row_writer::types::ReportText::UNLOCATED,
                                )
                                .as_bytes(),
                            );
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
            },
        )
    }
}

/// The aggregate emits the complete digest bit pattern before the signed count.
pub(super) fn write_digest(
    source: &impl ryo_table::stored_read::interface::StoredReadServicePort,
    first: ryo_table::table::types::RowNumber,
    columns: &[ryo_table::table::schema::ColumnNumber],
    keys: &[impl ryo_table::column_read::interface::ColumnReadServicePort],
    digest: ryo_table::table::types::CellWord,
    count: ryo_table::table::types::RowCount,
    writer: &mut impl crate::operator_catalog::concepts::columns::interface::RowWriteServicePort,
) {
    crate::operator_catalog::concepts::columns::service::write_numbers(
        source,
        first,
        columns,
        keys,
        &[digest, groups::count_word(count)],
        writer,
    );
}

item!(GroupDigestItem, GroupDigest, GroupDigestArguments);
