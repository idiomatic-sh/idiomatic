//! Direct binary wire encoding and decoding for [`OperatorCall`] argument structs.

use super::super::super::types::{CallPool, PackDecodeFault};
use super::super::operator_codec::interface::OperatorCodecServicePort;
use super::super::pack_wire::interface::PackWireServicePort;
use super::super::pack_wire::types::{
    WireBytes, WireLen, WireOwnedBytes, WireStr, WireTag, WireU64,
};
use super::interface::CallArgsCodecServicePort;
use crate::domain::pack_cache::types::DecodedColumns;
use crate::domain::pack_cache::types::DecodedOutputColumns;
use instrumentation::Instruments;
use ryo_operators::compare::types::LiteralText;
use ryo_operators::operands::types::{
    AsOfBound, CapturedText, CountMark, CountedRows, OptionalColumn, OutputColumn, ProbeMark,
    RowCondition, SelectItem, SelectSource, SelectedColumns, SharedItems, Side, StepInputs,
};
use ryo_operators::operator_catalog::types::{
    AsOfArguments, GroupCountArguments, GroupDigestArguments, GroupOrderArguments,
    GroupOrdinalArguments, OperatorCall, OrderedDfsArguments, PrefixesArguments, RankArguments,
    RenderSyntaxArguments, ReplaceArguments, SelectArguments, SourceMatchesArguments,
    SpanBetweenArguments, SpanBoundsArguments, SubtreeClassArguments, WordsArguments,
    WorklistArguments,
};
use ryo_operators::steps::types::SourceOrdinal;
use ryo_table::table::types::ColumnName;

/// [`CallArgsCodecServicePort`] implementation bound to the load recorder and pack format.
#[derive(Debug, Clone)]
pub(super) struct CallArgsCodecService<I, CallArgsWireFormat> {
    /// Recorder supplied by the composition root.
    instruments: I,
    /// Wire format.
    format: CallArgsWireFormat,
}
/// Wire format.
#[derive(Clone)]
pub(super) struct CallArgsWireFormat<W, O> {
    /// Binary representation and checked cursor operations.
    args_wire: W,
    /// Primitive operator values in the same binary format.
    operators: O,
}

impl<
    W: PackWireServicePort<Instruments = I>,
    O: OperatorCodecServicePort<Instruments = I>,
    I: Instruments,
> CallArgsCodecService<I, CallArgsWireFormat<W, O>>
{
    /// Bind the dependencies once for all groups.
    pub(super) const fn new(wire: W, operators: O, instruments: I) -> Self {
        Self {
            instruments,
            format: CallArgsWireFormat {
                args_wire: wire,
                operators,
            },
        }
    }

    /// Write an [`OptionalColumn`].
    fn enc_opt_col(&self, encoded: &mut WireOwnedBytes, col: &OptionalColumn) {
        let args_wire = &self.format.args_wire;
        match col {
            OptionalColumn::Unwritten => args_wire.write_tag(encoded, WireTag(0_u8)),
            OptionalColumn::Written(name) => {
                args_wire.write_tag(encoded, WireTag(1_u8));
                args_wire.write_str(encoded, WireStr(name.as_ref()));
            }
        }
    }

    /// Read an [`OptionalColumn`].
    fn dec_opt_col(&self, unread: &mut WireBytes<'_>) -> Result<OptionalColumn, PackDecodeFault> {
        let args_wire = &self.format.args_wire;
        match args_wire.read_tag(unread)?.0 {
            0_u8 => Ok(OptionalColumn::Unwritten),
            1_u8 => Ok(OptionalColumn::Written(ColumnName::from(
                args_wire.read_string(unread)?.0,
            ))),
            _ => Err(PackDecodeFault::InvalidPayload),
        }
    }

    /// Write text, rank, and span [`OperatorCall`] variants (tags `16..=22`).
    fn enc_text_span_call(&self, encoded: &mut WireOwnedBytes, call: &OperatorCall) {
        let args_wire = &self.format.args_wire;
        let operators = &self.format.operators;
        match call {
            OperatorCall::Prefixes(args) => {
                args_wire.write_tag(encoded, WireTag(16_u8));
                operators.enc_step(encoded, args.from);
                args_wire.write_str(encoded, WireStr(args.text.as_ref()));
                args_wire.write_str(encoded, WireStr(args.separator.as_ref()));
                args_wire.write_str(encoded, WireStr(args.output.as_ref()));
            }
            OperatorCall::Rank(args) => {
                args_wire.write_tag(encoded, WireTag(17_u8));
                operators.enc_step(encoded, args.from);
                args_wire.write_str(encoded, WireStr(args.column.as_ref()));
                operators.enc_constant(encoded, &args.sets);
                args_wire.write_str(encoded, WireStr(args.output.as_ref()));
            }
            OperatorCall::RenderSyntax(args) => {
                args_wire.write_tag(encoded, WireTag(18_u8));
                operators.enc_step(encoded, args.from);
                args_wire.write_str(encoded, WireStr(args.node.as_ref()));
                args_wire.write_str(encoded, WireStr(args.context.as_ref()));
                args_wire.write_str(encoded, WireStr(args.output.as_ref()));
            }
            OperatorCall::Replace(args) => {
                args_wire.write_tag(encoded, WireTag(19_u8));
                operators.enc_step(encoded, args.from);
                args_wire.write_str(encoded, WireStr(args.text.as_ref()));
                args_wire.write_str(encoded, WireStr(args.pattern.as_ref()));
                args_wire.write_str(encoded, WireStr(args.replacement.as_ref()));
                args_wire.write_str(encoded, WireStr(args.output.as_ref()));
            }
            OperatorCall::SpanBetween(args) => {
                args_wire.write_tag(encoded, WireTag(20_u8));
                operators.enc_step(encoded, args.from);
                args_wire.write_str(encoded, WireStr(args.start.as_ref()));
                args_wire.write_str(encoded, WireStr(args.end.as_ref()));
                args_wire.write_str(encoded, WireStr(args.output.as_ref()));
            }
            OperatorCall::SpanBounds(args) => {
                args_wire.write_tag(encoded, WireTag(21_u8));
                operators.enc_step(encoded, args.from);
                args_wire.write_str(encoded, WireStr(args.span.as_ref()));
                args_wire.write_str(encoded, WireStr(args.start_output.as_ref()));
                args_wire.write_str(encoded, WireStr(args.end_output.as_ref()));
            }
            OperatorCall::Words(args) => {
                args_wire.write_tag(encoded, WireTag(22_u8));
                operators.enc_step(encoded, args.from);
                args_wire.write_str(encoded, WireStr(args.text.as_ref()));
                args_wire.write_str(encoded, WireStr(args.word.as_ref()));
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
            | OperatorCall::Intersection(_)
            | OperatorCall::Order(_)
            | OperatorCall::OrderedDfs(_)
            | OperatorCall::OrderedMatch(_)
            | OperatorCall::Project(_)
            | OperatorCall::Rows(_)
            | OperatorCall::Select(_)
            | OperatorCall::SourceMatches(_)
            | OperatorCall::SubtreeClass(_)
            | OperatorCall::Union(_)
            | OperatorCall::Worklist(_) => {}
        }
    }
}

impl<
    W: PackWireServicePort<Instruments = I>,
    O: OperatorCodecServicePort<Instruments = I>,
    I: Instruments,
> CallArgsCodecServicePort for CallArgsCodecService<I, CallArgsWireFormat<W, O>>
{
    type Instruments = I;

    fn enc_cols(&self, encoded: &mut WireOwnedBytes, cols: &[ColumnName]) {
        let args_wire = &self.format.args_wire;
        args_wire.write_len(encoded, WireLen(cols.len()));
        for col in cols {
            args_wire.write_str(encoded, WireStr(col.as_ref()));
        }
    }

    fn dec_cols(&self, unread: &mut WireBytes<'_>) -> Result<DecodedColumns, PackDecodeFault> {
        let args_wire = &self.format.args_wire;
        let header = args_wire.read_vec_header(unread)?;
        let mut cols = Vec::with_capacity(header.prealloc.0);
        for _ in 0..header.count.0 {
            cols.push(ColumnName::from(args_wire.read_string(unread)?.0));
        }
        Ok(DecodedColumns(cols))
    }

    fn enc_output_cols(&self, encoded: &mut WireOwnedBytes, cols: &[OutputColumn]) {
        let args_wire = &self.format.args_wire;
        args_wire.write_len(encoded, WireLen(cols.len()));
        for col in cols {
            args_wire.write_str(encoded, WireStr(col.name.as_ref()));
            let side_tag = match col.side {
                Side::Left => 0_u8,
                Side::Right => 1_u8,
            };
            args_wire.write_tag(encoded, WireTag(side_tag));
            args_wire.write_str(encoded, WireStr(col.column.as_ref()));
        }
    }

    fn dec_output_cols(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<DecodedOutputColumns, PackDecodeFault> {
        let args_wire = &self.format.args_wire;
        let header = args_wire.read_vec_header(unread)?;
        let mut cols = Vec::with_capacity(header.prealloc.0);
        for _ in 0..header.count.0 {
            let name = ColumnName::from(args_wire.read_string(unread)?.0);
            let side = match args_wire.read_tag(unread)?.0 {
                0_u8 => Side::Left,
                1_u8 => Side::Right,
                _ => return Err(PackDecodeFault::InvalidPayload),
            };
            let column = ColumnName::from(args_wire.read_string(unread)?.0);
            cols.push(OutputColumn { name, side, column });
        }
        Ok(DecodedOutputColumns(cols))
    }

    fn enc_select(&self, encoded: &mut WireOwnedBytes, pool: CallPool, args: &SelectArguments) {
        let args_wire = &self.format.args_wire;
        let operators = &self.format.operators;
        let point = match pool {
            CallPool::Prepared => concat!(module_path!(), stringify!(::enc_prepared_select)),
            CallPool::Catalog => concat!(module_path!(), stringify!(::enc_catalog_select)),
        };
        self.instruments.measure(point.into(), || {
            args_wire.write_len(encoded, WireLen(args.sources.len()));
            for src in &args.sources {
                operators.enc_step(encoded, src.step);
                operators.enc_alias(encoded, &src.alias);
            }
            match &args.columns {
                SelectedColumns::All => args_wire.write_tag(encoded, WireTag(0_u8)),
                SelectedColumns::Items(items) => {
                    args_wire.write_tag(encoded, WireTag(1_u8));
                    let slice = items.as_ref();
                    args_wire.write_len(encoded, WireLen(slice.len()));
                    for item in slice {
                        args_wire.write_str(encoded, WireStr(item.name.as_ref()));
                        operators.enc_expr(encoded, &item.value);
                    }
                }
            }
            match &args.condition {
                RowCondition::Every => args_wire.write_tag(encoded, WireTag(0_u8)),
                RowCondition::Tested(expr) => {
                    args_wire.write_tag(encoded, WireTag(1_u8));
                    operators.enc_expr(encoded, expr.as_ref());
                }
            }
            match &args.probe {
                ProbeMark::Unmarked => args_wire.write_tag(encoded, WireTag(0_u8)),
                ProbeMark::Probed(src) => {
                    args_wire.write_tag(encoded, WireTag(1_u8));
                    args_wire.write_u64(
                        encoded,
                        WireU64(u64::try_from(usize::from(*src)).unwrap_or(u64::MAX)),
                    );
                }
                ProbeMark::Filtered(expr) => {
                    args_wire.write_tag(encoded, WireTag(2_u8));
                    operators.enc_expr(encoded, expr);
                }
            }
            let count_tag = match args.count {
                CountMark::Unmarked => 0_u8,
                CountMark::Counted => 1_u8,
                CountMark::Distinct => 2_u8,
            };
            args_wire.write_tag(encoded, WireTag(count_tag));
        });
    }

    fn dec_select(&self, unread: &mut WireBytes<'_>) -> Result<SelectArguments, PackDecodeFault> {
        let args_wire = &self.format.args_wire;
        let operators = &self.format.operators;
        let src_header = args_wire.read_vec_header(unread)?;
        let mut sources = Vec::with_capacity(src_header.prealloc.0);
        for _ in 0..src_header.count.0 {
            sources.push(SelectSource {
                step: operators.dec_step(unread)?,
                alias: operators.dec_alias(unread)?,
            });
        }
        let columns = match args_wire.read_tag(unread)?.0 {
            0_u8 => SelectedColumns::All,
            1_u8 => {
                let item_header = args_wire.read_vec_header(unread)?;
                let mut items = Vec::with_capacity(item_header.prealloc.0);
                for _ in 0..item_header.count.0 {
                    items.push(SelectItem {
                        name: ColumnName::from(args_wire.read_string(unread)?.0),
                        value: operators.dec_expr(unread)?,
                    });
                }
                SelectedColumns::Items(SharedItems::from(items))
            }
            _ => return Err(PackDecodeFault::InvalidPayload),
        };
        let condition = match args_wire.read_tag(unread)?.0 {
            0_u8 => RowCondition::Every,
            1_u8 => RowCondition::Tested(operators.dec_expr(unread)?.into()),
            _ => return Err(PackDecodeFault::InvalidPayload),
        };
        let probe = match args_wire.read_tag(unread)?.0 {
            0_u8 => ProbeMark::Unmarked,
            1_u8 => {
                let raw = args_wire.read_u64(unread)?.0;
                let ord = usize::try_from(raw).map_err(|_err| PackDecodeFault::InvalidDomain)?;
                ProbeMark::Probed(SourceOrdinal::from(ord))
            }
            2_u8 => ProbeMark::Filtered(Box::new(operators.dec_expr(unread)?)),
            _ => return Err(PackDecodeFault::InvalidPayload),
        };
        let count = match args_wire.read_tag(unread)?.0 {
            0_u8 => CountMark::Unmarked,
            1_u8 => CountMark::Counted,
            2_u8 => CountMark::Distinct,
            _ => return Err(PackDecodeFault::InvalidPayload),
        };
        Ok(SelectArguments {
            sources,
            columns,
            condition,
            probe,
            count,
        })
    }

    fn enc_source_matches(&self, encoded: &mut WireOwnedBytes, args: &SourceMatchesArguments) {
        let args_wire = &self.format.args_wire;
        self.format.operators.enc_step(encoded, args.from);
        args_wire.write_str(encoded, WireStr(args.span.as_ref()));
        self.enc_opt_col(encoded, &args.base_line);
        args_wire.write_str(encoded, WireStr(args.pattern.as_ref()));
        args_wire.write_str(encoded, WireStr(args.output.as_ref()));
        self.enc_opt_col(encoded, &args.line_output);
        self.enc_opt_col(encoded, &args.capture);
        self.enc_opt_col(encoded, &args.capture_output);
        self.enc_opt_col(encoded, &args.capture_text_output);
        self.enc_opt_col(encoded, &args.capture_line_output);
        args_wire.write_len(encoded, WireLen(args.capture_texts.len()));
        for cap in &args.capture_texts {
            args_wire.write_str(encoded, WireStr(cap.group.as_ref()));
            args_wire.write_str(encoded, WireStr(cap.output.as_ref()));
        }
    }

    fn dec_source_matches(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<SourceMatchesArguments, PackDecodeFault> {
        let args_wire = &self.format.args_wire;
        let from = self.format.operators.dec_step(unread)?;
        let span = ColumnName::from(args_wire.read_string(unread)?.0);
        let base_line = self.dec_opt_col(unread)?;
        let pattern = LiteralText::from(args_wire.read_string(unread)?.0);
        let output = ColumnName::from(args_wire.read_string(unread)?.0);
        let line_output = self.dec_opt_col(unread)?;
        let capture = self.dec_opt_col(unread)?;
        let capture_output = self.dec_opt_col(unread)?;
        let capture_text_output = self.dec_opt_col(unread)?;
        let capture_line_output = self.dec_opt_col(unread)?;
        let header = args_wire.read_vec_header(unread)?;
        let mut capture_texts = Vec::with_capacity(header.prealloc.0);
        for _ in 0..header.count.0 {
            capture_texts.push(CapturedText {
                group: ColumnName::from(args_wire.read_string(unread)?.0),
                output: ColumnName::from(args_wire.read_string(unread)?.0),
            });
        }
        Ok(SourceMatchesArguments {
            from,
            span,
            base_line,
            pattern,
            output,
            line_output,
            capture,
            capture_output,
            capture_text_output,
            capture_line_output,
            capture_texts,
        })
    }

    fn enc_worklist(&self, encoded: &mut WireOwnedBytes, args: &WorklistArguments) {
        let args_wire = &self.format.args_wire;
        let operators = &self.format.operators;
        operators.enc_step(encoded, args.from);
        operators.enc_step(encoded, args.edges);
        operators.enc_step(encoded, args.lattice);
        args_wire.write_str(encoded, WireStr(args.root.as_ref()));
        args_wire.write_str(encoded, WireStr(args.state.as_ref()));
        args_wire.write_str(encoded, WireStr(args.source.as_ref()));
        args_wire.write_str(encoded, WireStr(args.destination.as_ref()));
        args_wire.write_str(encoded, WireStr(args.order.as_ref()));
        args_wire.write_str(encoded, WireStr(args.before.as_ref()));
        args_wire.write_str(encoded, WireStr(args.output.as_ref()));
        args_wire.write_str(encoded, WireStr(args.after.as_ref()));
        args_wire.write_str(encoded, WireStr(args.lower.as_ref()));
        args_wire.write_str(encoded, WireStr(args.upper.as_ref()));
        self.enc_cols(encoded, &args.root_keys);
        self.enc_cols(encoded, &args.edge_keys);
        args_wire.write_len(encoded, WireLen(args.written_inputs.0.len()));
        for &step in &args.written_inputs.0 {
            operators.enc_step(encoded, step);
        }
    }

    fn dec_worklist(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<WorklistArguments, PackDecodeFault> {
        let args_wire = &self.format.args_wire;
        let operators = &self.format.operators;
        let from = operators.dec_step(unread)?;
        let edges = operators.dec_step(unread)?;
        let lattice = operators.dec_step(unread)?;
        let root = ColumnName::from(args_wire.read_string(unread)?.0);
        let state = ColumnName::from(args_wire.read_string(unread)?.0);
        let source = ColumnName::from(args_wire.read_string(unread)?.0);
        let destination = ColumnName::from(args_wire.read_string(unread)?.0);
        let order = ColumnName::from(args_wire.read_string(unread)?.0);
        let before = ColumnName::from(args_wire.read_string(unread)?.0);
        let output = ColumnName::from(args_wire.read_string(unread)?.0);
        let after = ColumnName::from(args_wire.read_string(unread)?.0);
        let lower = ColumnName::from(args_wire.read_string(unread)?.0);
        let upper = ColumnName::from(args_wire.read_string(unread)?.0);
        let root_keys = self.dec_cols(unread)?.0;
        let edge_keys = self.dec_cols(unread)?.0;
        let header = args_wire.read_vec_header(unread)?;
        let mut written = Vec::with_capacity(header.prealloc.0);
        for _ in 0..header.count.0 {
            written.push(operators.dec_step(unread)?);
        }
        Ok(WorklistArguments {
            from,
            edges,
            lattice,
            root,
            state,
            source,
            destination,
            order,
            before,
            output,
            after,
            lower,
            upper,
            root_keys,
            edge_keys,
            written_inputs: StepInputs(written),
        })
    }

    fn enc_subtree_class(&self, encoded: &mut WireOwnedBytes, args: &SubtreeClassArguments) {
        let args_wire = &self.format.args_wire;
        let operators = &self.format.operators;
        operators.enc_step(encoded, args.from);
        operators.enc_step(encoded, args.relation);
        operators.enc_step(encoded, args.labels);
        operators.enc_step(encoded, args.leaves);
        self.enc_cols(encoded, &args.label);
        self.enc_cols(encoded, &args.leaf_label);
        self.enc_cols(encoded, &args.step);
        args_wire.write_str(encoded, WireStr(args.output.as_ref()));
        args_wire.write_str(encoded, WireStr(args.id.as_ref()));
        args_wire.write_str(encoded, WireStr(args.parent.as_ref()));
        args_wire.write_str(encoded, WireStr(args.child.as_ref()));
    }

    fn dec_subtree_class(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<SubtreeClassArguments, PackDecodeFault> {
        let args_wire = &self.format.args_wire;
        let operators = &self.format.operators;
        Ok(SubtreeClassArguments {
            from: operators.dec_step(unread)?,
            relation: operators.dec_step(unread)?,
            labels: operators.dec_step(unread)?,
            leaves: operators.dec_step(unread)?,
            label: self.dec_cols(unread)?.0,
            leaf_label: self.dec_cols(unread)?.0,
            step: self.dec_cols(unread)?.0,
            output: ColumnName::from(args_wire.read_string(unread)?.0),
            id: ColumnName::from(args_wire.read_string(unread)?.0),
            parent: ColumnName::from(args_wire.read_string(unread)?.0),
            child: ColumnName::from(args_wire.read_string(unread)?.0),
        })
    }

    fn enc_as_of(&self, encoded: &mut WireOwnedBytes, args: &AsOfArguments) {
        let args_wire = &self.format.args_wire;
        let operators = &self.format.operators;
        operators.enc_step(encoded, args.left);
        operators.enc_step(encoded, args.right);
        self.enc_cols(encoded, &args.left_on);
        self.enc_cols(encoded, &args.right_on);
        args_wire.write_str(encoded, WireStr(args.left_order.as_ref()));
        args_wire.write_str(encoded, WireStr(args.right_order.as_ref()));
        let bound_tag = match args.bound {
            AsOfBound::AtOrBefore => 0_u8,
            AsOfBound::Before => 1_u8,
            AsOfBound::AtOrAfter => 2_u8,
            AsOfBound::After => 3_u8,
        };
        args_wire.write_tag(encoded, WireTag(bound_tag));
        self.enc_output_cols(encoded, &args.output);
    }

    fn dec_as_of(&self, unread: &mut WireBytes<'_>) -> Result<AsOfArguments, PackDecodeFault> {
        let args_wire = &self.format.args_wire;
        let operators = &self.format.operators;
        Ok(AsOfArguments {
            left: operators.dec_step(unread)?,
            right: operators.dec_step(unread)?,
            left_on: self.dec_cols(unread)?.0,
            right_on: self.dec_cols(unread)?.0,
            left_order: ColumnName::from(args_wire.read_string(unread)?.0),
            right_order: ColumnName::from(args_wire.read_string(unread)?.0),
            bound: match args_wire.read_tag(unread)?.0 {
                0_u8 => AsOfBound::AtOrBefore,
                1_u8 => AsOfBound::Before,
                2_u8 => AsOfBound::AtOrAfter,
                3_u8 => AsOfBound::After,
                _ => return Err(PackDecodeFault::InvalidPayload),
            },
            output: self.dec_output_cols(unread)?.0,
        })
    }

    fn enc_ordered_dfs(&self, encoded: &mut WireOwnedBytes, args: &OrderedDfsArguments) {
        let args_wire = &self.format.args_wire;
        let operators = &self.format.operators;
        operators.enc_step(encoded, args.from);
        args_wire.write_str(encoded, WireStr(args.root.as_ref()));
        operators.enc_step(encoded, args.edges);
        args_wire.write_str(encoded, WireStr(args.source.as_ref()));
        args_wire.write_str(encoded, WireStr(args.destination.as_ref()));
        args_wire.write_str(encoded, WireStr(args.order.as_ref()));
        args_wire.write_str(encoded, WireStr(args.edge.as_ref()));
        self.enc_cols(encoded, &args.keys);
        args_wire.write_str(encoded, WireStr(args.output.as_ref()));
    }

    fn dec_ordered_dfs(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<OrderedDfsArguments, PackDecodeFault> {
        let args_wire = &self.format.args_wire;
        let operators = &self.format.operators;
        Ok(OrderedDfsArguments {
            from: operators.dec_step(unread)?,
            root: ColumnName::from(args_wire.read_string(unread)?.0),
            edges: operators.dec_step(unread)?,
            source: ColumnName::from(args_wire.read_string(unread)?.0),
            destination: ColumnName::from(args_wire.read_string(unread)?.0),
            order: ColumnName::from(args_wire.read_string(unread)?.0),
            edge: ColumnName::from(args_wire.read_string(unread)?.0),
            keys: self.dec_cols(unread)?.0,
            output: ColumnName::from(args_wire.read_string(unread)?.0),
        })
    }

    fn enc_group_count(&self, encoded: &mut WireOwnedBytes, args: &GroupCountArguments) {
        let args_wire = &self.format.args_wire;
        self.format.operators.enc_step(encoded, args.from);
        self.enc_cols(encoded, &args.keys);
        args_wire.write_str(encoded, WireStr(args.count.as_ref()));
        match &args.distinct {
            CountedRows::Every => args_wire.write_tag(encoded, WireTag(0_u8)),
            CountedRows::Distinct(col) => {
                args_wire.write_tag(encoded, WireTag(1_u8));
                args_wire.write_str(encoded, WireStr(col.as_ref()));
            }
        }
    }

    fn dec_group_count(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<GroupCountArguments, PackDecodeFault> {
        let args_wire = &self.format.args_wire;
        Ok(GroupCountArguments {
            from: self.format.operators.dec_step(unread)?,
            keys: self.dec_cols(unread)?.0,
            count: ColumnName::from(args_wire.read_string(unread)?.0),
            distinct: match args_wire.read_tag(unread)?.0 {
                0_u8 => CountedRows::Every,
                1_u8 => CountedRows::Distinct(ColumnName::from(args_wire.read_string(unread)?.0)),
                _ => return Err(PackDecodeFault::InvalidPayload),
            },
        })
    }

    fn enc_misc_call(&self, encoded: &mut WireOwnedBytes, call: &OperatorCall) {
        let args_wire = &self.format.args_wire;
        let operators = &self.format.operators;
        match call {
            OperatorCall::GroupDigest(args) => {
                args_wire.write_tag(encoded, WireTag(12_u8));
                operators.enc_step(encoded, args.from);
                self.enc_cols(encoded, &args.keys);
                args_wire.write_str(encoded, WireStr(args.distinct.as_ref()));
                args_wire.write_str(encoded, WireStr(args.digest.as_ref()));
                args_wire.write_str(encoded, WireStr(args.count.as_ref()));
            }
            OperatorCall::GroupMax(args) => {
                args_wire.write_tag(encoded, WireTag(13_u8));
                operators.enc_step(encoded, args.from);
                self.enc_cols(encoded, &args.keys);
                args_wire.write_str(encoded, WireStr(args.order.as_ref()));
            }
            OperatorCall::GroupMin(args) => {
                args_wire.write_tag(encoded, WireTag(14_u8));
                operators.enc_step(encoded, args.from);
                self.enc_cols(encoded, &args.keys);
                args_wire.write_str(encoded, WireStr(args.order.as_ref()));
            }
            OperatorCall::GroupOrdinal(args) => {
                args_wire.write_tag(encoded, WireTag(15_u8));
                operators.enc_step(encoded, args.from);
                self.enc_cols(encoded, &args.keys);
                args_wire.write_str(encoded, WireStr(args.order.as_ref()));
                args_wire.write_str(encoded, WireStr(args.output.as_ref()));
            }
            OperatorCall::Prefixes(_)
            | OperatorCall::Rank(_)
            | OperatorCall::RenderSyntax(_)
            | OperatorCall::Replace(_)
            | OperatorCall::SpanBetween(_)
            | OperatorCall::SpanBounds(_)
            | OperatorCall::Words(_) => self.enc_text_span_call(encoded, call),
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
            | OperatorCall::Intersection(_)
            | OperatorCall::Order(_)
            | OperatorCall::OrderedDfs(_)
            | OperatorCall::OrderedMatch(_)
            | OperatorCall::Project(_)
            | OperatorCall::Rows(_)
            | OperatorCall::Select(_)
            | OperatorCall::SourceMatches(_)
            | OperatorCall::SubtreeClass(_)
            | OperatorCall::Union(_)
            | OperatorCall::Worklist(_) => {}
        }
    }

    fn dec_misc_call(
        &self,
        tag: WireTag,
        unread: &mut WireBytes<'_>,
    ) -> Result<OperatorCall, PackDecodeFault> {
        let args_wire = &self.format.args_wire;
        let operators = &self.format.operators;
        match tag.0 {
            12_u8 => Ok(OperatorCall::GroupDigest(GroupDigestArguments {
                from: operators.dec_step(unread)?,
                keys: self.dec_cols(unread)?.0,
                distinct: ColumnName::from(args_wire.read_string(unread)?.0),
                digest: ColumnName::from(args_wire.read_string(unread)?.0),
                count: ColumnName::from(args_wire.read_string(unread)?.0),
            })),
            13_u8 => Ok(OperatorCall::GroupMax(GroupOrderArguments {
                from: operators.dec_step(unread)?,
                keys: self.dec_cols(unread)?.0,
                order: ColumnName::from(args_wire.read_string(unread)?.0),
            })),
            14_u8 => Ok(OperatorCall::GroupMin(GroupOrderArguments {
                from: operators.dec_step(unread)?,
                keys: self.dec_cols(unread)?.0,
                order: ColumnName::from(args_wire.read_string(unread)?.0),
            })),
            15_u8 => Ok(OperatorCall::GroupOrdinal(GroupOrdinalArguments {
                from: operators.dec_step(unread)?,
                keys: self.dec_cols(unread)?.0,
                order: ColumnName::from(args_wire.read_string(unread)?.0),
                output: ColumnName::from(args_wire.read_string(unread)?.0),
            })),
            16_u8 => Ok(OperatorCall::Prefixes(PrefixesArguments {
                from: operators.dec_step(unread)?,
                text: ColumnName::from(args_wire.read_string(unread)?.0),
                separator: LiteralText::from(args_wire.read_string(unread)?.0),
                output: ColumnName::from(args_wire.read_string(unread)?.0),
            })),
            17_u8 => Ok(OperatorCall::Rank(RankArguments {
                from: operators.dec_step(unread)?,
                column: ColumnName::from(args_wire.read_string(unread)?.0),
                sets: operators.dec_constant(unread)?,
                output: ColumnName::from(args_wire.read_string(unread)?.0),
            })),
            18_u8 => Ok(OperatorCall::RenderSyntax(RenderSyntaxArguments {
                from: operators.dec_step(unread)?,
                node: ColumnName::from(args_wire.read_string(unread)?.0),
                context: LiteralText::from(args_wire.read_string(unread)?.0),
                output: ColumnName::from(args_wire.read_string(unread)?.0),
            })),
            19_u8 => Ok(OperatorCall::Replace(ReplaceArguments {
                from: operators.dec_step(unread)?,
                text: ColumnName::from(args_wire.read_string(unread)?.0),
                pattern: LiteralText::from(args_wire.read_string(unread)?.0),
                replacement: LiteralText::from(args_wire.read_string(unread)?.0),
                output: ColumnName::from(args_wire.read_string(unread)?.0),
            })),
            20_u8 => Ok(OperatorCall::SpanBetween(SpanBetweenArguments {
                from: operators.dec_step(unread)?,
                start: ColumnName::from(args_wire.read_string(unread)?.0),
                end: ColumnName::from(args_wire.read_string(unread)?.0),
                output: ColumnName::from(args_wire.read_string(unread)?.0),
            })),
            21_u8 => Ok(OperatorCall::SpanBounds(SpanBoundsArguments {
                from: operators.dec_step(unread)?,
                span: ColumnName::from(args_wire.read_string(unread)?.0),
                start_output: ColumnName::from(args_wire.read_string(unread)?.0),
                end_output: ColumnName::from(args_wire.read_string(unread)?.0),
            })),
            22_u8 => Ok(OperatorCall::Words(WordsArguments {
                from: operators.dec_step(unread)?,
                text: ColumnName::from(args_wire.read_string(unread)?.0),
                word: ColumnName::from(args_wire.read_string(unread)?.0),
            })),
            _ => Err(PackDecodeFault::InvalidPayload),
        }
    }
}
