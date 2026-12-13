//! Direct binary wire encoding and fail-closed decoding for [`OperatorCall`].

use super::super::super::types::CallPool;
use super::super::super::types::PackDecodeFault;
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

use super::super::call_args_codec::service::CallArgsCodec;
use super::super::operator_codec::service::OperatorCodec;
use super::super::pack_wire::service::PackWire;

/// Binary wire codec for [`ryo_operators::OperatorCall`].
pub(in crate::outbound::load) trait CallCodec: Send + Sync {
    /// Recorder selected by the load factory.
    type Instruments: instrumentation::Instruments;
    /// Pool writer shared by the catalog and prepared graph.
    fn enc_calls(&self, writer: &mut WireWriter, pool: CallPool, calls: &[OperatorCall]);
    /// Read an [`OperatorCall`] from `reader`.
    fn dec_call(&self, reader: &mut WireReader<'_>) -> Result<OperatorCall, PackDecodeFault>;
}

/// [`CallCodec`] implementation bound to the load recorder and pack format.
#[derive(Debug, Clone)]
pub(in crate::outbound::load) struct CallCodecService<W, O, A, I> {
    /// Binary representation and checked cursor operations.
    wire: W,
    /// Operator primitives shared by both pool formats.
    operators: O,
    /// Selection, traversal and aggregate arguments.
    arguments: A,
    /// Recorder supplied by the load factory.
    instruments: I,
}

impl<
    W: PackWire<Instruments = I>,
    O: OperatorCodec<Instruments = I>,
    A: CallArgsCodec<Instruments = I>,
    I: instrumentation::Instruments,
> CallCodecService<W, O, A, I>
{
    /// Bind the dependencies once for all groups.
    pub(in crate::outbound::load) const fn new(
        wire: W,
        operators: O,
        arguments: A,
        instruments: I,
    ) -> Self {
        Self {
            wire,
            operators,
            arguments,
            instruments,
        }
    }

    /// Write [`EdgeKeys`].
    fn enc_edge_keys(&self, writer: &mut WireWriter, keys: &EdgeKeys) {
        match keys {
            EdgeKeys::Unwritten => self.wire.write_tag(writer, WireTag(0_u8)),
            EdgeKeys::Written(cols) => {
                self.wire.write_tag(writer, WireTag(1_u8));
                self.arguments.enc_cols(writer, cols);
            }
        }
    }

    /// Read [`EdgeKeys`].
    fn dec_edge_keys(&self, reader: &mut WireReader<'_>) -> Result<EdgeKeys, PackDecodeFault> {
        match self.wire.read_tag(reader)?.0 {
            0_u8 => Ok(EdgeKeys::Unwritten),
            1_u8 => Ok(EdgeKeys::Written(self.arguments.dec_cols(reader)?)),
            _ => Err(PackDecodeFault::InvalidPayload),
        }
    }

    /// Write [`Direction`].
    fn enc_direction(&self, writer: &mut WireWriter, dir: Direction) {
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
        self.wire.write_tag(writer, WireTag(tag));
    }

    /// Read [`Direction`].
    fn dec_direction(&self, reader: &mut WireReader<'_>) -> Result<Direction, PackDecodeFault> {
        match self.wire.read_tag(reader)?.0 {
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
    fn enc_edge(&self, writer: &mut WireWriter, args: &EdgeArguments) {
        self.operators.enc_step(writer, args.edges);
        self.wire.write_str(writer, WireStr(args.source.as_ref()));
        self.wire
            .write_str(writer, WireStr(args.destination.as_ref()));
        self.enc_edge_keys(writer, &args.keys);
    }

    /// Read [`EdgeArguments`].
    fn dec_edge(&self, reader: &mut WireReader<'_>) -> Result<EdgeArguments, PackDecodeFault> {
        Ok(EdgeArguments {
            edges: self.operators.dec_step(reader)?,
            source: ColumnName::from(self.wire.read_string(reader)?.0),
            destination: ColumnName::from(self.wire.read_string(reader)?.0),
            keys: self.dec_edge_keys(reader)?,
        })
    }

    /// Write [`SetArguments`].
    fn enc_set(&self, writer: &mut WireWriter, args: &SetArguments) {
        self.operators.enc_step(writer, args.left);
        self.operators.enc_step(writer, args.right);
        self.wire
            .write_slice(writer, &args.written_inputs.0, |buf, &step| {
                self.operators.enc_step(buf, step);
            });
    }

    /// Read [`SetArguments`].
    fn dec_set(&self, reader: &mut WireReader<'_>) -> Result<SetArguments, PackDecodeFault> {
        Ok(SetArguments {
            left: self.operators.dec_step(reader)?,
            right: self.operators.dec_step(reader)?,
            written_inputs: StepInputs(
                self.wire
                    .read_vec(reader, |cur| self.operators.dec_step(cur))?,
            ),
        })
    }

    /// Write [`OrderArguments`].
    fn enc_order(&self, writer: &mut WireWriter, args: &OrderArguments) {
        self.operators.enc_step(writer, args.from);
        self.arguments.enc_cols(writer, &args.keys);
        self.wire.write_slice(writer, &args.by, |buf, cmp| {
            self.wire.write_str(buf, WireStr(cmp.column.as_ref()));
            let kind_tag = match cmp.kind {
                OrderKind::Number => 0_u8,
                OrderKind::Text => 1_u8,
                OrderKind::Natural => 2_u8,
                OrderKind::NaturalFolded => 3_u8,
            };
            self.wire.write_tag(buf, WireTag(kind_tag));
            let dir_tag = match cmp.direction {
                SortDirection::Ascending => 0_u8,
                SortDirection::Descending => 1_u8,
            };
            self.wire.write_tag(buf, WireTag(dir_tag));
        });
        self.wire.write_str(writer, WireStr(args.position.as_ref()));
        self.wire.write_str(writer, WireStr(args.rank.as_ref()));
        self.wire.write_str(writer, WireStr(args.step.as_ref()));
    }

    /// Read [`OrderArguments`].
    fn dec_order(&self, reader: &mut WireReader<'_>) -> Result<OrderArguments, PackDecodeFault> {
        Ok(OrderArguments {
            from: self.operators.dec_step(reader)?,
            keys: self.arguments.dec_cols(reader)?,
            by: self.wire.read_vec(reader, |cur| {
                let column = ColumnName::from(self.wire.read_string(cur)?.0);
                let kind = match self.wire.read_tag(cur)?.0 {
                    0_u8 => OrderKind::Number,
                    1_u8 => OrderKind::Text,
                    2_u8 => OrderKind::Natural,
                    3_u8 => OrderKind::NaturalFolded,
                    _ => return Err(PackDecodeFault::InvalidPayload),
                };
                let direction = match self.wire.read_tag(cur)?.0 {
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
            position: ColumnName::from(self.wire.read_string(reader)?.0),
            rank: ColumnName::from(self.wire.read_string(reader)?.0),
            step: ColumnName::from(self.wire.read_string(reader)?.0),
        })
    }

    /// Write [`CaptureArguments`].
    fn enc_capture(&self, writer: &mut WireWriter, args: &CaptureArguments) {
        self.operators.enc_step(writer, args.from);
        self.wire.write_str(writer, WireStr(args.path.as_ref()));
        self.wire.write_str(writer, WireStr(args.pattern.as_ref()));
        self.arguments.enc_cols(writer, &args.captures);
        match &args.separator {
            CaptureSeparator::Unwritten => self.wire.write_tag(writer, WireTag(0_u8)),
            CaptureSeparator::Written(sep) => {
                self.wire.write_tag(writer, WireTag(1_u8));
                self.wire.write_str(writer, WireStr(sep.as_ref()));
            }
        }
    }

    /// Read [`CaptureArguments`].
    fn dec_capture(
        &self,
        reader: &mut WireReader<'_>,
    ) -> Result<CaptureArguments, PackDecodeFault> {
        Ok(CaptureArguments {
            from: self.operators.dec_step(reader)?,
            path: ColumnName::from(self.wire.read_string(reader)?.0),
            pattern: LiteralText::from(self.wire.read_string(reader)?.0),
            captures: self.arguments.dec_cols(reader)?,
            separator: match self.wire.read_tag(reader)?.0 {
                0_u8 => CaptureSeparator::Unwritten,
                1_u8 => {
                    CaptureSeparator::Written(LiteralText::from(self.wire.read_string(reader)?.0))
                }
                _ => return Err(PackDecodeFault::InvalidPayload),
            },
        })
    }

    /// Write [`FitsRenderedArguments`].
    fn enc_fits_rendered(&self, writer: &mut WireWriter, args: &FitsRenderedArguments) {
        self.operators.enc_step(writer, args.from);
        self.arguments.enc_cols(writer, &args.texts);
        self.wire.write_slice(writer, &args.literals, |buf, lit| {
            self.wire.write_str(buf, WireStr(lit.as_ref()));
        });
        self.wire.write_str(writer, WireStr(args.span.as_ref()));
        self.wire
            .write_i64(writer, WireI64(i64::from(args.max_line)));
        self.wire
            .write_i64(writer, WireI64(i64::from(args.tab_width)));
    }

    /// Write [`OrderedMatchArguments`].
    fn enc_ordered_match(&self, writer: &mut WireWriter, args: &OrderedMatchArguments) {
        self.operators.enc_step(writer, args.left);
        self.operators.enc_step(writer, args.right);
        self.arguments.enc_cols(writer, &args.left_on);
        self.arguments.enc_cols(writer, &args.right_on);
        self.wire
            .write_str(writer, WireStr(args.left_order.as_ref()));
        self.wire
            .write_str(writer, WireStr(args.right_order.as_ref()));
        self.arguments.enc_output_cols(writer, &args.output);
    }

    /// Write [`SharedRows`].
    fn enc_rows(&self, writer: &mut WireWriter, shared: &SharedRows) {
        let args = ryo_operators::operator_catalog::service::arguments(shared);
        self.wire.write_slice(writer, &args.rows, |buf, row| {
            self.wire.write_slice(buf, &row.cells, |inner, cell| {
                self.wire.write_str(inner, WireStr(cell.as_ref()));
            });
        });
        self.arguments.enc_cols(writer, &args.columns);
    }

    /// Write [`AntijoinArguments`].
    fn enc_antijoin(&self, writer: &mut WireWriter, args: &AntijoinArguments) {
        self.operators.enc_step(writer, args.left);
        self.operators.enc_step(writer, args.right);
        self.arguments.enc_cols(writer, &args.left_on);
        self.arguments.enc_cols(writer, &args.right_on);
    }

    /// Write [`AxisArguments`].
    fn enc_axis(&self, writer: &mut WireWriter, args: &AxisArguments) {
        self.operators.enc_step(writer, args.from);
        self.operators.enc_step(writer, args.relation);
        self.enc_direction(writer, args.direction);
        self.operators.enc_step(writer, args.domain);
        self.operators.enc_exists_mark(writer, args.exists);
    }

    /// Write [`CyclesArguments`].
    fn enc_cycles(&self, writer: &mut WireWriter, args: &CyclesArguments) {
        self.operators.enc_step(writer, args.edges);
        self.wire.write_str(writer, WireStr(args.source.as_ref()));
        self.wire
            .write_str(writer, WireStr(args.destination.as_ref()));
    }

    /// Write [`ExtendArguments`].
    fn enc_extend(&self, writer: &mut WireWriter, args: &ExtendArguments) {
        self.operators.enc_step(writer, args.from);
        self.wire.write_slice(writer, &args.values, |buf, val| {
            self.wire.write_str(buf, WireStr(val.name.as_ref()));
            self.operators.enc_constant(buf, &val.value);
        });
    }

    /// Write [`UnionArguments`].
    fn enc_union(&self, writer: &mut WireWriter, args: &UnionArguments) {
        self.operators.enc_step(writer, args.left);
        self.operators.enc_step(writer, args.right);
        self.wire.write_slice(writer, &args.extra, |buf, &step| {
            self.operators.enc_step(buf, step);
        });
    }

    /// Write [`OperatorCall`] variants `Intersection` through `Worklist` (tags `23..=33`).
    fn enc_call_upper(&self, writer: &mut WireWriter, pool: CallPool, call: &OperatorCall) {
        match call {
            OperatorCall::Intersection(args) => {
                self.wire.write_tag(writer, WireTag(23_u8));
                self.enc_set(writer, args);
            }
            OperatorCall::Order(args) => {
                self.wire.write_tag(writer, WireTag(24_u8));
                self.enc_order(writer, args);
            }
            OperatorCall::OrderedDfs(args) => {
                self.wire.write_tag(writer, WireTag(25_u8));
                self.arguments.enc_ordered_dfs(writer, args);
            }
            OperatorCall::OrderedMatch(args) => {
                self.wire.write_tag(writer, WireTag(26_u8));
                self.enc_ordered_match(writer, args);
            }
            OperatorCall::Project(args) => {
                self.wire.write_tag(writer, WireTag(27_u8));
                self.operators.enc_step(writer, args.from);
                self.arguments.enc_cols(writer, &args.columns);
            }
            OperatorCall::Rows(shared) => {
                self.wire.write_tag(writer, WireTag(28_u8));
                self.enc_rows(writer, shared);
            }
            OperatorCall::Select(args) => {
                self.wire.write_tag(writer, WireTag(29_u8));
                self.arguments.enc_select(writer, pool, args);
            }
            OperatorCall::SourceMatches(args) => {
                self.wire.write_tag(writer, WireTag(30_u8));
                self.arguments.enc_source_matches(writer, args);
            }
            OperatorCall::SubtreeClass(args) => {
                self.wire.write_tag(writer, WireTag(31_u8));
                self.arguments.enc_subtree_class(writer, args);
            }
            OperatorCall::Union(args) => {
                self.wire.write_tag(writer, WireTag(32_u8));
                self.enc_union(writer, args);
            }
            OperatorCall::Worklist(args) => {
                self.wire.write_tag(writer, WireTag(33_u8));
                self.arguments.enc_worklist(writer, args);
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
                self.wire.write_tag(writer, WireTag(0_u8));
                self.enc_antijoin(writer, args);
            }
            OperatorCall::AsOf(args) => {
                self.wire.write_tag(writer, WireTag(1_u8));
                self.arguments.enc_as_of(writer, args);
            }
            OperatorCall::Axis(args) => {
                self.wire.write_tag(writer, WireTag(2_u8));
                self.enc_axis(writer, args);
            }
            OperatorCall::Base(rel) => {
                self.wire.write_tag(writer, WireTag(3_u8));
                self.wire.write_u32(writer, WireU32(u32::from(*rel)));
            }
            OperatorCall::Capture(args) => {
                self.wire.write_tag(writer, WireTag(4_u8));
                self.enc_capture(writer, args);
            }
            OperatorCall::Closure(args) => {
                self.wire.write_tag(writer, WireTag(5_u8));
                self.enc_edge(writer, args);
            }
            OperatorCall::Cycles(args) => {
                self.wire.write_tag(writer, WireTag(6_u8));
                self.enc_cycles(writer, args);
            }
            OperatorCall::Difference(args) => {
                self.wire.write_tag(writer, WireTag(7_u8));
                self.enc_set(writer, args);
            }
            OperatorCall::Extend(args) => {
                self.wire.write_tag(writer, WireTag(8_u8));
                self.enc_extend(writer, args);
            }
            OperatorCall::FitsRendered(args) => {
                self.wire.write_tag(writer, WireTag(9_u8));
                self.enc_fits_rendered(writer, args);
            }
            OperatorCall::Follow(args) => {
                self.wire.write_tag(writer, WireTag(10_u8));
                self.enc_edge(writer, args);
            }
            OperatorCall::GroupCount(args) => {
                self.wire.write_tag(writer, WireTag(11_u8));
                self.arguments.enc_group_count(writer, args);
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
            | OperatorCall::Words(_) => self.arguments.enc_misc_call(writer, call),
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

impl<
    W: PackWire<Instruments = I>,
    O: OperatorCodec<Instruments = I>,
    A: CallArgsCodec<Instruments = I>,
    I: instrumentation::Instruments,
> CallCodec for CallCodecService<W, O, A, I>
{
    type Instruments = I;

    fn enc_calls(&self, writer: &mut WireWriter, pool: CallPool, calls: &[OperatorCall]) {
        let point = match pool {
            CallPool::Prepared => concat!(module_path!(), stringify!(::enc_prepared_calls)),
            CallPool::Catalog => concat!(module_path!(), stringify!(::enc_catalog_calls)),
        };
        self.instruments.measure(point.into(), || {
            self.wire.write_len(writer, WireLen(calls.len()));
            for call in calls {
                self.enc_call(writer, pool, call);
            }
        });
    }

    fn dec_call(&self, reader: &mut WireReader<'_>) -> Result<OperatorCall, PackDecodeFault> {
        let tag = self.wire.read_tag(reader)?;
        match tag.0 {
            0_u8 => Ok(OperatorCall::Antijoin(AntijoinArguments {
                left: self.operators.dec_step(reader)?,
                right: self.operators.dec_step(reader)?,
                left_on: self.arguments.dec_cols(reader)?,
                right_on: self.arguments.dec_cols(reader)?,
            })),
            1_u8 => Ok(OperatorCall::AsOf(self.arguments.dec_as_of(reader)?)),
            2_u8 => Ok(OperatorCall::Axis(AxisArguments {
                from: self.operators.dec_step(reader)?,
                relation: self.operators.dec_step(reader)?,
                direction: self.dec_direction(reader)?,
                domain: self.operators.dec_step(reader)?,
                exists: self.operators.dec_exists_mark(reader)?,
            })),
            3_u8 => Ok(OperatorCall::Base(RelationInput::from(
                self.wire.read_u32(reader)?.0,
            ))),
            4_u8 => Ok(OperatorCall::Capture(self.dec_capture(reader)?)),
            5_u8 => Ok(OperatorCall::Closure(self.dec_edge(reader)?)),
            6_u8 => Ok(OperatorCall::Cycles(CyclesArguments {
                edges: self.operators.dec_step(reader)?,
                source: ColumnName::from(self.wire.read_string(reader)?.0),
                destination: ColumnName::from(self.wire.read_string(reader)?.0),
            })),
            7_u8 => Ok(OperatorCall::Difference(self.dec_set(reader)?)),
            8_u8 => Ok(OperatorCall::Extend(ExtendArguments {
                from: self.operators.dec_step(reader)?,
                values: self.wire.read_vec(reader, |cur| {
                    Ok(ExtendedValue {
                        name: ColumnName::from(self.wire.read_string(cur)?.0),
                        value: self.operators.dec_constant(cur)?,
                    })
                })?,
            })),
            9_u8 => Ok(OperatorCall::FitsRendered(FitsRenderedArguments {
                from: self.operators.dec_step(reader)?,
                texts: self.arguments.dec_cols(reader)?,
                literals: self.wire.read_vec(reader, |cur| {
                    Ok(LiteralText::from(self.wire.read_string(cur)?.0))
                })?,
                span: ColumnName::from(self.wire.read_string(reader)?.0),
                max_line: WholeNumber::from(self.wire.read_i64(reader)?.0),
                tab_width: WholeNumber::from(self.wire.read_i64(reader)?.0),
            })),
            10_u8 => Ok(OperatorCall::Follow(self.dec_edge(reader)?)),
            11_u8 => Ok(OperatorCall::GroupCount(
                self.arguments.dec_group_count(reader)?,
            )),
            12_u8..=22_u8 => self.arguments.dec_misc_call(tag, reader),
            23_u8 => Ok(OperatorCall::Intersection(self.dec_set(reader)?)),
            24_u8 => Ok(OperatorCall::Order(self.dec_order(reader)?)),
            25_u8 => Ok(OperatorCall::OrderedDfs(
                self.arguments.dec_ordered_dfs(reader)?,
            )),
            26_u8 => Ok(OperatorCall::OrderedMatch(OrderedMatchArguments {
                left: self.operators.dec_step(reader)?,
                right: self.operators.dec_step(reader)?,
                left_on: self.arguments.dec_cols(reader)?,
                right_on: self.arguments.dec_cols(reader)?,
                left_order: ColumnName::from(self.wire.read_string(reader)?.0),
                right_order: ColumnName::from(self.wire.read_string(reader)?.0),
                output: self.arguments.dec_output_cols(reader)?,
            })),
            27_u8 => Ok(OperatorCall::Project(ProjectArguments {
                from: self.operators.dec_step(reader)?,
                columns: self.arguments.dec_cols(reader)?,
            })),
            28_u8 => {
                let rows = self.wire.read_vec(reader, |cur| {
                    let cells = self.wire.read_vec(cur, |inner| {
                        Ok(LiteralText::from(self.wire.read_string(inner)?.0))
                    })?;
                    Ok(ConstantRow { cells })
                })?;
                let columns = self.arguments.dec_cols(reader)?;
                Ok(OperatorCall::Rows(SharedRows::from(RowsArguments {
                    rows,
                    columns,
                })))
            }
            29_u8 => Ok(OperatorCall::Select(self.arguments.dec_select(reader)?)),
            30_u8 => Ok(OperatorCall::SourceMatches(
                self.arguments.dec_source_matches(reader)?,
            )),
            31_u8 => Ok(OperatorCall::SubtreeClass(
                self.arguments.dec_subtree_class(reader)?,
            )),
            32_u8 => Ok(OperatorCall::Union(UnionArguments {
                left: self.operators.dec_step(reader)?,
                right: self.operators.dec_step(reader)?,
                extra: self
                    .wire
                    .read_vec(reader, |cur| self.operators.dec_step(cur))?,
            })),
            33_u8 => Ok(OperatorCall::Worklist(self.arguments.dec_worklist(reader)?)),
            _ => Err(PackDecodeFault::InvalidPayload),
        }
    }
}
