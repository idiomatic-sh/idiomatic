//! Direct binary wire encoding and decoding for `OperatorCall` argument structs.

use super::super::super::types::CallPool;
use super::super::super::types::PackDecodeFault;
use super::super::operator_codec::service::{
    dec_alias, dec_constant, dec_expr, dec_step, enc_alias, enc_constant, enc_expr, enc_step,
};
use super::super::pack_wire::service::{
    read_string, read_tag, read_u64, read_vec, write_slice, write_str, write_tag, write_u64,
};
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

/// Write a slice of [`ColumnName`]s.
pub(crate) fn enc_cols(writer: &mut WireWriter, cols: &[ColumnName]) {
    write_slice(writer, cols, |buf, col| {
        write_str(buf, WireStr(col.as_ref()));
    });
}

/// Read a vector of [`ColumnName`]s.
pub(crate) fn dec_cols(reader: &mut WireReader<'_>) -> Result<Vec<ColumnName>, PackDecodeFault> {
    read_vec(reader, |cur| Ok(ColumnName::from(read_string(cur)?.0)))
}

/// Write an [`OptionalColumn`].
fn enc_opt_col(writer: &mut WireWriter, col: &OptionalColumn) {
    match col {
        OptionalColumn::Unwritten => write_tag(writer, WireTag(0_u8)),
        OptionalColumn::Written(name) => {
            write_tag(writer, WireTag(1_u8));
            write_str(writer, WireStr(name.as_ref()));
        }
    }
}

/// Read an [`OptionalColumn`].
fn dec_opt_col(reader: &mut WireReader<'_>) -> Result<OptionalColumn, PackDecodeFault> {
    match read_tag(reader)?.0 {
        0_u8 => Ok(OptionalColumn::Unwritten),
        1_u8 => Ok(OptionalColumn::Written(ColumnName::from(
            read_string(reader)?.0,
        ))),
        _ => Err(PackDecodeFault::InvalidPayload),
    }
}

/// Write a slice of [`OutputColumn`]s.
pub(crate) fn enc_output_cols(writer: &mut WireWriter, cols: &[OutputColumn]) {
    write_slice(writer, cols, |buf, col| {
        write_str(buf, WireStr(col.name.as_ref()));
        let side_tag = match col.side {
            Side::Left => 0_u8,
            Side::Right => 1_u8,
        };
        write_tag(buf, WireTag(side_tag));
        write_str(buf, WireStr(col.column.as_ref()));
    });
}

/// Read a vector of [`OutputColumn`]s.
pub(crate) fn dec_output_cols(
    reader: &mut WireReader<'_>,
) -> Result<Vec<OutputColumn>, PackDecodeFault> {
    read_vec(reader, |cur| {
        let name = ColumnName::from(read_string(cur)?.0);
        let side = match read_tag(cur)?.0 {
            0_u8 => Side::Left,
            1_u8 => Side::Right,
            _ => return Err(PackDecodeFault::InvalidPayload),
        };
        let column = ColumnName::from(read_string(cur)?.0);
        Ok(OutputColumn { name, side, column })
    })
}

/// Encodes select arguments for either persisted pool.
#[derive(Debug)]
pub(crate) struct SelectEncoder<I> {
    /// Root load recorder.
    instruments: I,
}

impl<I: instrumentation::Instruments> SelectEncoder<I> {
    /// Bind the load recorder once at cache construction.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }

    /// Encodes select arguments for either persisted pool.
    pub(crate) fn enc_select(
        &self,
        writer: &mut WireWriter,
        pool: CallPool,
        args: &SelectArguments,
    ) {
        let point = match pool {
            CallPool::Prepared => concat!(module_path!(), stringify!(::enc_prepared_select)),
            CallPool::Catalog => concat!(module_path!(), stringify!(::enc_catalog_select)),
        };
        self.instruments.measure(point.into(), || {
            write_slice(writer, &args.sources, |buf, src| {
                enc_step(buf, src.step);
                enc_alias(buf, &src.alias);
            });
            match &args.columns {
                SelectedColumns::All => write_tag(writer, WireTag(0_u8)),
                SelectedColumns::Items(items) => {
                    write_tag(writer, WireTag(1_u8));
                    let slice = ryo_operators::operator_catalog::service::items(items);
                    write_slice(writer, slice, |buf, item| {
                        write_str(buf, WireStr(item.name.as_ref()));
                        enc_expr(buf, &item.value);
                    });
                }
            }
            match &args.condition {
                RowCondition::Every => write_tag(writer, WireTag(0_u8)),
                RowCondition::Tested(expr) => {
                    write_tag(writer, WireTag(1_u8));
                    enc_expr(writer, ryo_operators::compare::service::expression(expr));
                }
            }
            match &args.probe {
                ProbeMark::Unmarked => write_tag(writer, WireTag(0_u8)),
                ProbeMark::Probed(src) => {
                    write_tag(writer, WireTag(1_u8));
                    write_u64(
                        writer,
                        WireU64(u64::try_from(usize::from(*src)).unwrap_or(u64::MAX)),
                    );
                }
                ProbeMark::Filtered(expr) => {
                    write_tag(writer, WireTag(2_u8));
                    enc_expr(writer, expr);
                }
            }
            let count_tag = match args.count {
                CountMark::Unmarked => 0_u8,
                CountMark::Counted => 1_u8,
            };
            write_tag(writer, WireTag(count_tag));
        });
    }
}

/// Read [`SelectArguments`].
pub(crate) fn dec_select(reader: &mut WireReader<'_>) -> Result<SelectArguments, PackDecodeFault> {
    let sources = read_vec(reader, |cur| {
        Ok(SelectSource {
            step: dec_step(cur)?,
            alias: dec_alias(cur)?,
        })
    })?;
    let columns = match read_tag(reader)?.0 {
        0_u8 => SelectedColumns::All,
        1_u8 => {
            let items = read_vec(reader, |cur| {
                Ok(SelectItem {
                    name: ColumnName::from(read_string(cur)?.0),
                    value: dec_expr(cur)?,
                })
            })?;
            SelectedColumns::Items(SharedItems::from(items))
        }
        _ => return Err(PackDecodeFault::InvalidPayload),
    };
    let condition = match read_tag(reader)?.0 {
        0_u8 => RowCondition::Every,
        1_u8 => RowCondition::Tested(dec_expr(reader)?.into()),
        _ => return Err(PackDecodeFault::InvalidPayload),
    };
    let probe = match read_tag(reader)?.0 {
        0_u8 => ProbeMark::Unmarked,
        1_u8 => {
            let raw = read_u64(reader)?.0;
            let ord = usize::try_from(raw).map_err(|_err| PackDecodeFault::InvalidDomain)?;
            ProbeMark::Probed(SourceOrdinal::from(ord))
        }
        2_u8 => ProbeMark::Filtered(Box::new(dec_expr(reader)?)),
        _ => return Err(PackDecodeFault::InvalidPayload),
    };
    let count = match read_tag(reader)?.0 {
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

/// Write [`SourceMatchesArguments`].
pub(crate) fn enc_source_matches(writer: &mut WireWriter, args: &SourceMatchesArguments) {
    enc_step(writer, args.from);
    write_str(writer, WireStr(args.span.as_ref()));
    enc_opt_col(writer, &args.base_line);
    write_str(writer, WireStr(args.pattern.as_ref()));
    write_str(writer, WireStr(args.output.as_ref()));
    enc_opt_col(writer, &args.line_output);
    enc_opt_col(writer, &args.capture);
    enc_opt_col(writer, &args.capture_output);
    enc_opt_col(writer, &args.capture_text_output);
    enc_opt_col(writer, &args.capture_line_output);
    write_slice(writer, &args.capture_texts, |buf, cap| {
        write_str(buf, WireStr(cap.group.as_ref()));
        write_str(buf, WireStr(cap.output.as_ref()));
    });
}

/// Read [`SourceMatchesArguments`].
pub(crate) fn dec_source_matches(
    reader: &mut WireReader<'_>,
) -> Result<SourceMatchesArguments, PackDecodeFault> {
    Ok(SourceMatchesArguments {
        from: dec_step(reader)?,
        span: ColumnName::from(read_string(reader)?.0),
        base_line: dec_opt_col(reader)?,
        pattern: LiteralText::from(read_string(reader)?.0),
        output: ColumnName::from(read_string(reader)?.0),
        line_output: dec_opt_col(reader)?,
        capture: dec_opt_col(reader)?,
        capture_output: dec_opt_col(reader)?,
        capture_text_output: dec_opt_col(reader)?,
        capture_line_output: dec_opt_col(reader)?,
        capture_texts: read_vec(reader, |cur| {
            Ok(CapturedText {
                group: ColumnName::from(read_string(cur)?.0),
                output: ColumnName::from(read_string(cur)?.0),
            })
        })?,
    })
}

/// Write [`WorklistArguments`].
pub(crate) fn enc_worklist(writer: &mut WireWriter, args: &WorklistArguments) {
    enc_step(writer, args.from);
    enc_step(writer, args.edges);
    enc_step(writer, args.lattice);
    write_str(writer, WireStr(args.root.as_ref()));
    write_str(writer, WireStr(args.state.as_ref()));
    write_str(writer, WireStr(args.source.as_ref()));
    write_str(writer, WireStr(args.destination.as_ref()));
    write_str(writer, WireStr(args.order.as_ref()));
    write_str(writer, WireStr(args.before.as_ref()));
    write_str(writer, WireStr(args.output.as_ref()));
    write_str(writer, WireStr(args.after.as_ref()));
    write_str(writer, WireStr(args.lower.as_ref()));
    write_str(writer, WireStr(args.upper.as_ref()));
    enc_cols(writer, &args.root_keys);
    enc_cols(writer, &args.edge_keys);
    write_slice(writer, &args.written_inputs.0, |buf, &step| {
        enc_step(buf, step);
    });
}

/// Read [`WorklistArguments`].
pub(crate) fn dec_worklist(
    reader: &mut WireReader<'_>,
) -> Result<WorklistArguments, PackDecodeFault> {
    Ok(WorklistArguments {
        from: dec_step(reader)?,
        edges: dec_step(reader)?,
        lattice: dec_step(reader)?,
        root: ColumnName::from(read_string(reader)?.0),
        state: ColumnName::from(read_string(reader)?.0),
        source: ColumnName::from(read_string(reader)?.0),
        destination: ColumnName::from(read_string(reader)?.0),
        order: ColumnName::from(read_string(reader)?.0),
        before: ColumnName::from(read_string(reader)?.0),
        output: ColumnName::from(read_string(reader)?.0),
        after: ColumnName::from(read_string(reader)?.0),
        lower: ColumnName::from(read_string(reader)?.0),
        upper: ColumnName::from(read_string(reader)?.0),
        root_keys: dec_cols(reader)?,
        edge_keys: dec_cols(reader)?,
        written_inputs: StepInputs(read_vec(reader, dec_step)?),
    })
}

/// Write [`SubtreeClassArguments`].
pub(crate) fn enc_subtree_class(writer: &mut WireWriter, args: &SubtreeClassArguments) {
    enc_step(writer, args.from);
    enc_step(writer, args.relation);
    enc_step(writer, args.labels);
    enc_step(writer, args.leaves);
    enc_cols(writer, &args.label);
    enc_cols(writer, &args.leaf_label);
    enc_cols(writer, &args.step);
    write_str(writer, WireStr(args.output.as_ref()));
    write_str(writer, WireStr(args.id.as_ref()));
    write_str(writer, WireStr(args.parent.as_ref()));
    write_str(writer, WireStr(args.child.as_ref()));
}

/// Read [`SubtreeClassArguments`].
pub(crate) fn dec_subtree_class(
    reader: &mut WireReader<'_>,
) -> Result<SubtreeClassArguments, PackDecodeFault> {
    Ok(SubtreeClassArguments {
        from: dec_step(reader)?,
        relation: dec_step(reader)?,
        labels: dec_step(reader)?,
        leaves: dec_step(reader)?,
        label: dec_cols(reader)?,
        leaf_label: dec_cols(reader)?,
        step: dec_cols(reader)?,
        output: ColumnName::from(read_string(reader)?.0),
        id: ColumnName::from(read_string(reader)?.0),
        parent: ColumnName::from(read_string(reader)?.0),
        child: ColumnName::from(read_string(reader)?.0),
    })
}

/// Write [`AsOfArguments`].
pub(crate) fn enc_as_of(writer: &mut WireWriter, args: &AsOfArguments) {
    enc_step(writer, args.left);
    enc_step(writer, args.right);
    enc_cols(writer, &args.left_on);
    enc_cols(writer, &args.right_on);
    write_str(writer, WireStr(args.left_order.as_ref()));
    write_str(writer, WireStr(args.right_order.as_ref()));
    let bound_tag = match args.bound {
        AsOfBound::AtOrBefore => 0_u8,
        AsOfBound::Before => 1_u8,
        AsOfBound::AtOrAfter => 2_u8,
        AsOfBound::After => 3_u8,
    };
    write_tag(writer, WireTag(bound_tag));
    enc_output_cols(writer, &args.output);
}

/// Read [`AsOfArguments`].
pub(crate) fn dec_as_of(reader: &mut WireReader<'_>) -> Result<AsOfArguments, PackDecodeFault> {
    Ok(AsOfArguments {
        left: dec_step(reader)?,
        right: dec_step(reader)?,
        left_on: dec_cols(reader)?,
        right_on: dec_cols(reader)?,
        left_order: ColumnName::from(read_string(reader)?.0),
        right_order: ColumnName::from(read_string(reader)?.0),
        bound: match read_tag(reader)?.0 {
            0_u8 => AsOfBound::AtOrBefore,
            1_u8 => AsOfBound::Before,
            2_u8 => AsOfBound::AtOrAfter,
            3_u8 => AsOfBound::After,
            _ => return Err(PackDecodeFault::InvalidPayload),
        },
        output: dec_output_cols(reader)?,
    })
}

/// Write [`OrderedDfsArguments`].
pub(crate) fn enc_ordered_dfs(writer: &mut WireWriter, args: &OrderedDfsArguments) {
    enc_step(writer, args.from);
    write_str(writer, WireStr(args.root.as_ref()));
    enc_step(writer, args.edges);
    write_str(writer, WireStr(args.source.as_ref()));
    write_str(writer, WireStr(args.destination.as_ref()));
    write_str(writer, WireStr(args.order.as_ref()));
    write_str(writer, WireStr(args.edge.as_ref()));
    enc_cols(writer, &args.keys);
    write_str(writer, WireStr(args.output.as_ref()));
}

/// Read [`OrderedDfsArguments`].
pub(crate) fn dec_ordered_dfs(
    reader: &mut WireReader<'_>,
) -> Result<OrderedDfsArguments, PackDecodeFault> {
    Ok(OrderedDfsArguments {
        from: dec_step(reader)?,
        root: ColumnName::from(read_string(reader)?.0),
        edges: dec_step(reader)?,
        source: ColumnName::from(read_string(reader)?.0),
        destination: ColumnName::from(read_string(reader)?.0),
        order: ColumnName::from(read_string(reader)?.0),
        edge: ColumnName::from(read_string(reader)?.0),
        keys: dec_cols(reader)?,
        output: ColumnName::from(read_string(reader)?.0),
    })
}

/// Write [`GroupCountArguments`].
pub(crate) fn enc_group_count(writer: &mut WireWriter, args: &GroupCountArguments) {
    enc_step(writer, args.from);
    enc_cols(writer, &args.keys);
    write_str(writer, WireStr(args.count.as_ref()));
    match &args.distinct {
        CountedRows::Every => write_tag(writer, WireTag(0_u8)),
        CountedRows::Distinct(col) => {
            write_tag(writer, WireTag(1_u8));
            write_str(writer, WireStr(col.as_ref()));
        }
    }
}

/// Read [`GroupCountArguments`].
pub(crate) fn dec_group_count(
    reader: &mut WireReader<'_>,
) -> Result<GroupCountArguments, PackDecodeFault> {
    Ok(GroupCountArguments {
        from: dec_step(reader)?,
        keys: dec_cols(reader)?,
        count: ColumnName::from(read_string(reader)?.0),
        distinct: match read_tag(reader)?.0 {
            0_u8 => CountedRows::Every,
            1_u8 => CountedRows::Distinct(ColumnName::from(read_string(reader)?.0)),
            _ => return Err(PackDecodeFault::InvalidPayload),
        },
    })
}

/// Write text, rank, and span [`OperatorCall`] variants (tags `16..=22`).
fn enc_text_span_call(writer: &mut WireWriter, call: &OperatorCall) {
    match call {
        OperatorCall::Prefixes(args) => {
            write_tag(writer, WireTag(16_u8));
            enc_step(writer, args.from);
            write_str(writer, WireStr(args.text.as_ref()));
            write_str(writer, WireStr(args.separator.as_ref()));
            write_str(writer, WireStr(args.output.as_ref()));
        }
        OperatorCall::Rank(args) => {
            write_tag(writer, WireTag(17_u8));
            enc_step(writer, args.from);
            write_str(writer, WireStr(args.column.as_ref()));
            enc_constant(writer, &args.sets);
            write_str(writer, WireStr(args.output.as_ref()));
        }
        OperatorCall::RenderSyntax(args) => {
            write_tag(writer, WireTag(18_u8));
            enc_step(writer, args.from);
            write_str(writer, WireStr(args.node.as_ref()));
            write_str(writer, WireStr(args.context.as_ref()));
            write_str(writer, WireStr(args.output.as_ref()));
        }
        OperatorCall::Replace(args) => {
            write_tag(writer, WireTag(19_u8));
            enc_step(writer, args.from);
            write_str(writer, WireStr(args.text.as_ref()));
            write_str(writer, WireStr(args.pattern.as_ref()));
            write_str(writer, WireStr(args.replacement.as_ref()));
            write_str(writer, WireStr(args.output.as_ref()));
        }
        OperatorCall::SpanBetween(args) => {
            write_tag(writer, WireTag(20_u8));
            enc_step(writer, args.from);
            write_str(writer, WireStr(args.start.as_ref()));
            write_str(writer, WireStr(args.end.as_ref()));
            write_str(writer, WireStr(args.output.as_ref()));
        }
        OperatorCall::SpanBounds(args) => {
            write_tag(writer, WireTag(21_u8));
            enc_step(writer, args.from);
            write_str(writer, WireStr(args.span.as_ref()));
            write_str(writer, WireStr(args.start_output.as_ref()));
            write_str(writer, WireStr(args.end_output.as_ref()));
        }
        OperatorCall::Words(args) => {
            write_tag(writer, WireTag(22_u8));
            enc_step(writer, args.from);
            write_str(writer, WireStr(args.text.as_ref()));
            write_str(writer, WireStr(args.word.as_ref()));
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

/// Write group, text, and span [`OperatorCall`] variants (tags `12..=22`).
pub(crate) fn enc_misc_call(writer: &mut WireWriter, call: &OperatorCall) {
    match call {
        OperatorCall::GroupDigest(args) => {
            write_tag(writer, WireTag(12_u8));
            enc_step(writer, args.from);
            enc_cols(writer, &args.keys);
            write_str(writer, WireStr(args.distinct.as_ref()));
            write_str(writer, WireStr(args.digest.as_ref()));
            write_str(writer, WireStr(args.count.as_ref()));
        }
        OperatorCall::GroupMax(args) => {
            write_tag(writer, WireTag(13_u8));
            enc_step(writer, args.from);
            enc_cols(writer, &args.keys);
            write_str(writer, WireStr(args.order.as_ref()));
        }
        OperatorCall::GroupMin(args) => {
            write_tag(writer, WireTag(14_u8));
            enc_step(writer, args.from);
            enc_cols(writer, &args.keys);
            write_str(writer, WireStr(args.order.as_ref()));
        }
        OperatorCall::GroupOrdinal(args) => {
            write_tag(writer, WireTag(15_u8));
            enc_step(writer, args.from);
            enc_cols(writer, &args.keys);
            write_str(writer, WireStr(args.order.as_ref()));
            write_str(writer, WireStr(args.output.as_ref()));
        }
        OperatorCall::Prefixes(_)
        | OperatorCall::Rank(_)
        | OperatorCall::RenderSyntax(_)
        | OperatorCall::Replace(_)
        | OperatorCall::SpanBetween(_)
        | OperatorCall::SpanBounds(_)
        | OperatorCall::Words(_) => enc_text_span_call(writer, call),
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

/// Read group, text, and span [`OperatorCall`] variants given leading tag `12..=22`.
pub(crate) fn dec_misc_call(
    tag: WireTag,
    reader: &mut WireReader<'_>,
) -> Result<OperatorCall, PackDecodeFault> {
    match tag.0 {
        12_u8 => Ok(OperatorCall::GroupDigest(GroupDigestArguments {
            from: dec_step(reader)?,
            keys: dec_cols(reader)?,
            distinct: ColumnName::from(read_string(reader)?.0),
            digest: ColumnName::from(read_string(reader)?.0),
            count: ColumnName::from(read_string(reader)?.0),
        })),
        13_u8 => Ok(OperatorCall::GroupMax(GroupOrderArguments {
            from: dec_step(reader)?,
            keys: dec_cols(reader)?,
            order: ColumnName::from(read_string(reader)?.0),
        })),
        14_u8 => Ok(OperatorCall::GroupMin(GroupOrderArguments {
            from: dec_step(reader)?,
            keys: dec_cols(reader)?,
            order: ColumnName::from(read_string(reader)?.0),
        })),
        15_u8 => Ok(OperatorCall::GroupOrdinal(GroupOrdinalArguments {
            from: dec_step(reader)?,
            keys: dec_cols(reader)?,
            order: ColumnName::from(read_string(reader)?.0),
            output: ColumnName::from(read_string(reader)?.0),
        })),
        16_u8 => Ok(OperatorCall::Prefixes(PrefixesArguments {
            from: dec_step(reader)?,
            text: ColumnName::from(read_string(reader)?.0),
            separator: LiteralText::from(read_string(reader)?.0),
            output: ColumnName::from(read_string(reader)?.0),
        })),
        17_u8 => Ok(OperatorCall::Rank(RankArguments {
            from: dec_step(reader)?,
            column: ColumnName::from(read_string(reader)?.0),
            sets: dec_constant(reader)?,
            output: ColumnName::from(read_string(reader)?.0),
        })),
        18_u8 => Ok(OperatorCall::RenderSyntax(RenderSyntaxArguments {
            from: dec_step(reader)?,
            node: ColumnName::from(read_string(reader)?.0),
            context: LiteralText::from(read_string(reader)?.0),
            output: ColumnName::from(read_string(reader)?.0),
        })),
        19_u8 => Ok(OperatorCall::Replace(ReplaceArguments {
            from: dec_step(reader)?,
            text: ColumnName::from(read_string(reader)?.0),
            pattern: LiteralText::from(read_string(reader)?.0),
            replacement: LiteralText::from(read_string(reader)?.0),
            output: ColumnName::from(read_string(reader)?.0),
        })),
        20_u8 => Ok(OperatorCall::SpanBetween(SpanBetweenArguments {
            from: dec_step(reader)?,
            start: ColumnName::from(read_string(reader)?.0),
            end: ColumnName::from(read_string(reader)?.0),
            output: ColumnName::from(read_string(reader)?.0),
        })),
        21_u8 => Ok(OperatorCall::SpanBounds(SpanBoundsArguments {
            from: dec_step(reader)?,
            span: ColumnName::from(read_string(reader)?.0),
            start_output: ColumnName::from(read_string(reader)?.0),
            end_output: ColumnName::from(read_string(reader)?.0),
        })),
        22_u8 => Ok(OperatorCall::Words(WordsArguments {
            from: dec_step(reader)?,
            text: ColumnName::from(read_string(reader)?.0),
            word: ColumnName::from(read_string(reader)?.0),
        })),
        _ => Err(PackDecodeFault::InvalidPayload),
    }
}
