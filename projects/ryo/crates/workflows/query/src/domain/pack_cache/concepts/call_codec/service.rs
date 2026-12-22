//! Direct binary wire encoding and fail-closed decoding for [`OperatorCall`].

use super::super::super::types::{CallPool, PackDecodeFault};
use super::super::call_args_codec::interface::CallArgsCodecServicePort;
use super::super::operator_codec::interface::OperatorCodecServicePort;
use super::super::pack_wire::interface::PackWireServicePort;
use super::super::pack_wire::types::{
    WireBytes, WireI64, WireLen, WireOwnedBytes, WireStr, WireTag, WireU32,
};
use super::interface::CallCodecServicePort;
use instrumentation::Instruments;
use ryo_operators::compare::types::{LiteralText, WholeNumber};
use ryo_operators::operands::types::{
    CaptureSeparator, ConstantRow, Direction, EdgeKeys, ExtendedValue, OrderComparison, OrderKind,
    SortDirection, StepInputs,
};
use ryo_operators::operator_catalog::types::{
    AntijoinArguments, AxisArguments, CaptureArguments, CyclesArguments, EdgeArguments,
    ExtendArguments, FitsRenderedArguments, OperatorCall, OrderArguments, OrderedMatchArguments,
    ProjectArguments, RowsArguments, SetArguments, SharedRows, UnionArguments,
};
use ryo_operators::steps::types::RelationInput;
use ryo_table::table::types::ColumnName;

/// [`CallCodecServicePort`] implementation bound to the load recorder and pack format.
#[derive(Debug, Clone)]
pub(super) struct CallCodecService<I, CallPoolFormat> {
    /// Recorder supplied by the composition root.
    instruments: I,
    /// Pool format.
    format: CallPoolFormat,
}
/// Wire format.
#[derive(Clone)]
pub(super) struct CallWireFormat<W, O> {
    /// Binary representation and checked cursor operations.
    wire: W,
    /// Operator primitives shared by both pool formats.
    operators: O,
}
/// Pool format.
#[derive(Clone)]
pub(super) struct CallPoolFormat<CallWireFormat, A> {
    /// Wire format.
    encoding: CallWireFormat,
    /// Selection, traversal and aggregate arguments.
    arguments: A,
}

impl<
    W: PackWireServicePort<Instruments = I>,
    O: OperatorCodecServicePort<Instruments = I>,
    A: CallArgsCodecServicePort<Instruments = I>,
    I: Instruments,
> CallCodecService<I, CallPoolFormat<CallWireFormat<W, O>, A>>
{
    /// Bind the dependencies once for all groups.
    pub(super) const fn new(wire: W, operators: O, arguments: A, instruments: I) -> Self {
        Self {
            instruments,
            format: CallPoolFormat {
                encoding: CallWireFormat { wire, operators },
                arguments,
            },
        }
    }

    /// Write [`EdgeKeys`].
    fn enc_edge_keys(&self, encoded: &mut WireOwnedBytes, keys: &EdgeKeys) {
        let wire = &self.format.encoding.wire;
        match keys {
            EdgeKeys::Unwritten => wire.write_tag(encoded, WireTag(0_u8)),
            EdgeKeys::Written(cols) => {
                wire.write_tag(encoded, WireTag(1_u8));
                self.format.arguments.enc_cols(encoded, cols);
            }
        }
    }

    /// Read [`EdgeKeys`].
    fn dec_edge_keys(&self, unread: &mut WireBytes<'_>) -> Result<EdgeKeys, PackDecodeFault> {
        match self.format.encoding.wire.read_tag(unread)?.0 {
            0_u8 => Ok(EdgeKeys::Unwritten),
            1_u8 => Ok(EdgeKeys::Written(self.format.arguments.dec_cols(unread)?.0)),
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
        self.format.encoding.wire.write_tag(encoded, WireTag(tag));
    }

    /// Read [`Direction`].
    fn dec_direction(&self, unread: &mut WireBytes<'_>) -> Result<Direction, PackDecodeFault> {
        match self.format.encoding.wire.read_tag(unread)?.0 {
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
        let wire = &self.format.encoding.wire;
        self.format.encoding.operators.enc_step(encoded, args.edges);
        wire.write_str(encoded, WireStr(args.source.as_ref()));
        wire.write_str(encoded, WireStr(args.destination.as_ref()));
        self.enc_edge_keys(encoded, &args.keys);
    }

    /// Read [`EdgeArguments`].
    fn dec_edge(&self, unread: &mut WireBytes<'_>) -> Result<EdgeArguments, PackDecodeFault> {
        let wire = &self.format.encoding.wire;
        Ok(EdgeArguments {
            edges: self.format.encoding.operators.dec_step(unread)?,
            source: ColumnName::from(wire.read_string(unread)?.0),
            destination: ColumnName::from(wire.read_string(unread)?.0),
            keys: self.dec_edge_keys(unread)?,
        })
    }

    /// Write [`SetArguments`].
    fn enc_set(&self, encoded: &mut WireOwnedBytes, args: &SetArguments) {
        let operators = &self.format.encoding.operators;
        operators.enc_step(encoded, args.left);
        operators.enc_step(encoded, args.right);
        self.format
            .encoding
            .wire
            .write_len(encoded, WireLen(args.written_inputs.0.len()));
        for &step in &args.written_inputs.0 {
            operators.enc_step(encoded, step);
        }
    }

    /// Read [`SetArguments`].
    fn dec_set(&self, unread: &mut WireBytes<'_>) -> Result<SetArguments, PackDecodeFault> {
        let operators = &self.format.encoding.operators;
        let left = operators.dec_step(unread)?;
        let right = operators.dec_step(unread)?;
        let header = self.format.encoding.wire.read_vec_header(unread)?;
        let mut written = Vec::with_capacity(header.prealloc.0);
        for _ in 0..header.count.0 {
            written.push(operators.dec_step(unread)?);
        }
        Ok(SetArguments {
            left,
            right,
            written_inputs: StepInputs(written),
        })
    }

    /// Write [`OrderArguments`].
    fn enc_order(&self, encoded: &mut WireOwnedBytes, args: &OrderArguments) {
        let wire = &self.format.encoding.wire;
        self.format.encoding.operators.enc_step(encoded, args.from);
        self.format.arguments.enc_cols(encoded, &args.keys);
        wire.write_len(encoded, WireLen(args.by.len()));
        for cmp in &args.by {
            wire.write_str(encoded, WireStr(cmp.column.as_ref()));
            let kind_tag = match cmp.kind {
                OrderKind::Number => 0_u8,
                OrderKind::Text => 1_u8,
                OrderKind::Natural => 2_u8,
                OrderKind::NaturalFolded => 3_u8,
            };
            wire.write_tag(encoded, WireTag(kind_tag));
            let dir_tag = match cmp.direction {
                SortDirection::Ascending => 0_u8,
                SortDirection::Descending => 1_u8,
            };
            wire.write_tag(encoded, WireTag(dir_tag));
        }
        wire.write_str(encoded, WireStr(args.position.as_ref()));
        wire.write_str(encoded, WireStr(args.rank.as_ref()));
        wire.write_str(encoded, WireStr(args.step.as_ref()));
    }

    /// Read [`OrderArguments`].
    fn dec_order(&self, unread: &mut WireBytes<'_>) -> Result<OrderArguments, PackDecodeFault> {
        let wire = &self.format.encoding.wire;
        let from = self.format.encoding.operators.dec_step(unread)?;
        let keys = self.format.arguments.dec_cols(unread)?.0;
        let header = wire.read_vec_header(unread)?;
        let mut by = Vec::with_capacity(header.prealloc.0);
        for _ in 0..header.count.0 {
            let column = ColumnName::from(wire.read_string(unread)?.0);
            let kind = match wire.read_tag(unread)?.0 {
                0_u8 => OrderKind::Number,
                1_u8 => OrderKind::Text,
                2_u8 => OrderKind::Natural,
                3_u8 => OrderKind::NaturalFolded,
                _ => return Err(PackDecodeFault::InvalidPayload),
            };
            let direction = match wire.read_tag(unread)?.0 {
                0_u8 => SortDirection::Ascending,
                1_u8 => SortDirection::Descending,
                _ => return Err(PackDecodeFault::InvalidPayload),
            };
            by.push(OrderComparison {
                column,
                kind,
                direction,
            });
        }
        Ok(OrderArguments {
            from,
            keys,
            by,
            position: ColumnName::from(wire.read_string(unread)?.0),
            rank: ColumnName::from(wire.read_string(unread)?.0),
            step: ColumnName::from(wire.read_string(unread)?.0),
        })
    }

    /// Write [`CaptureArguments`].
    fn enc_capture(&self, encoded: &mut WireOwnedBytes, args: &CaptureArguments) {
        let wire = &self.format.encoding.wire;
        self.format.encoding.operators.enc_step(encoded, args.from);
        wire.write_str(encoded, WireStr(args.path.as_ref()));
        wire.write_str(encoded, WireStr(args.pattern.as_ref()));
        self.format.arguments.enc_cols(encoded, &args.captures);
        match &args.separator {
            CaptureSeparator::Unwritten => wire.write_tag(encoded, WireTag(0_u8)),
            CaptureSeparator::Written(sep) => {
                wire.write_tag(encoded, WireTag(1_u8));
                wire.write_str(encoded, WireStr(sep.as_ref()));
            }
        }
    }

    /// Read [`CaptureArguments`].
    fn dec_capture(&self, unread: &mut WireBytes<'_>) -> Result<CaptureArguments, PackDecodeFault> {
        let wire = &self.format.encoding.wire;
        Ok(CaptureArguments {
            from: self.format.encoding.operators.dec_step(unread)?,
            path: ColumnName::from(wire.read_string(unread)?.0),
            pattern: LiteralText::from(wire.read_string(unread)?.0),
            captures: self.format.arguments.dec_cols(unread)?.0,
            separator: match wire.read_tag(unread)?.0 {
                0_u8 => CaptureSeparator::Unwritten,
                1_u8 => CaptureSeparator::Written(LiteralText::from(wire.read_string(unread)?.0)),
                _ => return Err(PackDecodeFault::InvalidPayload),
            },
        })
    }

    /// Write [`FitsRenderedArguments`].
    fn enc_fits_rendered(&self, encoded: &mut WireOwnedBytes, args: &FitsRenderedArguments) {
        let wire = &self.format.encoding.wire;
        self.format.encoding.operators.enc_step(encoded, args.from);
        self.format.arguments.enc_cols(encoded, &args.texts);
        wire.write_len(encoded, WireLen(args.literals.len()));
        for lit in &args.literals {
            wire.write_str(encoded, WireStr(lit.as_ref()));
        }
        wire.write_str(encoded, WireStr(args.span.as_ref()));
        wire.write_i64(encoded, WireI64(i64::from(args.max_line)));
        wire.write_i64(encoded, WireI64(i64::from(args.tab_width)));
    }

    /// Write [`OrderedMatchArguments`].
    fn enc_ordered_match(&self, encoded: &mut WireOwnedBytes, args: &OrderedMatchArguments) {
        let arguments = &self.format.arguments;
        let operators = &self.format.encoding.operators;
        let wire = &self.format.encoding.wire;
        operators.enc_step(encoded, args.left);
        operators.enc_step(encoded, args.right);
        arguments.enc_cols(encoded, &args.left_on);
        arguments.enc_cols(encoded, &args.right_on);
        wire.write_str(encoded, WireStr(args.left_order.as_ref()));
        wire.write_str(encoded, WireStr(args.right_order.as_ref()));
        arguments.enc_output_cols(encoded, &args.output);
    }

    /// Write [`SharedRows`].
    fn enc_rows(&self, encoded: &mut WireOwnedBytes, shared: &SharedRows) {
        let wire = &self.format.encoding.wire;
        let args = shared.as_ref();
        wire.write_len(encoded, WireLen(args.rows.len()));
        for row in &args.rows {
            wire.write_len(encoded, WireLen(row.cells.len()));
            for cell in &row.cells {
                wire.write_str(encoded, WireStr(cell.as_ref()));
            }
        }
        self.format.arguments.enc_cols(encoded, &args.columns);
    }

    /// Write [`AntijoinArguments`].
    fn enc_antijoin(&self, encoded: &mut WireOwnedBytes, args: &AntijoinArguments) {
        let arguments = &self.format.arguments;
        let operators = &self.format.encoding.operators;
        operators.enc_step(encoded, args.left);
        operators.enc_step(encoded, args.right);
        arguments.enc_cols(encoded, &args.left_on);
        arguments.enc_cols(encoded, &args.right_on);
    }

    /// Write [`AxisArguments`].
    fn enc_axis(&self, encoded: &mut WireOwnedBytes, args: &AxisArguments) {
        let operators = &self.format.encoding.operators;
        operators.enc_step(encoded, args.from);
        operators.enc_step(encoded, args.relation);
        self.enc_direction(encoded, args.direction);
        operators.enc_step(encoded, args.domain);
        operators.enc_exists_mark(encoded, args.exists);
    }

    /// Write [`CyclesArguments`].
    fn enc_cycles(&self, encoded: &mut WireOwnedBytes, args: &CyclesArguments) {
        let wire = &self.format.encoding.wire;
        self.format.encoding.operators.enc_step(encoded, args.edges);
        wire.write_str(encoded, WireStr(args.source.as_ref()));
        wire.write_str(encoded, WireStr(args.destination.as_ref()));
    }

    /// Write [`ExtendArguments`].
    fn enc_extend(&self, encoded: &mut WireOwnedBytes, args: &ExtendArguments) {
        let operators = &self.format.encoding.operators;
        let wire = &self.format.encoding.wire;
        operators.enc_step(encoded, args.from);
        wire.write_len(encoded, WireLen(args.values.len()));
        for val in &args.values {
            wire.write_str(encoded, WireStr(val.name.as_ref()));
            operators.enc_constant(encoded, &val.value);
        }
    }

    /// Write [`UnionArguments`].
    fn enc_union(&self, encoded: &mut WireOwnedBytes, args: &UnionArguments) {
        let operators = &self.format.encoding.operators;
        operators.enc_step(encoded, args.left);
        operators.enc_step(encoded, args.right);
        self.format
            .encoding
            .wire
            .write_len(encoded, WireLen(args.extra.len()));
        for &step in &args.extra {
            operators.enc_step(encoded, step);
        }
    }

    /// Write [`OperatorCall`] variants `Intersection` through `Worklist` (tags `23..=33`).
    fn enc_call_upper(&self, encoded: &mut WireOwnedBytes, pool: CallPool, call: &OperatorCall) {
        let arguments = &self.format.arguments;
        let wire = &self.format.encoding.wire;
        match call {
            OperatorCall::Intersection(args) => {
                wire.write_tag(encoded, WireTag(23_u8));
                self.enc_set(encoded, args);
            }
            OperatorCall::Order(args) => {
                wire.write_tag(encoded, WireTag(24_u8));
                self.enc_order(encoded, args);
            }
            OperatorCall::OrderedDfs(args) => {
                wire.write_tag(encoded, WireTag(25_u8));
                arguments.enc_ordered_dfs(encoded, args);
            }
            OperatorCall::OrderedMatch(args) => {
                wire.write_tag(encoded, WireTag(26_u8));
                self.enc_ordered_match(encoded, args);
            }
            OperatorCall::Project(args) => {
                wire.write_tag(encoded, WireTag(27_u8));
                self.format.encoding.operators.enc_step(encoded, args.from);
                arguments.enc_cols(encoded, &args.columns);
            }
            OperatorCall::Rows(shared) => {
                wire.write_tag(encoded, WireTag(28_u8));
                self.enc_rows(encoded, shared);
            }
            OperatorCall::Select(args) => {
                wire.write_tag(encoded, WireTag(29_u8));
                arguments.enc_select(encoded, pool, args);
            }
            OperatorCall::SourceMatches(args) => {
                wire.write_tag(encoded, WireTag(30_u8));
                arguments.enc_source_matches(encoded, args);
            }
            OperatorCall::SubtreeClass(args) => {
                wire.write_tag(encoded, WireTag(31_u8));
                arguments.enc_subtree_class(encoded, args);
            }
            OperatorCall::Union(args) => {
                wire.write_tag(encoded, WireTag(32_u8));
                self.enc_union(encoded, args);
            }
            OperatorCall::Worklist(args) => {
                wire.write_tag(encoded, WireTag(33_u8));
                arguments.enc_worklist(encoded, args);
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
        let arguments = &self.format.arguments;
        let wire = &self.format.encoding.wire;
        match call {
            OperatorCall::Antijoin(args) => {
                wire.write_tag(encoded, WireTag(0_u8));
                self.enc_antijoin(encoded, args);
            }
            OperatorCall::AsOf(args) => {
                wire.write_tag(encoded, WireTag(1_u8));
                arguments.enc_as_of(encoded, args);
            }
            OperatorCall::Axis(args) => {
                wire.write_tag(encoded, WireTag(2_u8));
                self.enc_axis(encoded, args);
            }
            OperatorCall::Base(rel) => {
                wire.write_tag(encoded, WireTag(3_u8));
                wire.write_u32(encoded, WireU32(u32::from(*rel)));
            }
            OperatorCall::Capture(args) => {
                wire.write_tag(encoded, WireTag(4_u8));
                self.enc_capture(encoded, args);
            }
            OperatorCall::Closure(args) => {
                wire.write_tag(encoded, WireTag(5_u8));
                self.enc_edge(encoded, args);
            }
            OperatorCall::Cycles(args) => {
                wire.write_tag(encoded, WireTag(6_u8));
                self.enc_cycles(encoded, args);
            }
            OperatorCall::Difference(args) => {
                wire.write_tag(encoded, WireTag(7_u8));
                self.enc_set(encoded, args);
            }
            OperatorCall::Extend(args) => {
                wire.write_tag(encoded, WireTag(8_u8));
                self.enc_extend(encoded, args);
            }
            OperatorCall::FitsRendered(args) => {
                wire.write_tag(encoded, WireTag(9_u8));
                self.enc_fits_rendered(encoded, args);
            }
            OperatorCall::Follow(args) => {
                wire.write_tag(encoded, WireTag(10_u8));
                self.enc_edge(encoded, args);
            }
            OperatorCall::GroupCount(args) => {
                wire.write_tag(encoded, WireTag(11_u8));
                arguments.enc_group_count(encoded, args);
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
            | OperatorCall::Words(_) => arguments.enc_misc_call(encoded, call),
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

    /// Read [`OperatorCall::Extend`].
    fn dec_extend(&self, unread: &mut WireBytes<'_>) -> Result<OperatorCall, PackDecodeFault> {
        let operators = &self.format.encoding.operators;
        let wire = &self.format.encoding.wire;
        let from = operators.dec_step(unread)?;
        let header = wire.read_vec_header(unread)?;
        let mut values = Vec::with_capacity(header.prealloc.0);
        for _ in 0..header.count.0 {
            values.push(ExtendedValue {
                name: ColumnName::from(wire.read_string(unread)?.0),
                value: operators.dec_constant(unread)?,
            });
        }
        Ok(OperatorCall::Extend(ExtendArguments { from, values }))
    }

    /// Read [`OperatorCall::FitsRendered`].
    fn dec_fits_rendered(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<OperatorCall, PackDecodeFault> {
        let wire = &self.format.encoding.wire;
        let from = self.format.encoding.operators.dec_step(unread)?;
        let texts = self.format.arguments.dec_cols(unread)?.0;
        let header = wire.read_vec_header(unread)?;
        let mut literals = Vec::with_capacity(header.prealloc.0);
        for _ in 0..header.count.0 {
            literals.push(LiteralText::from(wire.read_string(unread)?.0));
        }
        let span = ColumnName::from(wire.read_string(unread)?.0);
        let max_line = WholeNumber::from(wire.read_i64(unread)?.0);
        let tab_width = WholeNumber::from(wire.read_i64(unread)?.0);
        Ok(OperatorCall::FitsRendered(FitsRenderedArguments {
            from,
            texts,
            literals,
            span,
            max_line,
            tab_width,
        }))
    }

    /// Read [`OperatorCall::Rows`].
    fn dec_rows(&self, unread: &mut WireBytes<'_>) -> Result<OperatorCall, PackDecodeFault> {
        let wire = &self.format.encoding.wire;
        let row_header = wire.read_vec_header(unread)?;
        let mut rows = Vec::with_capacity(row_header.prealloc.0);
        for _ in 0..row_header.count.0 {
            let cell_header = wire.read_vec_header(unread)?;
            let mut cells = Vec::with_capacity(cell_header.prealloc.0);
            for _ in 0..cell_header.count.0 {
                cells.push(LiteralText::from(wire.read_string(unread)?.0));
            }
            rows.push(ConstantRow { cells });
        }
        let columns = self.format.arguments.dec_cols(unread)?.0;
        Ok(OperatorCall::Rows(SharedRows::from(RowsArguments {
            rows,
            columns,
        })))
    }

    /// Read [`OperatorCall::Union`].
    fn dec_union(&self, unread: &mut WireBytes<'_>) -> Result<OperatorCall, PackDecodeFault> {
        let operators = &self.format.encoding.operators;
        let left = operators.dec_step(unread)?;
        let right = operators.dec_step(unread)?;
        let header = self.format.encoding.wire.read_vec_header(unread)?;
        let mut extra = Vec::with_capacity(header.prealloc.0);
        for _ in 0..header.count.0 {
            extra.push(operators.dec_step(unread)?);
        }
        Ok(OperatorCall::Union(UnionArguments { left, right, extra }))
    }
}

impl<
    W: PackWireServicePort<Instruments = I>,
    O: OperatorCodecServicePort<Instruments = I>,
    A: CallArgsCodecServicePort<Instruments = I>,
    I: Instruments,
> CallCodecServicePort for CallCodecService<I, CallPoolFormat<CallWireFormat<W, O>, A>>
{
    type Instruments = I;

    fn enc_calls(&self, encoded: &mut WireOwnedBytes, pool: CallPool, calls: &[OperatorCall]) {
        let point = match pool {
            CallPool::Prepared => concat!(module_path!(), stringify!(::enc_prepared_calls)),
            CallPool::Catalog => concat!(module_path!(), stringify!(::enc_catalog_calls)),
        };
        self.instruments.measure(point.into(), || {
            self.format
                .encoding
                .wire
                .write_len(encoded, WireLen(calls.len()));
            for call in calls {
                self.enc_call(encoded, pool, call);
            }
        });
    }

    fn dec_call(&self, unread: &mut WireBytes<'_>) -> Result<OperatorCall, PackDecodeFault> {
        let arguments = &self.format.arguments;
        let operators = &self.format.encoding.operators;
        let wire = &self.format.encoding.wire;
        let tag = wire.read_tag(unread)?;
        match tag.0 {
            0_u8 => Ok(OperatorCall::Antijoin(AntijoinArguments {
                left: operators.dec_step(unread)?,
                right: operators.dec_step(unread)?,
                left_on: arguments.dec_cols(unread)?.0,
                right_on: arguments.dec_cols(unread)?.0,
            })),
            1_u8 => Ok(OperatorCall::AsOf(arguments.dec_as_of(unread)?)),
            2_u8 => Ok(OperatorCall::Axis(AxisArguments {
                from: operators.dec_step(unread)?,
                relation: operators.dec_step(unread)?,
                direction: self.dec_direction(unread)?,
                domain: operators.dec_step(unread)?,
                exists: operators.dec_exists_mark(unread)?,
            })),
            3_u8 => Ok(OperatorCall::Base(RelationInput::from(
                wire.read_u32(unread)?.0,
            ))),
            4_u8 => Ok(OperatorCall::Capture(self.dec_capture(unread)?)),
            5_u8 => Ok(OperatorCall::Closure(self.dec_edge(unread)?)),
            6_u8 => Ok(OperatorCall::Cycles(CyclesArguments {
                edges: operators.dec_step(unread)?,
                source: ColumnName::from(wire.read_string(unread)?.0),
                destination: ColumnName::from(wire.read_string(unread)?.0),
            })),
            7_u8 => Ok(OperatorCall::Difference(self.dec_set(unread)?)),
            8_u8 => self.dec_extend(unread),
            9_u8 => self.dec_fits_rendered(unread),
            10_u8 => Ok(OperatorCall::Follow(self.dec_edge(unread)?)),
            11_u8 => Ok(OperatorCall::GroupCount(arguments.dec_group_count(unread)?)),
            12_u8..=22_u8 => arguments.dec_misc_call(tag, unread),
            23_u8 => Ok(OperatorCall::Intersection(self.dec_set(unread)?)),
            24_u8 => Ok(OperatorCall::Order(self.dec_order(unread)?)),
            25_u8 => Ok(OperatorCall::OrderedDfs(arguments.dec_ordered_dfs(unread)?)),
            26_u8 => Ok(OperatorCall::OrderedMatch(OrderedMatchArguments {
                left: operators.dec_step(unread)?,
                right: operators.dec_step(unread)?,
                left_on: arguments.dec_cols(unread)?.0,
                right_on: arguments.dec_cols(unread)?.0,
                left_order: ColumnName::from(wire.read_string(unread)?.0),
                right_order: ColumnName::from(wire.read_string(unread)?.0),
                output: arguments.dec_output_cols(unread)?.0,
            })),
            27_u8 => Ok(OperatorCall::Project(ProjectArguments {
                from: operators.dec_step(unread)?,
                columns: arguments.dec_cols(unread)?.0,
            })),
            28_u8 => self.dec_rows(unread),
            29_u8 => Ok(OperatorCall::Select(arguments.dec_select(unread)?)),
            30_u8 => Ok(OperatorCall::SourceMatches(
                arguments.dec_source_matches(unread)?,
            )),
            31_u8 => Ok(OperatorCall::SubtreeClass(
                arguments.dec_subtree_class(unread)?,
            )),
            32_u8 => self.dec_union(unread),
            33_u8 => Ok(OperatorCall::Worklist(arguments.dec_worklist(unread)?)),
            _ => Err(PackDecodeFault::InvalidPayload),
        }
    }
}
