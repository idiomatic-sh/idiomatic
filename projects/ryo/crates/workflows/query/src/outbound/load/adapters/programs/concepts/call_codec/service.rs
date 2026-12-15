//! Direct binary wire encoding and fail-closed decoding for [`OperatorCall`].

use super::super::super::types::CallPool;
use super::super::super::types::PackDecodeFault;
use super::super::pack_wire::types::{
    WireBytes, WireI64, WireLen, WireOwnedBytes, WireStr, WireTag, WireU32,
};
use ryo_operators::{
    AntijoinArguments, AxisArguments, CaptureArguments, CaptureSeparator, ConstantRow,
    CyclesArguments, Direction, EdgeArguments, EdgeKeys, ExtendArguments, ExtendedValue,
    FitsRenderedArguments, LiteralText, OperatorCall, OrderArguments, OrderComparison, OrderKind,
    OrderedMatchArguments, ProjectArguments, RelationInput, RowsArguments, SetArguments,
    SharedRows, SortDirection, StepInputs, UnionArguments, WholeNumber,
};
use ryo_table::table::types::ColumnName;

use super::super::call_args_codec::service::CallArgsCodec;
use super::super::operator_codec::service::OperatorCodec;
use super::super::pack_wire::service::PackWire;

/// Binary wire codec for [`ryo_operators::OperatorCall`].
pub(in crate::outbound::load) trait CallCodec: Send + Sync {
    /// Recorder selected by the load factory.
    type Instruments: instrumentation::Instruments;
    /// Write the operator calls for a catalog or prepared graph.
    fn enc_calls(&self, encoded: &mut WireOwnedBytes, pool: CallPool, calls: &[OperatorCall]);
    /// Read an [`OperatorCall`] from `unread`.
    fn dec_call(&self, unread: &mut WireBytes<'_>) -> Result<OperatorCall, PackDecodeFault>;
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
    fn enc_edge_keys(&self, encoded: &mut WireOwnedBytes, keys: &EdgeKeys) {
        match keys {
            EdgeKeys::Unwritten => self.wire.write_tag(encoded, WireTag(0_u8)),
            EdgeKeys::Written(cols) => {
                self.wire.write_tag(encoded, WireTag(1_u8));
                self.arguments.enc_cols(encoded, cols);
            }
        }
    }

    /// Read [`EdgeKeys`].
    fn dec_edge_keys(&self, unread: &mut WireBytes<'_>) -> Result<EdgeKeys, PackDecodeFault> {
        match self.wire.read_tag(unread)?.0 {
            0_u8 => Ok(EdgeKeys::Unwritten),
            1_u8 => Ok(EdgeKeys::Written(self.arguments.dec_cols(unread)?)),
            _ => Err(PackDecodeFault::InvalidPayload),
        }
    }

    /// Write [`Direction`].
    fn enc_direction(&self, encoded: &mut WireOwnedBytes, dir: Direction) {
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
        self.wire.write_tag(encoded, WireTag(tag));
    }

    /// Read [`Direction`].
    fn dec_direction(&self, unread: &mut WireBytes<'_>) -> Result<Direction, PackDecodeFault> {
        match self.wire.read_tag(unread)?.0 {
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
    fn enc_edge(&self, encoded: &mut WireOwnedBytes, args: &EdgeArguments) {
        self.operators.enc_step(encoded, args.edges);
        self.wire.write_str(encoded, WireStr(args.source.as_ref()));
        self.wire
            .write_str(encoded, WireStr(args.destination.as_ref()));
        self.enc_edge_keys(encoded, &args.keys);
    }

    /// Read [`EdgeArguments`].
    fn dec_edge(&self, unread: &mut WireBytes<'_>) -> Result<EdgeArguments, PackDecodeFault> {
        Ok(EdgeArguments {
            edges: self.operators.dec_step(unread)?,
            source: ColumnName::from(self.wire.read_string(unread)?.0),
            destination: ColumnName::from(self.wire.read_string(unread)?.0),
            keys: self.dec_edge_keys(unread)?,
        })
    }

    /// Write [`SetArguments`].
    fn enc_set(&self, encoded: &mut WireOwnedBytes, args: &SetArguments) {
        self.operators.enc_step(encoded, args.left);
        self.operators.enc_step(encoded, args.right);
        self.wire
            .write_slice(encoded, &args.written_inputs.0, |buf, &step| {
                self.operators.enc_step(buf, step);
            });
    }

    /// Read [`SetArguments`].
    fn dec_set(&self, unread: &mut WireBytes<'_>) -> Result<SetArguments, PackDecodeFault> {
        Ok(SetArguments {
            left: self.operators.dec_step(unread)?,
            right: self.operators.dec_step(unread)?,
            written_inputs: StepInputs(
                self.wire
                    .read_vec(unread, |cur| self.operators.dec_step(cur))?,
            ),
        })
    }

    /// Write [`OrderArguments`].
    fn enc_order(&self, encoded: &mut WireOwnedBytes, args: &OrderArguments) {
        self.operators.enc_step(encoded, args.from);
        self.arguments.enc_cols(encoded, &args.keys);
        self.wire.write_slice(encoded, &args.by, |buf, cmp| {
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
        self.wire
            .write_str(encoded, WireStr(args.position.as_ref()));
        self.wire.write_str(encoded, WireStr(args.rank.as_ref()));
        self.wire.write_str(encoded, WireStr(args.step.as_ref()));
    }

    /// Read [`OrderArguments`].
    fn dec_order(&self, unread: &mut WireBytes<'_>) -> Result<OrderArguments, PackDecodeFault> {
        Ok(OrderArguments {
            from: self.operators.dec_step(unread)?,
            keys: self.arguments.dec_cols(unread)?,
            by: self.wire.read_vec(unread, |cur| {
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
            position: ColumnName::from(self.wire.read_string(unread)?.0),
            rank: ColumnName::from(self.wire.read_string(unread)?.0),
            step: ColumnName::from(self.wire.read_string(unread)?.0),
        })
    }

    /// Write [`CaptureArguments`].
    fn enc_capture(&self, encoded: &mut WireOwnedBytes, args: &CaptureArguments) {
        self.operators.enc_step(encoded, args.from);
        self.wire.write_str(encoded, WireStr(args.path.as_ref()));
        self.wire.write_str(encoded, WireStr(args.pattern.as_ref()));
        self.arguments.enc_cols(encoded, &args.captures);
        match &args.separator {
            CaptureSeparator::Unwritten => self.wire.write_tag(encoded, WireTag(0_u8)),
            CaptureSeparator::Written(sep) => {
                self.wire.write_tag(encoded, WireTag(1_u8));
                self.wire.write_str(encoded, WireStr(sep.as_ref()));
            }
        }
    }

    /// Read [`CaptureArguments`].
    fn dec_capture(&self, unread: &mut WireBytes<'_>) -> Result<CaptureArguments, PackDecodeFault> {
        Ok(CaptureArguments {
            from: self.operators.dec_step(unread)?,
            path: ColumnName::from(self.wire.read_string(unread)?.0),
            pattern: LiteralText::from(self.wire.read_string(unread)?.0),
            captures: self.arguments.dec_cols(unread)?,
            separator: match self.wire.read_tag(unread)?.0 {
                0_u8 => CaptureSeparator::Unwritten,
                1_u8 => {
                    CaptureSeparator::Written(LiteralText::from(self.wire.read_string(unread)?.0))
                }
                _ => return Err(PackDecodeFault::InvalidPayload),
            },
        })
    }

    /// Write [`FitsRenderedArguments`].
    fn enc_fits_rendered(&self, encoded: &mut WireOwnedBytes, args: &FitsRenderedArguments) {
        self.operators.enc_step(encoded, args.from);
        self.arguments.enc_cols(encoded, &args.texts);
        self.wire.write_slice(encoded, &args.literals, |buf, lit| {
            self.wire.write_str(buf, WireStr(lit.as_ref()));
        });
        self.wire.write_str(encoded, WireStr(args.span.as_ref()));
        self.wire
            .write_i64(encoded, WireI64(i64::from(args.max_line)));
        self.wire
            .write_i64(encoded, WireI64(i64::from(args.tab_width)));
    }

    /// Write [`OrderedMatchArguments`].
    fn enc_ordered_match(&self, encoded: &mut WireOwnedBytes, args: &OrderedMatchArguments) {
        self.operators.enc_step(encoded, args.left);
        self.operators.enc_step(encoded, args.right);
        self.arguments.enc_cols(encoded, &args.left_on);
        self.arguments.enc_cols(encoded, &args.right_on);
        self.wire
            .write_str(encoded, WireStr(args.left_order.as_ref()));
        self.wire
            .write_str(encoded, WireStr(args.right_order.as_ref()));
        self.arguments.enc_output_cols(encoded, &args.output);
    }

    /// Write [`SharedRows`].
    fn enc_rows(&self, encoded: &mut WireOwnedBytes, shared: &SharedRows) {
        let args = ryo_operators::operator_catalog::service::arguments(shared);
        self.wire.write_slice(encoded, &args.rows, |buf, row| {
            self.wire.write_slice(buf, &row.cells, |inner, cell| {
                self.wire.write_str(inner, WireStr(cell.as_ref()));
            });
        });
        self.arguments.enc_cols(encoded, &args.columns);
    }

    /// Write [`AntijoinArguments`].
    fn enc_antijoin(&self, encoded: &mut WireOwnedBytes, args: &AntijoinArguments) {
        self.operators.enc_step(encoded, args.left);
        self.operators.enc_step(encoded, args.right);
        self.arguments.enc_cols(encoded, &args.left_on);
        self.arguments.enc_cols(encoded, &args.right_on);
    }

    /// Write [`AxisArguments`].
    fn enc_axis(&self, encoded: &mut WireOwnedBytes, args: &AxisArguments) {
        self.operators.enc_step(encoded, args.from);
        self.operators.enc_step(encoded, args.relation);
        self.enc_direction(encoded, args.direction);
        self.operators.enc_step(encoded, args.domain);
        self.operators.enc_exists_mark(encoded, args.exists);
    }

    /// Write [`CyclesArguments`].
    fn enc_cycles(&self, encoded: &mut WireOwnedBytes, args: &CyclesArguments) {
        self.operators.enc_step(encoded, args.edges);
        self.wire.write_str(encoded, WireStr(args.source.as_ref()));
        self.wire
            .write_str(encoded, WireStr(args.destination.as_ref()));
    }

    /// Write [`ExtendArguments`].
    fn enc_extend(&self, encoded: &mut WireOwnedBytes, args: &ExtendArguments) {
        self.operators.enc_step(encoded, args.from);
        self.wire.write_slice(encoded, &args.values, |buf, val| {
            self.wire.write_str(buf, WireStr(val.name.as_ref()));
            self.operators.enc_constant(buf, &val.value);
        });
    }

    /// Write [`UnionArguments`].
    fn enc_union(&self, encoded: &mut WireOwnedBytes, args: &UnionArguments) {
        self.operators.enc_step(encoded, args.left);
        self.operators.enc_step(encoded, args.right);
        self.wire.write_slice(encoded, &args.extra, |buf, &step| {
            self.operators.enc_step(buf, step);
        });
    }

    /// Write [`OperatorCall`] variants `Intersection` through `Worklist` (tags `23..=33`).
    fn enc_call_upper(&self, encoded: &mut WireOwnedBytes, pool: CallPool, call: &OperatorCall) {
        match call {
            OperatorCall::Intersection(args) => {
                self.wire.write_tag(encoded, WireTag(23_u8));
                self.enc_set(encoded, args);
            }
            OperatorCall::Order(args) => {
                self.wire.write_tag(encoded, WireTag(24_u8));
                self.enc_order(encoded, args);
            }
            OperatorCall::OrderedDfs(args) => {
                self.wire.write_tag(encoded, WireTag(25_u8));
                self.arguments.enc_ordered_dfs(encoded, args);
            }
            OperatorCall::OrderedMatch(args) => {
                self.wire.write_tag(encoded, WireTag(26_u8));
                self.enc_ordered_match(encoded, args);
            }
            OperatorCall::Project(args) => {
                self.wire.write_tag(encoded, WireTag(27_u8));
                self.operators.enc_step(encoded, args.from);
                self.arguments.enc_cols(encoded, &args.columns);
            }
            OperatorCall::Rows(shared) => {
                self.wire.write_tag(encoded, WireTag(28_u8));
                self.enc_rows(encoded, shared);
            }
            OperatorCall::Select(args) => {
                self.wire.write_tag(encoded, WireTag(29_u8));
                self.arguments.enc_select(encoded, pool, args);
            }
            OperatorCall::SourceMatches(args) => {
                self.wire.write_tag(encoded, WireTag(30_u8));
                self.arguments.enc_source_matches(encoded, args);
            }
            OperatorCall::SubtreeClass(args) => {
                self.wire.write_tag(encoded, WireTag(31_u8));
                self.arguments.enc_subtree_class(encoded, args);
            }
            OperatorCall::Union(args) => {
                self.wire.write_tag(encoded, WireTag(32_u8));
                self.enc_union(encoded, args);
            }
            OperatorCall::Worklist(args) => {
                self.wire.write_tag(encoded, WireTag(33_u8));
                self.arguments.enc_worklist(encoded, args);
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

    /// Append one [`OperatorCall`] to the payload.
    fn enc_call(&self, encoded: &mut WireOwnedBytes, pool: CallPool, call: &OperatorCall) {
        match call {
            OperatorCall::Antijoin(args) => {
                self.wire.write_tag(encoded, WireTag(0_u8));
                self.enc_antijoin(encoded, args);
            }
            OperatorCall::AsOf(args) => {
                self.wire.write_tag(encoded, WireTag(1_u8));
                self.arguments.enc_as_of(encoded, args);
            }
            OperatorCall::Axis(args) => {
                self.wire.write_tag(encoded, WireTag(2_u8));
                self.enc_axis(encoded, args);
            }
            OperatorCall::Base(rel) => {
                self.wire.write_tag(encoded, WireTag(3_u8));
                self.wire.write_u32(encoded, WireU32(u32::from(*rel)));
            }
            OperatorCall::Capture(args) => {
                self.wire.write_tag(encoded, WireTag(4_u8));
                self.enc_capture(encoded, args);
            }
            OperatorCall::Closure(args) => {
                self.wire.write_tag(encoded, WireTag(5_u8));
                self.enc_edge(encoded, args);
            }
            OperatorCall::Cycles(args) => {
                self.wire.write_tag(encoded, WireTag(6_u8));
                self.enc_cycles(encoded, args);
            }
            OperatorCall::Difference(args) => {
                self.wire.write_tag(encoded, WireTag(7_u8));
                self.enc_set(encoded, args);
            }
            OperatorCall::Extend(args) => {
                self.wire.write_tag(encoded, WireTag(8_u8));
                self.enc_extend(encoded, args);
            }
            OperatorCall::FitsRendered(args) => {
                self.wire.write_tag(encoded, WireTag(9_u8));
                self.enc_fits_rendered(encoded, args);
            }
            OperatorCall::Follow(args) => {
                self.wire.write_tag(encoded, WireTag(10_u8));
                self.enc_edge(encoded, args);
            }
            OperatorCall::GroupCount(args) => {
                self.wire.write_tag(encoded, WireTag(11_u8));
                self.arguments.enc_group_count(encoded, args);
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
            | OperatorCall::Words(_) => self.arguments.enc_misc_call(encoded, call),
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
            | OperatorCall::Worklist(_) => self.enc_call_upper(encoded, pool, call),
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

    fn enc_calls(&self, encoded: &mut WireOwnedBytes, pool: CallPool, calls: &[OperatorCall]) {
        let point = match pool {
            CallPool::Prepared => concat!(module_path!(), stringify!(::enc_prepared_calls)),
            CallPool::Catalog => concat!(module_path!(), stringify!(::enc_catalog_calls)),
        };
        self.instruments.measure(point.into(), || {
            self.wire.write_len(encoded, WireLen(calls.len()));
            for call in calls {
                self.enc_call(encoded, pool, call);
            }
        });
    }

    fn dec_call(&self, unread: &mut WireBytes<'_>) -> Result<OperatorCall, PackDecodeFault> {
        let tag = self.wire.read_tag(unread)?;
        match tag.0 {
            0_u8 => Ok(OperatorCall::Antijoin(AntijoinArguments {
                left: self.operators.dec_step(unread)?,
                right: self.operators.dec_step(unread)?,
                left_on: self.arguments.dec_cols(unread)?,
                right_on: self.arguments.dec_cols(unread)?,
            })),
            1_u8 => Ok(OperatorCall::AsOf(self.arguments.dec_as_of(unread)?)),
            2_u8 => Ok(OperatorCall::Axis(AxisArguments {
                from: self.operators.dec_step(unread)?,
                relation: self.operators.dec_step(unread)?,
                direction: self.dec_direction(unread)?,
                domain: self.operators.dec_step(unread)?,
                exists: self.operators.dec_exists_mark(unread)?,
            })),
            3_u8 => Ok(OperatorCall::Base(RelationInput::from(
                self.wire.read_u32(unread)?.0,
            ))),
            4_u8 => Ok(OperatorCall::Capture(self.dec_capture(unread)?)),
            5_u8 => Ok(OperatorCall::Closure(self.dec_edge(unread)?)),
            6_u8 => Ok(OperatorCall::Cycles(CyclesArguments {
                edges: self.operators.dec_step(unread)?,
                source: ColumnName::from(self.wire.read_string(unread)?.0),
                destination: ColumnName::from(self.wire.read_string(unread)?.0),
            })),
            7_u8 => Ok(OperatorCall::Difference(self.dec_set(unread)?)),
            8_u8 => Ok(OperatorCall::Extend(ExtendArguments {
                from: self.operators.dec_step(unread)?,
                values: self.wire.read_vec(unread, |cur| {
                    Ok(ExtendedValue {
                        name: ColumnName::from(self.wire.read_string(cur)?.0),
                        value: self.operators.dec_constant(cur)?,
                    })
                })?,
            })),
            9_u8 => Ok(OperatorCall::FitsRendered(FitsRenderedArguments {
                from: self.operators.dec_step(unread)?,
                texts: self.arguments.dec_cols(unread)?,
                literals: self.wire.read_vec(unread, |cur| {
                    Ok(LiteralText::from(self.wire.read_string(cur)?.0))
                })?,
                span: ColumnName::from(self.wire.read_string(unread)?.0),
                max_line: WholeNumber::from(self.wire.read_i64(unread)?.0),
                tab_width: WholeNumber::from(self.wire.read_i64(unread)?.0),
            })),
            10_u8 => Ok(OperatorCall::Follow(self.dec_edge(unread)?)),
            11_u8 => Ok(OperatorCall::GroupCount(
                self.arguments.dec_group_count(unread)?,
            )),
            12_u8..=22_u8 => self.arguments.dec_misc_call(tag, unread),
            23_u8 => Ok(OperatorCall::Intersection(self.dec_set(unread)?)),
            24_u8 => Ok(OperatorCall::Order(self.dec_order(unread)?)),
            25_u8 => Ok(OperatorCall::OrderedDfs(
                self.arguments.dec_ordered_dfs(unread)?,
            )),
            26_u8 => Ok(OperatorCall::OrderedMatch(OrderedMatchArguments {
                left: self.operators.dec_step(unread)?,
                right: self.operators.dec_step(unread)?,
                left_on: self.arguments.dec_cols(unread)?,
                right_on: self.arguments.dec_cols(unread)?,
                left_order: ColumnName::from(self.wire.read_string(unread)?.0),
                right_order: ColumnName::from(self.wire.read_string(unread)?.0),
                output: self.arguments.dec_output_cols(unread)?,
            })),
            27_u8 => Ok(OperatorCall::Project(ProjectArguments {
                from: self.operators.dec_step(unread)?,
                columns: self.arguments.dec_cols(unread)?,
            })),
            28_u8 => {
                let rows = self.wire.read_vec(unread, |cur| {
                    let cells = self.wire.read_vec(cur, |inner| {
                        Ok(LiteralText::from(self.wire.read_string(inner)?.0))
                    })?;
                    Ok(ConstantRow { cells })
                })?;
                let columns = self.arguments.dec_cols(unread)?;
                Ok(OperatorCall::Rows(SharedRows::from(RowsArguments {
                    rows,
                    columns,
                })))
            }
            29_u8 => Ok(OperatorCall::Select(self.arguments.dec_select(unread)?)),
            30_u8 => Ok(OperatorCall::SourceMatches(
                self.arguments.dec_source_matches(unread)?,
            )),
            31_u8 => Ok(OperatorCall::SubtreeClass(
                self.arguments.dec_subtree_class(unread)?,
            )),
            32_u8 => Ok(OperatorCall::Union(UnionArguments {
                left: self.operators.dec_step(unread)?,
                right: self.operators.dec_step(unread)?,
                extra: self
                    .wire
                    .read_vec(unread, |cur| self.operators.dec_step(cur))?,
            })),
            33_u8 => Ok(OperatorCall::Worklist(self.arguments.dec_worklist(unread)?)),
            _ => Err(PackDecodeFault::InvalidPayload),
        }
    }
}
