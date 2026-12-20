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
pub(super) struct CallCodecService<W, O, A, I> {
    /// Binary representation and checked cursor operations.
    wire: W,
    /// Operator primitives shared by both pool formats.
    operators: O,
    /// Selection, traversal and aggregate arguments.
    arguments: A,
    /// Recorder supplied by the composition root.
    instruments: I,
}

impl<
    W: PackWireServicePort<Instruments = I>,
    O: OperatorCodecServicePort<Instruments = I>,
    A: CallArgsCodecServicePort<Instruments = I>,
    I: Instruments,
> CallCodecService<W, O, A, I>
{
    /// Bind the dependencies once for all groups.
    pub(super) const fn new(wire: W, operators: O, arguments: A, instruments: I) -> Self {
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
            1_u8 => Ok(EdgeKeys::Written(self.arguments.dec_cols(unread)?.0)),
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
            .write_len(encoded, WireLen(args.written_inputs.0.len()));
        for &step in &args.written_inputs.0 {
            self.operators.enc_step(encoded, step);
        }
    }

    /// Read [`SetArguments`].
    fn dec_set(&self, unread: &mut WireBytes<'_>) -> Result<SetArguments, PackDecodeFault> {
        let left = self.operators.dec_step(unread)?;
        let right = self.operators.dec_step(unread)?;
        let header = self.wire.read_vec_header(unread)?;
        let mut written = Vec::with_capacity(header.prealloc.0);
        for _ in 0..header.count.0 {
            written.push(self.operators.dec_step(unread)?);
        }
        Ok(SetArguments {
            left,
            right,
            written_inputs: StepInputs(written),
        })
    }

    /// Write [`OrderArguments`].
    fn enc_order(&self, encoded: &mut WireOwnedBytes, args: &OrderArguments) {
        self.operators.enc_step(encoded, args.from);
        self.arguments.enc_cols(encoded, &args.keys);
        self.wire.write_len(encoded, WireLen(args.by.len()));
        for cmp in &args.by {
            self.wire.write_str(encoded, WireStr(cmp.column.as_ref()));
            let kind_tag = match cmp.kind {
                OrderKind::Number => 0_u8,
                OrderKind::Text => 1_u8,
                OrderKind::Natural => 2_u8,
                OrderKind::NaturalFolded => 3_u8,
            };
            self.wire.write_tag(encoded, WireTag(kind_tag));
            let dir_tag = match cmp.direction {
                SortDirection::Ascending => 0_u8,
                SortDirection::Descending => 1_u8,
            };
            self.wire.write_tag(encoded, WireTag(dir_tag));
        }
        self.wire
            .write_str(encoded, WireStr(args.position.as_ref()));
        self.wire.write_str(encoded, WireStr(args.rank.as_ref()));
        self.wire.write_str(encoded, WireStr(args.step.as_ref()));
    }

    /// Read [`OrderArguments`].
    fn dec_order(&self, unread: &mut WireBytes<'_>) -> Result<OrderArguments, PackDecodeFault> {
        let from = self.operators.dec_step(unread)?;
        let keys = self.arguments.dec_cols(unread)?.0;
        let header = self.wire.read_vec_header(unread)?;
        let mut by = Vec::with_capacity(header.prealloc.0);
        for _ in 0..header.count.0 {
            let column = ColumnName::from(self.wire.read_string(unread)?.0);
            let kind = match self.wire.read_tag(unread)?.0 {
                0_u8 => OrderKind::Number,
                1_u8 => OrderKind::Text,
                2_u8 => OrderKind::Natural,
                3_u8 => OrderKind::NaturalFolded,
                _ => return Err(PackDecodeFault::InvalidPayload),
            };
            let direction = match self.wire.read_tag(unread)?.0 {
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
            captures: self.arguments.dec_cols(unread)?.0,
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
        self.wire.write_len(encoded, WireLen(args.literals.len()));
        for lit in &args.literals {
            self.wire.write_str(encoded, WireStr(lit.as_ref()));
        }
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
        let args = shared.as_ref();
        self.wire.write_len(encoded, WireLen(args.rows.len()));
        for row in &args.rows {
            self.wire.write_len(encoded, WireLen(row.cells.len()));
            for cell in &row.cells {
                self.wire.write_str(encoded, WireStr(cell.as_ref()));
            }
        }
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
        self.wire.write_len(encoded, WireLen(args.values.len()));
        for val in &args.values {
            self.wire.write_str(encoded, WireStr(val.name.as_ref()));
            self.operators.enc_constant(encoded, &val.value);
        }
    }

    /// Write [`UnionArguments`].
    fn enc_union(&self, encoded: &mut WireOwnedBytes, args: &UnionArguments) {
        self.operators.enc_step(encoded, args.left);
        self.operators.enc_step(encoded, args.right);
        self.wire.write_len(encoded, WireLen(args.extra.len()));
        for &step in &args.extra {
            self.operators.enc_step(encoded, step);
        }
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

    /// Read [`OperatorCall::Extend`].
    fn dec_extend(&self, unread: &mut WireBytes<'_>) -> Result<OperatorCall, PackDecodeFault> {
        let from = self.operators.dec_step(unread)?;
        let header = self.wire.read_vec_header(unread)?;
        let mut values = Vec::with_capacity(header.prealloc.0);
        for _ in 0..header.count.0 {
            values.push(ExtendedValue {
                name: ColumnName::from(self.wire.read_string(unread)?.0),
                value: self.operators.dec_constant(unread)?,
            });
        }
        Ok(OperatorCall::Extend(ExtendArguments { from, values }))
    }

    /// Read [`OperatorCall::FitsRendered`].
    fn dec_fits_rendered(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<OperatorCall, PackDecodeFault> {
        let from = self.operators.dec_step(unread)?;
        let texts = self.arguments.dec_cols(unread)?.0;
        let header = self.wire.read_vec_header(unread)?;
        let mut literals = Vec::with_capacity(header.prealloc.0);
        for _ in 0..header.count.0 {
            literals.push(LiteralText::from(self.wire.read_string(unread)?.0));
        }
        let span = ColumnName::from(self.wire.read_string(unread)?.0);
        let max_line = WholeNumber::from(self.wire.read_i64(unread)?.0);
        let tab_width = WholeNumber::from(self.wire.read_i64(unread)?.0);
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
        let row_header = self.wire.read_vec_header(unread)?;
        let mut rows = Vec::with_capacity(row_header.prealloc.0);
        for _ in 0..row_header.count.0 {
            let cell_header = self.wire.read_vec_header(unread)?;
            let mut cells = Vec::with_capacity(cell_header.prealloc.0);
            for _ in 0..cell_header.count.0 {
                cells.push(LiteralText::from(self.wire.read_string(unread)?.0));
            }
            rows.push(ConstantRow { cells });
        }
        let columns = self.arguments.dec_cols(unread)?.0;
        Ok(OperatorCall::Rows(SharedRows::from(RowsArguments {
            rows,
            columns,
        })))
    }

    /// Read [`OperatorCall::Union`].
    fn dec_union(&self, unread: &mut WireBytes<'_>) -> Result<OperatorCall, PackDecodeFault> {
        let left = self.operators.dec_step(unread)?;
        let right = self.operators.dec_step(unread)?;
        let header = self.wire.read_vec_header(unread)?;
        let mut extra = Vec::with_capacity(header.prealloc.0);
        for _ in 0..header.count.0 {
            extra.push(self.operators.dec_step(unread)?);
        }
        Ok(OperatorCall::Union(UnionArguments { left, right, extra }))
    }
}

impl<
    W: PackWireServicePort<Instruments = I>,
    O: OperatorCodecServicePort<Instruments = I>,
    A: CallArgsCodecServicePort<Instruments = I>,
    I: Instruments,
> CallCodecServicePort for CallCodecService<W, O, A, I>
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
                left_on: self.arguments.dec_cols(unread)?.0,
                right_on: self.arguments.dec_cols(unread)?.0,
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
            8_u8 => self.dec_extend(unread),
            9_u8 => self.dec_fits_rendered(unread),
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
                left_on: self.arguments.dec_cols(unread)?.0,
                right_on: self.arguments.dec_cols(unread)?.0,
                left_order: ColumnName::from(self.wire.read_string(unread)?.0),
                right_order: ColumnName::from(self.wire.read_string(unread)?.0),
                output: self.arguments.dec_output_cols(unread)?.0,
            })),
            27_u8 => Ok(OperatorCall::Project(ProjectArguments {
                from: self.operators.dec_step(unread)?,
                columns: self.arguments.dec_cols(unread)?.0,
            })),
            28_u8 => self.dec_rows(unread),
            29_u8 => Ok(OperatorCall::Select(self.arguments.dec_select(unread)?)),
            30_u8 => Ok(OperatorCall::SourceMatches(
                self.arguments.dec_source_matches(unread)?,
            )),
            31_u8 => Ok(OperatorCall::SubtreeClass(
                self.arguments.dec_subtree_class(unread)?,
            )),
            32_u8 => self.dec_union(unread),
            33_u8 => Ok(OperatorCall::Worklist(self.arguments.dec_worklist(unread)?)),
            _ => Err(PackDecodeFault::InvalidPayload),
        }
    }
}
