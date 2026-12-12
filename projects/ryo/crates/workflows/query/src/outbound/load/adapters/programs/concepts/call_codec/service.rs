//! Direct binary wire encoding and fail-closed decoding for [`OperatorCall`].

use super::super::super::types::CallPool;
use super::super::super::types::PackDecodeFault;
use super::super::call_args_codec::service::{
    SelectEncoder, dec_as_of, dec_cols, dec_group_count, dec_misc_call, dec_ordered_dfs,
    dec_output_cols, dec_select, dec_source_matches, dec_subtree_class, dec_worklist, enc_as_of,
    enc_cols, enc_group_count, enc_misc_call, enc_ordered_dfs, enc_output_cols, enc_source_matches,
    enc_subtree_class, enc_worklist,
};
use super::super::operator_codec::service::{
    dec_constant, dec_exists_mark, dec_step, enc_constant, enc_exists_mark, enc_step,
};
use super::super::pack_wire::service::{
    read_i64, read_string, read_tag, read_u32, read_vec, write_i64, write_len, write_slice,
    write_str, write_tag, write_u32,
};
use super::super::pack_wire::types::{
    WireI64, WireLen, WireReader, WireStr, WireTag, WireU32, WireWriter,
};
use ryo_operators::{
    AntijoinArguments, AxisArguments, CaptureArguments, CaptureSeparator, ConstantRow,
    CyclesArguments, Direction, EdgeArguments, EdgeKeys, ExtendArguments, ExtendedValue,
    FitsRenderedArguments, LiteralText, OperatorCall, OrderArguments, OrderComparison, OrderKind,
    OrderedMatchArguments, ProjectArguments, RelationInput, RowsArguments, SetArguments,
    SharedRows, SortDirection, StepInputs, UnionArguments, WholeNumber,
};
use ryo_table::ColumnName;

/// Write [`EdgeKeys`].
fn enc_edge_keys(writer: &mut WireWriter, keys: &EdgeKeys) {
    match keys {
        EdgeKeys::Unwritten => write_tag(writer, WireTag(0_u8)),
        EdgeKeys::Written(cols) => {
            write_tag(writer, WireTag(1_u8));
            enc_cols(writer, cols);
        }
    }
}

/// Read [`EdgeKeys`].
fn dec_edge_keys(reader: &mut WireReader<'_>) -> Result<EdgeKeys, PackDecodeFault> {
    match read_tag(reader)?.0 {
        0_u8 => Ok(EdgeKeys::Unwritten),
        1_u8 => Ok(EdgeKeys::Written(dec_cols(reader)?)),
        _ => Err(PackDecodeFault::InvalidPayload),
    }
}

/// Write [`Direction`].
fn enc_direction(writer: &mut WireWriter, dir: Direction) {
    let tag = match dir {
        Direction::Parent => 0_u8,
        Direction::Child => 1_u8,
        Direction::Ancestor => 2_u8,
        Direction::Descendant => 3_u8,
        Direction::NearestAncestor => 4_u8,
        Direction::Deep => 5_u8,
        Direction::PreviousSibling => 6_u8,
        Direction::NextSibling => 7_u8,
    };
    write_tag(writer, WireTag(tag));
}

/// Read [`Direction`].
fn dec_direction(reader: &mut WireReader<'_>) -> Result<Direction, PackDecodeFault> {
    match read_tag(reader)?.0 {
        0_u8 => Ok(Direction::Parent),
        1_u8 => Ok(Direction::Child),
        2_u8 => Ok(Direction::Ancestor),
        3_u8 => Ok(Direction::Descendant),
        4_u8 => Ok(Direction::NearestAncestor),
        5_u8 => Ok(Direction::Deep),
        6_u8 => Ok(Direction::PreviousSibling),
        7_u8 => Ok(Direction::NextSibling),
        _ => Err(PackDecodeFault::InvalidPayload),
    }
}

/// Write [`EdgeArguments`].
fn enc_edge(writer: &mut WireWriter, args: &EdgeArguments) {
    enc_step(writer, args.edges);
    write_str(writer, WireStr(args.source.as_ref()));
    write_str(writer, WireStr(args.destination.as_ref()));
    enc_edge_keys(writer, &args.keys);
}

/// Read [`EdgeArguments`].
fn dec_edge(reader: &mut WireReader<'_>) -> Result<EdgeArguments, PackDecodeFault> {
    Ok(EdgeArguments {
        edges: dec_step(reader)?,
        source: ColumnName::from(read_string(reader)?.0),
        destination: ColumnName::from(read_string(reader)?.0),
        keys: dec_edge_keys(reader)?,
    })
}

/// Write [`SetArguments`].
fn enc_set(writer: &mut WireWriter, args: &SetArguments) {
    enc_step(writer, args.left);
    enc_step(writer, args.right);
    write_slice(writer, &args.written_inputs.0, |buf, &step| {
        enc_step(buf, step);
    });
}

/// Read [`SetArguments`].
fn dec_set(reader: &mut WireReader<'_>) -> Result<SetArguments, PackDecodeFault> {
    Ok(SetArguments {
        left: dec_step(reader)?,
        right: dec_step(reader)?,
        written_inputs: StepInputs(read_vec(reader, dec_step)?),
    })
}

/// Write [`OrderArguments`].
fn enc_order(writer: &mut WireWriter, args: &OrderArguments) {
    enc_step(writer, args.from);
    enc_cols(writer, &args.keys);
    write_slice(writer, &args.by, |buf, cmp| {
        write_str(buf, WireStr(cmp.column.as_ref()));
        let kind_tag = match cmp.kind {
            OrderKind::Number => 0_u8,
            OrderKind::Text => 1_u8,
            OrderKind::Natural => 2_u8,
            OrderKind::NaturalFolded => 3_u8,
        };
        write_tag(buf, WireTag(kind_tag));
        let dir_tag = match cmp.direction {
            SortDirection::Ascending => 0_u8,
            SortDirection::Descending => 1_u8,
        };
        write_tag(buf, WireTag(dir_tag));
    });
    write_str(writer, WireStr(args.position.as_ref()));
    write_str(writer, WireStr(args.rank.as_ref()));
    write_str(writer, WireStr(args.step.as_ref()));
}

/// Read [`OrderArguments`].
fn dec_order(reader: &mut WireReader<'_>) -> Result<OrderArguments, PackDecodeFault> {
    Ok(OrderArguments {
        from: dec_step(reader)?,
        keys: dec_cols(reader)?,
        by: read_vec(reader, |cur| {
            let column = ColumnName::from(read_string(cur)?.0);
            let kind = match read_tag(cur)?.0 {
                0_u8 => OrderKind::Number,
                1_u8 => OrderKind::Text,
                2_u8 => OrderKind::Natural,
                3_u8 => OrderKind::NaturalFolded,
                _ => return Err(PackDecodeFault::InvalidPayload),
            };
            let direction = match read_tag(cur)?.0 {
                0_u8 => SortDirection::Ascending,
                1_u8 => SortDirection::Descending,
                _ => return Err(PackDecodeFault::InvalidPayload),
            };
            Ok(OrderComparison {
                column,
                kind,
                direction,
            })
        })?,
        position: ColumnName::from(read_string(reader)?.0),
        rank: ColumnName::from(read_string(reader)?.0),
        step: ColumnName::from(read_string(reader)?.0),
    })
}

/// Write [`CaptureArguments`].
fn enc_capture(writer: &mut WireWriter, args: &CaptureArguments) {
    enc_step(writer, args.from);
    write_str(writer, WireStr(args.path.as_ref()));
    write_str(writer, WireStr(args.pattern.as_ref()));
    enc_cols(writer, &args.captures);
    match &args.separator {
        CaptureSeparator::Unwritten => write_tag(writer, WireTag(0_u8)),
        CaptureSeparator::Written(sep) => {
            write_tag(writer, WireTag(1_u8));
            write_str(writer, WireStr(sep.as_ref()));
        }
    }
}

/// Read [`CaptureArguments`].
fn dec_capture(reader: &mut WireReader<'_>) -> Result<CaptureArguments, PackDecodeFault> {
    Ok(CaptureArguments {
        from: dec_step(reader)?,
        path: ColumnName::from(read_string(reader)?.0),
        pattern: LiteralText::from(read_string(reader)?.0),
        captures: dec_cols(reader)?,
        separator: match read_tag(reader)?.0 {
            0_u8 => CaptureSeparator::Unwritten,
            1_u8 => CaptureSeparator::Written(LiteralText::from(read_string(reader)?.0)),
            _ => return Err(PackDecodeFault::InvalidPayload),
        },
    })
}

/// Write [`FitsRenderedArguments`].
fn enc_fits_rendered(writer: &mut WireWriter, args: &FitsRenderedArguments) {
    enc_step(writer, args.from);
    enc_cols(writer, &args.texts);
    write_slice(writer, &args.literals, |buf, lit| {
        write_str(buf, WireStr(lit.as_ref()));
    });
    write_str(writer, WireStr(args.span.as_ref()));
    write_i64(writer, WireI64(i64::from(args.max_line)));
    write_i64(writer, WireI64(i64::from(args.tab_width)));
}

/// Write [`OrderedMatchArguments`].
fn enc_ordered_match(writer: &mut WireWriter, args: &OrderedMatchArguments) {
    enc_step(writer, args.left);
    enc_step(writer, args.right);
    enc_cols(writer, &args.left_on);
    enc_cols(writer, &args.right_on);
    write_str(writer, WireStr(args.left_order.as_ref()));
    write_str(writer, WireStr(args.right_order.as_ref()));
    enc_output_cols(writer, &args.output);
}

/// Write [`SharedRows`].
fn enc_rows(writer: &mut WireWriter, shared: &SharedRows) {
    let args = ryo_operators::operator_catalog::service::arguments(shared);
    write_slice(writer, &args.rows, |buf, row| {
        write_slice(buf, &row.cells, |inner, cell| {
            write_str(inner, WireStr(cell.as_ref()));
        });
    });
    enc_cols(writer, &args.columns);
}

/// Write [`AntijoinArguments`].
fn enc_antijoin(writer: &mut WireWriter, args: &AntijoinArguments) {
    enc_step(writer, args.left);
    enc_step(writer, args.right);
    enc_cols(writer, &args.left_on);
    enc_cols(writer, &args.right_on);
}

/// Write [`AxisArguments`].
fn enc_axis(writer: &mut WireWriter, args: &AxisArguments) {
    enc_step(writer, args.from);
    enc_step(writer, args.relation);
    enc_direction(writer, args.direction);
    enc_step(writer, args.domain);
    enc_exists_mark(writer, args.exists);
}

/// Write [`CyclesArguments`].
fn enc_cycles(writer: &mut WireWriter, args: &CyclesArguments) {
    enc_step(writer, args.edges);
    write_str(writer, WireStr(args.source.as_ref()));
    write_str(writer, WireStr(args.destination.as_ref()));
}

/// Write [`ExtendArguments`].
fn enc_extend(writer: &mut WireWriter, args: &ExtendArguments) {
    enc_step(writer, args.from);
    write_slice(writer, &args.values, |buf, val| {
        write_str(buf, WireStr(val.name.as_ref()));
        enc_constant(buf, &val.value);
    });
}

/// Write [`UnionArguments`].
fn enc_union(writer: &mut WireWriter, args: &UnionArguments) {
    enc_step(writer, args.left);
    enc_step(writer, args.right);
    write_slice(writer, &args.extra, |buf, &step| enc_step(buf, step));
}

/// Pool writer shared by the catalog and prepared graph.
#[derive(Debug)]
pub(crate) struct CallEncoder<I> {
    /// Root load recorder.
    instruments: I,
    /// Encoder for selections.
    selections: SelectEncoder<I>,
}

impl<I: instrumentation::Instruments> CallEncoder<I> {
    /// Bind the load recorder once at cache construction.
    pub(crate) fn new(instruments: I) -> Self {
        Self {
            selections: SelectEncoder::new(instruments.clone()),
            instruments,
        }
    }

    /// Pool writer shared by the catalog and prepared graph.
    pub(crate) fn enc_calls(
        &self,
        writer: &mut WireWriter,
        pool: CallPool,
        calls: &[OperatorCall],
    ) {
        let point = match pool {
            CallPool::Prepared => concat!(module_path!(), stringify!(::enc_prepared_calls)),
            CallPool::Catalog => concat!(module_path!(), stringify!(::enc_catalog_calls)),
        };
        self.instruments.measure(point.into(), || {
            write_len(writer, WireLen(calls.len()));
            for call in calls {
                self.enc_call(writer, pool, call);
            }
        });
    }

    /// Write [`OperatorCall`] variants `Intersection` through `Worklist` (tags `23..=33`).
    fn enc_call_upper(&self, writer: &mut WireWriter, pool: CallPool, call: &OperatorCall) {
        match call {
            OperatorCall::Intersection(args) => {
                write_tag(writer, WireTag(23_u8));
                enc_set(writer, args);
            }
            OperatorCall::Order(args) => {
                write_tag(writer, WireTag(24_u8));
                enc_order(writer, args);
            }
            OperatorCall::OrderedDfs(args) => {
                write_tag(writer, WireTag(25_u8));
                enc_ordered_dfs(writer, args);
            }
            OperatorCall::OrderedMatch(args) => {
                write_tag(writer, WireTag(26_u8));
                enc_ordered_match(writer, args);
            }
            OperatorCall::Project(args) => {
                write_tag(writer, WireTag(27_u8));
                enc_step(writer, args.from);
                enc_cols(writer, &args.columns);
            }
            OperatorCall::Rows(shared) => {
                write_tag(writer, WireTag(28_u8));
                enc_rows(writer, shared);
            }
            OperatorCall::Select(args) => {
                write_tag(writer, WireTag(29_u8));
                self.selections.enc_select(writer, pool, args);
            }
            OperatorCall::SourceMatches(args) => {
                write_tag(writer, WireTag(30_u8));
                enc_source_matches(writer, args);
            }
            OperatorCall::SubtreeClass(args) => {
                write_tag(writer, WireTag(31_u8));
                enc_subtree_class(writer, args);
            }
            OperatorCall::Union(args) => {
                write_tag(writer, WireTag(32_u8));
                enc_union(writer, args);
            }
            OperatorCall::Worklist(args) => {
                write_tag(writer, WireTag(33_u8));
                enc_worklist(writer, args);
            }
            OperatorCall::Antijoin(_)
            | OperatorCall::AsOf(_)
            | OperatorCall::Axis(_)
            | OperatorCall::Base(_)
            | OperatorCall::Capture(_)
            | OperatorCall::Closure(_)
            | OperatorCall::Cycles(_)
            | OperatorCall::Difference(_)
            | OperatorCall::Extend(_)
            | OperatorCall::FitsRendered(_)
            | OperatorCall::Follow(_)
            | OperatorCall::GroupCount(_)
            | OperatorCall::GroupDigest(_)
            | OperatorCall::GroupMax(_)
            | OperatorCall::GroupMin(_)
            | OperatorCall::GroupOrdinal(_)
            | OperatorCall::Prefixes(_)
            | OperatorCall::Rank(_)
            | OperatorCall::RenderSyntax(_)
            | OperatorCall::Replace(_)
            | OperatorCall::SpanBetween(_)
            | OperatorCall::SpanBounds(_)
            | OperatorCall::Words(_) => {}
        }
    }

    /// Write [`OperatorCall`] onto `writer`.
    fn enc_call(&self, writer: &mut WireWriter, pool: CallPool, call: &OperatorCall) {
        match call {
            OperatorCall::Antijoin(args) => {
                write_tag(writer, WireTag(0_u8));
                enc_antijoin(writer, args);
            }
            OperatorCall::AsOf(args) => {
                write_tag(writer, WireTag(1_u8));
                enc_as_of(writer, args);
            }
            OperatorCall::Axis(args) => {
                write_tag(writer, WireTag(2_u8));
                enc_axis(writer, args);
            }
            OperatorCall::Base(rel) => {
                write_tag(writer, WireTag(3_u8));
                write_u32(writer, WireU32(u32::from(*rel)));
            }
            OperatorCall::Capture(args) => {
                write_tag(writer, WireTag(4_u8));
                enc_capture(writer, args);
            }
            OperatorCall::Closure(args) => {
                write_tag(writer, WireTag(5_u8));
                enc_edge(writer, args);
            }
            OperatorCall::Cycles(args) => {
                write_tag(writer, WireTag(6_u8));
                enc_cycles(writer, args);
            }
            OperatorCall::Difference(args) => {
                write_tag(writer, WireTag(7_u8));
                enc_set(writer, args);
            }
            OperatorCall::Extend(args) => {
                write_tag(writer, WireTag(8_u8));
                enc_extend(writer, args);
            }
            OperatorCall::FitsRendered(args) => {
                write_tag(writer, WireTag(9_u8));
                enc_fits_rendered(writer, args);
            }
            OperatorCall::Follow(args) => {
                write_tag(writer, WireTag(10_u8));
                enc_edge(writer, args);
            }
            OperatorCall::GroupCount(args) => {
                write_tag(writer, WireTag(11_u8));
                enc_group_count(writer, args);
            }
            OperatorCall::GroupDigest(_)
            | OperatorCall::GroupMax(_)
            | OperatorCall::GroupMin(_)
            | OperatorCall::GroupOrdinal(_)
            | OperatorCall::Prefixes(_)
            | OperatorCall::Rank(_)
            | OperatorCall::RenderSyntax(_)
            | OperatorCall::Replace(_)
            | OperatorCall::SpanBetween(_)
            | OperatorCall::SpanBounds(_)
            | OperatorCall::Words(_) => enc_misc_call(writer, call),
            OperatorCall::Intersection(_)
            | OperatorCall::Order(_)
            | OperatorCall::OrderedDfs(_)
            | OperatorCall::OrderedMatch(_)
            | OperatorCall::Project(_)
            | OperatorCall::Rows(_)
            | OperatorCall::Select(_)
            | OperatorCall::SourceMatches(_)
            | OperatorCall::SubtreeClass(_)
            | OperatorCall::Union(_)
            | OperatorCall::Worklist(_) => self.enc_call_upper(writer, pool, call),
        }
    }
}

/// Read an [`OperatorCall`] from `reader`.
pub(crate) fn dec_call(reader: &mut WireReader<'_>) -> Result<OperatorCall, PackDecodeFault> {
    let tag = read_tag(reader)?;
    match tag.0 {
        0_u8 => Ok(OperatorCall::Antijoin(AntijoinArguments {
            left: dec_step(reader)?,
            right: dec_step(reader)?,
            left_on: dec_cols(reader)?,
            right_on: dec_cols(reader)?,
        })),
        1_u8 => Ok(OperatorCall::AsOf(dec_as_of(reader)?)),
        2_u8 => Ok(OperatorCall::Axis(AxisArguments {
            from: dec_step(reader)?,
            relation: dec_step(reader)?,
            direction: dec_direction(reader)?,
            domain: dec_step(reader)?,
            exists: dec_exists_mark(reader)?,
        })),
        3_u8 => Ok(OperatorCall::Base(RelationInput::from(read_u32(reader)?.0))),
        4_u8 => Ok(OperatorCall::Capture(dec_capture(reader)?)),
        5_u8 => Ok(OperatorCall::Closure(dec_edge(reader)?)),
        6_u8 => Ok(OperatorCall::Cycles(CyclesArguments {
            edges: dec_step(reader)?,
            source: ColumnName::from(read_string(reader)?.0),
            destination: ColumnName::from(read_string(reader)?.0),
        })),
        7_u8 => Ok(OperatorCall::Difference(dec_set(reader)?)),
        8_u8 => Ok(OperatorCall::Extend(ExtendArguments {
            from: dec_step(reader)?,
            values: read_vec(reader, |cur| {
                Ok(ExtendedValue {
                    name: ColumnName::from(read_string(cur)?.0),
                    value: dec_constant(cur)?,
                })
            })?,
        })),
        9_u8 => Ok(OperatorCall::FitsRendered(FitsRenderedArguments {
            from: dec_step(reader)?,
            texts: dec_cols(reader)?,
            literals: read_vec(reader, |cur| Ok(LiteralText::from(read_string(cur)?.0)))?,
            span: ColumnName::from(read_string(reader)?.0),
            max_line: WholeNumber::from(read_i64(reader)?.0),
            tab_width: WholeNumber::from(read_i64(reader)?.0),
        })),
        10_u8 => Ok(OperatorCall::Follow(dec_edge(reader)?)),
        11_u8 => Ok(OperatorCall::GroupCount(dec_group_count(reader)?)),
        12_u8..=22_u8 => dec_misc_call(tag, reader),
        23_u8 => Ok(OperatorCall::Intersection(dec_set(reader)?)),
        24_u8 => Ok(OperatorCall::Order(dec_order(reader)?)),
        25_u8 => Ok(OperatorCall::OrderedDfs(dec_ordered_dfs(reader)?)),
        26_u8 => Ok(OperatorCall::OrderedMatch(OrderedMatchArguments {
            left: dec_step(reader)?,
            right: dec_step(reader)?,
            left_on: dec_cols(reader)?,
            right_on: dec_cols(reader)?,
            left_order: ColumnName::from(read_string(reader)?.0),
            right_order: ColumnName::from(read_string(reader)?.0),
            output: dec_output_cols(reader)?,
        })),
        27_u8 => Ok(OperatorCall::Project(ProjectArguments {
            from: dec_step(reader)?,
            columns: dec_cols(reader)?,
        })),
        28_u8 => {
            let rows = read_vec(reader, |cur| {
                let cells = read_vec(cur, |inner| Ok(LiteralText::from(read_string(inner)?.0)))?;
                Ok(ConstantRow { cells })
            })?;
            let columns = dec_cols(reader)?;
            Ok(OperatorCall::Rows(SharedRows::from(RowsArguments {
                rows,
                columns,
            })))
        }
        29_u8 => Ok(OperatorCall::Select(dec_select(reader)?)),
        30_u8 => Ok(OperatorCall::SourceMatches(dec_source_matches(reader)?)),
        31_u8 => Ok(OperatorCall::SubtreeClass(dec_subtree_class(reader)?)),
        32_u8 => Ok(OperatorCall::Union(UnionArguments {
            left: dec_step(reader)?,
            right: dec_step(reader)?,
            extra: read_vec(reader, dec_step)?,
        })),
        33_u8 => Ok(OperatorCall::Worklist(dec_worklist(reader)?)),
        _ => Err(PackDecodeFault::InvalidPayload),
    }
}
