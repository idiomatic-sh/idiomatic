//! Direct binary wire encoding and decoding for `OperatorCall` argument structs.

use super::super::super::types::CallPool;
use super::super::super::types::CodecPrimitives;
use super::super::super::types::PackDecodeFault;
use super::super::pack_wire::types::{WireReader, WireStr, WireTag, WireU64, WireWriter};
use ryo_operators::{
    AsOfArguments, AsOfBound, CapturedText, CountMark, CountedRows, GroupCountArguments,
    GroupDigestArguments, GroupOrderArguments, GroupOrdinalArguments, LiteralText, OperatorCall,
    OptionalColumn, OrderedDfsArguments, OutputColumn, PrefixesArguments, ProbeMark, RankArguments,
    RenderSyntaxArguments, ReplaceArguments, RowCondition, SelectArguments, SelectItem,
    SelectSource, SelectedColumns, SharedItems, Side, SourceMatchesArguments, SourceOrdinal,
    SpanBetweenArguments, SpanBoundsArguments, StepInputs, SubtreeClassArguments, WordsArguments,
    WorklistArguments,
};
use ryo_table::ColumnName;

use super::super::operator_codec::service::OperatorCodec;
use super::super::pack_wire::service::PackWire;

/// Checked codecs for the larger boxed [`ryo_operators::OperatorCall`] argument structs.
pub(in crate::outbound::load) trait CallArgsCodec: Send + Sync {
    /// Recorder selected by the load factory.
    type Instruments: instrumentation::Instruments;
    /// Write a slice of [`ColumnName`]s.
    fn enc_cols(&self, writer: &mut WireWriter, cols: &[ColumnName]);
    /// Read a vector of [`ColumnName`]s.
    fn dec_cols(&self, reader: &mut WireReader<'_>) -> Result<Vec<ColumnName>, PackDecodeFault>;
    /// Write a slice of [`OutputColumn`]s.
    fn enc_output_cols(&self, writer: &mut WireWriter, cols: &[OutputColumn]);
    /// Read a vector of [`OutputColumn`]s.
    fn dec_output_cols(
        &self,
        reader: &mut WireReader<'_>,
    ) -> Result<Vec<OutputColumn>, PackDecodeFault>;
    /// Encodes select arguments for either persisted pool.
    fn enc_select(&self, writer: &mut WireWriter, pool: CallPool, args: &SelectArguments);
    /// Read [`SelectArguments`].
    fn dec_select(&self, reader: &mut WireReader<'_>) -> Result<SelectArguments, PackDecodeFault>;
    /// Write [`SourceMatchesArguments`].
    fn enc_source_matches(&self, writer: &mut WireWriter, args: &SourceMatchesArguments);
    /// Read [`SourceMatchesArguments`].
    fn dec_source_matches(
        &self,
        reader: &mut WireReader<'_>,
    ) -> Result<SourceMatchesArguments, PackDecodeFault>;
    /// Write [`WorklistArguments`].
    fn enc_worklist(&self, writer: &mut WireWriter, args: &WorklistArguments);
    /// Read [`WorklistArguments`].
    fn dec_worklist(
        &self,
        reader: &mut WireReader<'_>,
    ) -> Result<WorklistArguments, PackDecodeFault>;
    /// Write [`SubtreeClassArguments`].
    fn enc_subtree_class(&self, writer: &mut WireWriter, args: &SubtreeClassArguments);
    /// Read [`SubtreeClassArguments`].
    fn dec_subtree_class(
        &self,
        reader: &mut WireReader<'_>,
    ) -> Result<SubtreeClassArguments, PackDecodeFault>;
    /// Write [`AsOfArguments`].
    fn enc_as_of(&self, writer: &mut WireWriter, args: &AsOfArguments);
    /// Read [`AsOfArguments`].
    fn dec_as_of(&self, reader: &mut WireReader<'_>) -> Result<AsOfArguments, PackDecodeFault>;
    /// Write [`OrderedDfsArguments`].
    fn enc_ordered_dfs(&self, writer: &mut WireWriter, args: &OrderedDfsArguments);
    /// Read [`OrderedDfsArguments`].
    fn dec_ordered_dfs(
        &self,
        reader: &mut WireReader<'_>,
    ) -> Result<OrderedDfsArguments, PackDecodeFault>;
    /// Write [`GroupCountArguments`].
    fn enc_group_count(&self, writer: &mut WireWriter, args: &GroupCountArguments);
    /// Read [`GroupCountArguments`].
    fn dec_group_count(
        &self,
        reader: &mut WireReader<'_>,
    ) -> Result<GroupCountArguments, PackDecodeFault>;
    /// Write group, text, and span [`OperatorCall`] variants (tags `12..=22`).
    fn enc_misc_call(&self, writer: &mut WireWriter, call: &OperatorCall);
    /// Read group, text, and span [`OperatorCall`] variants given leading tag `12..=22`.
    fn dec_misc_call(
        &self,
        tag: WireTag,
        reader: &mut WireReader<'_>,
    ) -> Result<OperatorCall, PackDecodeFault>;
}

/// [`CallArgsCodec`] implementation bound to the load recorder and pack format.
#[derive(Debug, Clone)]
pub(in crate::outbound::load) struct CallArgsCodecService<W, O, I> {
    /// Shared wire and operator format.
    primitives: CodecPrimitives<W, O>,
    /// Recorder supplied by the load factory.
    instruments: I,
}

impl<
    W: PackWire<Instruments = I>,
    O: OperatorCodec<Instruments = I>,
    I: instrumentation::Instruments,
> CallArgsCodecService<W, O, I>
{
    /// Bind the dependencies once for all groups.
    pub(in crate::outbound::load) const fn new(
        primitives: CodecPrimitives<W, O>,
        instruments: I,
    ) -> Self {
        Self {
            primitives,
            instruments,
        }
    }

    /// Write an [`OptionalColumn`].
    fn enc_opt_col(&self, writer: &mut WireWriter, col: &OptionalColumn) {
        match col {
            OptionalColumn::Unwritten => self.primitives.wire.write_tag(writer, WireTag(0_u8)),
            OptionalColumn::Written(name) => {
                self.primitives.wire.write_tag(writer, WireTag(1_u8));
                self.primitives
                    .wire
                    .write_str(writer, WireStr(name.as_ref()));
            }
        }
    }

    /// Read an [`OptionalColumn`].
    fn dec_opt_col(&self, reader: &mut WireReader<'_>) -> Result<OptionalColumn, PackDecodeFault> {
        match self.primitives.wire.read_tag(reader)?.0 {
            0_u8 => Ok(OptionalColumn::Unwritten),
            1_u8 => Ok(OptionalColumn::Written(ColumnName::from(
                self.primitives.wire.read_string(reader)?.0,
            ))),
            _ => Err(PackDecodeFault::InvalidPayload),
        }
    }

    /// Write text, rank, and span [`OperatorCall`] variants (tags `16..=22`).
    fn enc_text_span_call(&self, writer: &mut WireWriter, call: &OperatorCall) {
        let operators = &self.primitives.operators;
        let wire = &self.primitives.wire;
        match call {
            OperatorCall::Prefixes(args) => {
                wire.write_tag(writer, WireTag(16_u8));
                operators.enc_step(writer, args.from);
                wire.write_str(writer, WireStr(args.text.as_ref()));
                wire.write_str(writer, WireStr(args.separator.as_ref()));
                wire.write_str(writer, WireStr(args.output.as_ref()));
            }
            OperatorCall::Rank(args) => {
                wire.write_tag(writer, WireTag(17_u8));
                operators.enc_step(writer, args.from);
                wire.write_str(writer, WireStr(args.column.as_ref()));
                operators.enc_constant(writer, &args.sets);
                wire.write_str(writer, WireStr(args.output.as_ref()));
            }
            OperatorCall::RenderSyntax(args) => {
                wire.write_tag(writer, WireTag(18_u8));
                operators.enc_step(writer, args.from);
                wire.write_str(writer, WireStr(args.node.as_ref()));
                wire.write_str(writer, WireStr(args.context.as_ref()));
                wire.write_str(writer, WireStr(args.output.as_ref()));
            }
            OperatorCall::Replace(args) => {
                wire.write_tag(writer, WireTag(19_u8));
                operators.enc_step(writer, args.from);
                wire.write_str(writer, WireStr(args.text.as_ref()));
                wire.write_str(writer, WireStr(args.pattern.as_ref()));
                wire.write_str(writer, WireStr(args.replacement.as_ref()));
                wire.write_str(writer, WireStr(args.output.as_ref()));
            }
            OperatorCall::SpanBetween(args) => {
                wire.write_tag(writer, WireTag(20_u8));
                operators.enc_step(writer, args.from);
                wire.write_str(writer, WireStr(args.start.as_ref()));
                wire.write_str(writer, WireStr(args.end.as_ref()));
                wire.write_str(writer, WireStr(args.output.as_ref()));
            }
            OperatorCall::SpanBounds(args) => {
                wire.write_tag(writer, WireTag(21_u8));
                operators.enc_step(writer, args.from);
                wire.write_str(writer, WireStr(args.span.as_ref()));
                wire.write_str(writer, WireStr(args.start_output.as_ref()));
                wire.write_str(writer, WireStr(args.end_output.as_ref()));
            }
            OperatorCall::Words(args) => {
                wire.write_tag(writer, WireTag(22_u8));
                operators.enc_step(writer, args.from);
                wire.write_str(writer, WireStr(args.text.as_ref()));
                wire.write_str(writer, WireStr(args.word.as_ref()));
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
    W: PackWire<Instruments = I>,
    O: OperatorCodec<Instruments = I>,
    I: instrumentation::Instruments,
> CallArgsCodec for CallArgsCodecService<W, O, I>
{
    type Instruments = I;

    fn enc_cols(&self, writer: &mut WireWriter, cols: &[ColumnName]) {
        self.primitives.wire.write_slice(writer, cols, |buf, col| {
            self.primitives.wire.write_str(buf, WireStr(col.as_ref()));
        });
    }

    fn dec_cols(&self, reader: &mut WireReader<'_>) -> Result<Vec<ColumnName>, PackDecodeFault> {
        self.primitives.wire.read_vec(reader, |cur| {
            Ok(ColumnName::from(self.primitives.wire.read_string(cur)?.0))
        })
    }

    fn enc_output_cols(&self, writer: &mut WireWriter, cols: &[OutputColumn]) {
        let wire = &self.primitives.wire;
        wire.write_slice(writer, cols, |buf, col| {
            wire.write_str(buf, WireStr(col.name.as_ref()));
            let side_tag = match col.side {
                Side::Left => 0_u8,
                Side::Right => 1_u8,
            };
            wire.write_tag(buf, WireTag(side_tag));
            wire.write_str(buf, WireStr(col.column.as_ref()));
        });
    }

    fn dec_output_cols(
        &self,
        reader: &mut WireReader<'_>,
    ) -> Result<Vec<OutputColumn>, PackDecodeFault> {
        let wire = &self.primitives.wire;
        wire.read_vec(reader, |cur| {
            let name = ColumnName::from(wire.read_string(cur)?.0);
            let side = match wire.read_tag(cur)?.0 {
                0_u8 => Side::Left,
                1_u8 => Side::Right,
                _ => return Err(PackDecodeFault::InvalidPayload),
            };
            let column = ColumnName::from(wire.read_string(cur)?.0);
            Ok(OutputColumn { name, side, column })
        })
    }

    fn enc_select(&self, writer: &mut WireWriter, pool: CallPool, args: &SelectArguments) {
        let operators = &self.primitives.operators;
        let wire = &self.primitives.wire;
        let point = match pool {
            CallPool::Prepared => concat!(module_path!(), stringify!(::enc_prepared_select)),
            CallPool::Catalog => concat!(module_path!(), stringify!(::enc_catalog_select)),
        };
        self.instruments.measure(point.into(), || {
            wire.write_slice(writer, &args.sources, |buf, src| {
                operators.enc_step(buf, src.step);
                operators.enc_alias(buf, &src.alias);
            });
            match &args.columns {
                SelectedColumns::All => wire.write_tag(writer, WireTag(0_u8)),
                SelectedColumns::Items(items) => {
                    wire.write_tag(writer, WireTag(1_u8));
                    let slice = ryo_operators::operator_catalog::service::items(items);
                    wire.write_slice(writer, slice, |buf, item| {
                        wire.write_str(buf, WireStr(item.name.as_ref()));
                        operators.enc_expr(buf, &item.value);
                    });
                }
            }
            match &args.condition {
                RowCondition::Every => wire.write_tag(writer, WireTag(0_u8)),
                RowCondition::Tested(expr) => {
                    wire.write_tag(writer, WireTag(1_u8));
                    operators.enc_expr(writer, ryo_operators::compare::service::expression(expr));
                }
            }
            match &args.probe {
                ProbeMark::Unmarked => wire.write_tag(writer, WireTag(0_u8)),
                ProbeMark::Probed(src) => {
                    wire.write_tag(writer, WireTag(1_u8));
                    wire.write_u64(
                        writer,
                        WireU64(u64::try_from(usize::from(*src)).unwrap_or(u64::MAX)),
                    );
                }
                ProbeMark::Filtered(expr) => {
                    wire.write_tag(writer, WireTag(2_u8));
                    operators.enc_expr(writer, expr);
                }
            }
            let count_tag = match args.count {
                CountMark::Unmarked => 0_u8,
                CountMark::Counted => 1_u8,
            };
            wire.write_tag(writer, WireTag(count_tag));
        });
    }

    fn dec_select(&self, reader: &mut WireReader<'_>) -> Result<SelectArguments, PackDecodeFault> {
        let operators = &self.primitives.operators;
        let wire = &self.primitives.wire;
        let sources = wire.read_vec(reader, |cur| {
            Ok(SelectSource {
                step: operators.dec_step(cur)?,
                alias: operators.dec_alias(cur)?,
            })
        })?;
        let columns = match wire.read_tag(reader)?.0 {
            0_u8 => SelectedColumns::All,
            1_u8 => {
                let items = wire.read_vec(reader, |cur| {
                    Ok(SelectItem {
                        name: ColumnName::from(wire.read_string(cur)?.0),
                        value: operators.dec_expr(cur)?,
                    })
                })?;
                SelectedColumns::Items(SharedItems::from(items))
            }
            _ => return Err(PackDecodeFault::InvalidPayload),
        };
        let condition = match wire.read_tag(reader)?.0 {
            0_u8 => RowCondition::Every,
            1_u8 => RowCondition::Tested(operators.dec_expr(reader)?.into()),
            _ => return Err(PackDecodeFault::InvalidPayload),
        };
        let probe = match wire.read_tag(reader)?.0 {
            0_u8 => ProbeMark::Unmarked,
            1_u8 => {
                let raw = wire.read_u64(reader)?.0;
                let ord = usize::try_from(raw).map_err(|_err| PackDecodeFault::InvalidDomain)?;
                ProbeMark::Probed(SourceOrdinal::from(ord))
            }
            2_u8 => ProbeMark::Filtered(Box::new(operators.dec_expr(reader)?)),
            _ => return Err(PackDecodeFault::InvalidPayload),
        };
        let count = match wire.read_tag(reader)?.0 {
            0_u8 => CountMark::Unmarked,
            1_u8 => CountMark::Counted,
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

    fn enc_source_matches(&self, writer: &mut WireWriter, args: &SourceMatchesArguments) {
        let wire = &self.primitives.wire;
        self.primitives.operators.enc_step(writer, args.from);
        wire.write_str(writer, WireStr(args.span.as_ref()));
        self.enc_opt_col(writer, &args.base_line);
        wire.write_str(writer, WireStr(args.pattern.as_ref()));
        wire.write_str(writer, WireStr(args.output.as_ref()));
        self.enc_opt_col(writer, &args.line_output);
        self.enc_opt_col(writer, &args.capture);
        self.enc_opt_col(writer, &args.capture_output);
        self.enc_opt_col(writer, &args.capture_text_output);
        self.enc_opt_col(writer, &args.capture_line_output);
        wire.write_slice(writer, &args.capture_texts, |buf, cap| {
            wire.write_str(buf, WireStr(cap.group.as_ref()));
            wire.write_str(buf, WireStr(cap.output.as_ref()));
        });
    }

    fn dec_source_matches(
        &self,
        reader: &mut WireReader<'_>,
    ) -> Result<SourceMatchesArguments, PackDecodeFault> {
        let wire = &self.primitives.wire;
        Ok(SourceMatchesArguments {
            from: self.primitives.operators.dec_step(reader)?,
            span: ColumnName::from(wire.read_string(reader)?.0),
            base_line: self.dec_opt_col(reader)?,
            pattern: LiteralText::from(wire.read_string(reader)?.0),
            output: ColumnName::from(wire.read_string(reader)?.0),
            line_output: self.dec_opt_col(reader)?,
            capture: self.dec_opt_col(reader)?,
            capture_output: self.dec_opt_col(reader)?,
            capture_text_output: self.dec_opt_col(reader)?,
            capture_line_output: self.dec_opt_col(reader)?,
            capture_texts: wire.read_vec(reader, |cur| {
                Ok(CapturedText {
                    group: ColumnName::from(wire.read_string(cur)?.0),
                    output: ColumnName::from(wire.read_string(cur)?.0),
                })
            })?,
        })
    }

    fn enc_worklist(&self, writer: &mut WireWriter, args: &WorklistArguments) {
        let operators = &self.primitives.operators;
        let wire = &self.primitives.wire;
        operators.enc_step(writer, args.from);
        operators.enc_step(writer, args.edges);
        operators.enc_step(writer, args.lattice);
        wire.write_str(writer, WireStr(args.root.as_ref()));
        wire.write_str(writer, WireStr(args.state.as_ref()));
        wire.write_str(writer, WireStr(args.source.as_ref()));
        wire.write_str(writer, WireStr(args.destination.as_ref()));
        wire.write_str(writer, WireStr(args.order.as_ref()));
        wire.write_str(writer, WireStr(args.before.as_ref()));
        wire.write_str(writer, WireStr(args.output.as_ref()));
        wire.write_str(writer, WireStr(args.after.as_ref()));
        wire.write_str(writer, WireStr(args.lower.as_ref()));
        wire.write_str(writer, WireStr(args.upper.as_ref()));
        self.enc_cols(writer, &args.root_keys);
        self.enc_cols(writer, &args.edge_keys);
        wire.write_slice(writer, &args.written_inputs.0, |buf, &step| {
            operators.enc_step(buf, step);
        });
    }

    fn dec_worklist(
        &self,
        reader: &mut WireReader<'_>,
    ) -> Result<WorklistArguments, PackDecodeFault> {
        let operators = &self.primitives.operators;
        let wire = &self.primitives.wire;
        Ok(WorklistArguments {
            from: operators.dec_step(reader)?,
            edges: operators.dec_step(reader)?,
            lattice: operators.dec_step(reader)?,
            root: ColumnName::from(wire.read_string(reader)?.0),
            state: ColumnName::from(wire.read_string(reader)?.0),
            source: ColumnName::from(wire.read_string(reader)?.0),
            destination: ColumnName::from(wire.read_string(reader)?.0),
            order: ColumnName::from(wire.read_string(reader)?.0),
            before: ColumnName::from(wire.read_string(reader)?.0),
            output: ColumnName::from(wire.read_string(reader)?.0),
            after: ColumnName::from(wire.read_string(reader)?.0),
            lower: ColumnName::from(wire.read_string(reader)?.0),
            upper: ColumnName::from(wire.read_string(reader)?.0),
            root_keys: self.dec_cols(reader)?,
            edge_keys: self.dec_cols(reader)?,
            written_inputs: StepInputs(wire.read_vec(reader, |cur| operators.dec_step(cur))?),
        })
    }

    fn enc_subtree_class(&self, writer: &mut WireWriter, args: &SubtreeClassArguments) {
        let operators = &self.primitives.operators;
        let wire = &self.primitives.wire;
        operators.enc_step(writer, args.from);
        operators.enc_step(writer, args.relation);
        operators.enc_step(writer, args.labels);
        operators.enc_step(writer, args.leaves);
        self.enc_cols(writer, &args.label);
        self.enc_cols(writer, &args.leaf_label);
        self.enc_cols(writer, &args.step);
        wire.write_str(writer, WireStr(args.output.as_ref()));
        wire.write_str(writer, WireStr(args.id.as_ref()));
        wire.write_str(writer, WireStr(args.parent.as_ref()));
        wire.write_str(writer, WireStr(args.child.as_ref()));
    }

    fn dec_subtree_class(
        &self,
        reader: &mut WireReader<'_>,
    ) -> Result<SubtreeClassArguments, PackDecodeFault> {
        let operators = &self.primitives.operators;
        let wire = &self.primitives.wire;
        Ok(SubtreeClassArguments {
            from: operators.dec_step(reader)?,
            relation: operators.dec_step(reader)?,
            labels: operators.dec_step(reader)?,
            leaves: operators.dec_step(reader)?,
            label: self.dec_cols(reader)?,
            leaf_label: self.dec_cols(reader)?,
            step: self.dec_cols(reader)?,
            output: ColumnName::from(wire.read_string(reader)?.0),
            id: ColumnName::from(wire.read_string(reader)?.0),
            parent: ColumnName::from(wire.read_string(reader)?.0),
            child: ColumnName::from(wire.read_string(reader)?.0),
        })
    }

    fn enc_as_of(&self, writer: &mut WireWriter, args: &AsOfArguments) {
        self.primitives.operators.enc_step(writer, args.left);
        self.primitives.operators.enc_step(writer, args.right);
        self.enc_cols(writer, &args.left_on);
        self.enc_cols(writer, &args.right_on);
        self.primitives
            .wire
            .write_str(writer, WireStr(args.left_order.as_ref()));
        self.primitives
            .wire
            .write_str(writer, WireStr(args.right_order.as_ref()));
        let bound_tag = match args.bound {
            AsOfBound::AtOrBefore => 0_u8,
            AsOfBound::Before => 1_u8,
            AsOfBound::AtOrAfter => 2_u8,
            AsOfBound::After => 3_u8,
        };
        self.primitives.wire.write_tag(writer, WireTag(bound_tag));
        self.enc_output_cols(writer, &args.output);
    }

    fn dec_as_of(&self, reader: &mut WireReader<'_>) -> Result<AsOfArguments, PackDecodeFault> {
        Ok(AsOfArguments {
            left: self.primitives.operators.dec_step(reader)?,
            right: self.primitives.operators.dec_step(reader)?,
            left_on: self.dec_cols(reader)?,
            right_on: self.dec_cols(reader)?,
            left_order: ColumnName::from(self.primitives.wire.read_string(reader)?.0),
            right_order: ColumnName::from(self.primitives.wire.read_string(reader)?.0),
            bound: match self.primitives.wire.read_tag(reader)?.0 {
                0_u8 => AsOfBound::AtOrBefore,
                1_u8 => AsOfBound::Before,
                2_u8 => AsOfBound::AtOrAfter,
                3_u8 => AsOfBound::After,
                _ => return Err(PackDecodeFault::InvalidPayload),
            },
            output: self.dec_output_cols(reader)?,
        })
    }

    fn enc_ordered_dfs(&self, writer: &mut WireWriter, args: &OrderedDfsArguments) {
        let wire = &self.primitives.wire;
        self.primitives.operators.enc_step(writer, args.from);
        wire.write_str(writer, WireStr(args.root.as_ref()));
        self.primitives.operators.enc_step(writer, args.edges);
        wire.write_str(writer, WireStr(args.source.as_ref()));
        wire.write_str(writer, WireStr(args.destination.as_ref()));
        wire.write_str(writer, WireStr(args.order.as_ref()));
        wire.write_str(writer, WireStr(args.edge.as_ref()));
        self.enc_cols(writer, &args.keys);
        wire.write_str(writer, WireStr(args.output.as_ref()));
    }

    fn dec_ordered_dfs(
        &self,
        reader: &mut WireReader<'_>,
    ) -> Result<OrderedDfsArguments, PackDecodeFault> {
        let wire = &self.primitives.wire;
        Ok(OrderedDfsArguments {
            from: self.primitives.operators.dec_step(reader)?,
            root: ColumnName::from(wire.read_string(reader)?.0),
            edges: self.primitives.operators.dec_step(reader)?,
            source: ColumnName::from(wire.read_string(reader)?.0),
            destination: ColumnName::from(wire.read_string(reader)?.0),
            order: ColumnName::from(wire.read_string(reader)?.0),
            edge: ColumnName::from(wire.read_string(reader)?.0),
            keys: self.dec_cols(reader)?,
            output: ColumnName::from(wire.read_string(reader)?.0),
        })
    }

    fn enc_group_count(&self, writer: &mut WireWriter, args: &GroupCountArguments) {
        let wire = &self.primitives.wire;
        self.primitives.operators.enc_step(writer, args.from);
        self.enc_cols(writer, &args.keys);
        wire.write_str(writer, WireStr(args.count.as_ref()));
        match &args.distinct {
            CountedRows::Every => wire.write_tag(writer, WireTag(0_u8)),
            CountedRows::Distinct(col) => {
                wire.write_tag(writer, WireTag(1_u8));
                wire.write_str(writer, WireStr(col.as_ref()));
            }
        }
    }

    fn dec_group_count(
        &self,
        reader: &mut WireReader<'_>,
    ) -> Result<GroupCountArguments, PackDecodeFault> {
        Ok(GroupCountArguments {
            from: self.primitives.operators.dec_step(reader)?,
            keys: self.dec_cols(reader)?,
            count: ColumnName::from(self.primitives.wire.read_string(reader)?.0),
            distinct: match self.primitives.wire.read_tag(reader)?.0 {
                0_u8 => CountedRows::Every,
                1_u8 => CountedRows::Distinct(ColumnName::from(
                    self.primitives.wire.read_string(reader)?.0,
                )),
                _ => return Err(PackDecodeFault::InvalidPayload),
            },
        })
    }

    fn enc_misc_call(&self, writer: &mut WireWriter, call: &OperatorCall) {
        let operators = &self.primitives.operators;
        let wire = &self.primitives.wire;
        match call {
            OperatorCall::GroupDigest(args) => {
                wire.write_tag(writer, WireTag(12_u8));
                operators.enc_step(writer, args.from);
                self.enc_cols(writer, &args.keys);
                wire.write_str(writer, WireStr(args.distinct.as_ref()));
                wire.write_str(writer, WireStr(args.digest.as_ref()));
                wire.write_str(writer, WireStr(args.count.as_ref()));
            }
            OperatorCall::GroupMax(args) => {
                wire.write_tag(writer, WireTag(13_u8));
                operators.enc_step(writer, args.from);
                self.enc_cols(writer, &args.keys);
                wire.write_str(writer, WireStr(args.order.as_ref()));
            }
            OperatorCall::GroupMin(args) => {
                wire.write_tag(writer, WireTag(14_u8));
                operators.enc_step(writer, args.from);
                self.enc_cols(writer, &args.keys);
                wire.write_str(writer, WireStr(args.order.as_ref()));
            }
            OperatorCall::GroupOrdinal(args) => {
                wire.write_tag(writer, WireTag(15_u8));
                operators.enc_step(writer, args.from);
                self.enc_cols(writer, &args.keys);
                wire.write_str(writer, WireStr(args.order.as_ref()));
                wire.write_str(writer, WireStr(args.output.as_ref()));
            }
            OperatorCall::Prefixes(_)
            | OperatorCall::Rank(_)
            | OperatorCall::RenderSyntax(_)
            | OperatorCall::Replace(_)
            | OperatorCall::SpanBetween(_)
            | OperatorCall::SpanBounds(_)
            | OperatorCall::Words(_) => self.enc_text_span_call(writer, call),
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
        reader: &mut WireReader<'_>,
    ) -> Result<OperatorCall, PackDecodeFault> {
        let operators = &self.primitives.operators;
        let wire = &self.primitives.wire;
        match tag.0 {
            12_u8 => Ok(OperatorCall::GroupDigest(GroupDigestArguments {
                from: operators.dec_step(reader)?,
                keys: self.dec_cols(reader)?,
                distinct: ColumnName::from(wire.read_string(reader)?.0),
                digest: ColumnName::from(wire.read_string(reader)?.0),
                count: ColumnName::from(wire.read_string(reader)?.0),
            })),
            13_u8 => Ok(OperatorCall::GroupMax(GroupOrderArguments {
                from: operators.dec_step(reader)?,
                keys: self.dec_cols(reader)?,
                order: ColumnName::from(wire.read_string(reader)?.0),
            })),
            14_u8 => Ok(OperatorCall::GroupMin(GroupOrderArguments {
                from: operators.dec_step(reader)?,
                keys: self.dec_cols(reader)?,
                order: ColumnName::from(wire.read_string(reader)?.0),
            })),
            15_u8 => Ok(OperatorCall::GroupOrdinal(GroupOrdinalArguments {
                from: operators.dec_step(reader)?,
                keys: self.dec_cols(reader)?,
                order: ColumnName::from(wire.read_string(reader)?.0),
                output: ColumnName::from(wire.read_string(reader)?.0),
            })),
            16_u8 => Ok(OperatorCall::Prefixes(PrefixesArguments {
                from: operators.dec_step(reader)?,
                text: ColumnName::from(wire.read_string(reader)?.0),
                separator: LiteralText::from(wire.read_string(reader)?.0),
                output: ColumnName::from(wire.read_string(reader)?.0),
            })),
            17_u8 => Ok(OperatorCall::Rank(RankArguments {
                from: operators.dec_step(reader)?,
                column: ColumnName::from(wire.read_string(reader)?.0),
                sets: operators.dec_constant(reader)?,
                output: ColumnName::from(wire.read_string(reader)?.0),
            })),
            18_u8 => Ok(OperatorCall::RenderSyntax(RenderSyntaxArguments {
                from: operators.dec_step(reader)?,
                node: ColumnName::from(wire.read_string(reader)?.0),
                context: LiteralText::from(wire.read_string(reader)?.0),
                output: ColumnName::from(wire.read_string(reader)?.0),
            })),
            19_u8 => Ok(OperatorCall::Replace(ReplaceArguments {
                from: operators.dec_step(reader)?,
                text: ColumnName::from(wire.read_string(reader)?.0),
                pattern: LiteralText::from(wire.read_string(reader)?.0),
                replacement: LiteralText::from(wire.read_string(reader)?.0),
                output: ColumnName::from(wire.read_string(reader)?.0),
            })),
            20_u8 => Ok(OperatorCall::SpanBetween(SpanBetweenArguments {
                from: operators.dec_step(reader)?,
                start: ColumnName::from(wire.read_string(reader)?.0),
                end: ColumnName::from(wire.read_string(reader)?.0),
                output: ColumnName::from(wire.read_string(reader)?.0),
            })),
            21_u8 => Ok(OperatorCall::SpanBounds(SpanBoundsArguments {
                from: operators.dec_step(reader)?,
                span: ColumnName::from(wire.read_string(reader)?.0),
                start_output: ColumnName::from(wire.read_string(reader)?.0),
                end_output: ColumnName::from(wire.read_string(reader)?.0),
            })),
            22_u8 => Ok(OperatorCall::Words(WordsArguments {
                from: operators.dec_step(reader)?,
                text: ColumnName::from(wire.read_string(reader)?.0),
                word: ColumnName::from(wire.read_string(reader)?.0),
            })),
            _ => Err(PackDecodeFault::InvalidPayload),
        }
    }
}
