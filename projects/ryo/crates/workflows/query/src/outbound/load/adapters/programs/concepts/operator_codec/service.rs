//! Direct binary wire encoding and fail-closed decoding for primitive operator, table, and
//! relation types.

use super::super::super::types::PackDecodeFault;
use super::super::pack_wire::service::{
    descend_depth, read_i64, read_string, read_tag, read_u8, read_u16, read_u32, read_u64,
    read_u64_fixed, read_vec, write_i64, write_slice, write_str, write_tag, write_u8, write_u16,
    write_u32, write_u64, write_u64_fixed,
};
use super::super::pack_wire::types::{
    WireDepth, WireI64, WireReader, WireStr, WireTag, WireU8, WireU16, WireU32, WireU64, WireWriter,
};
use ryo_operators::{
    AliasName, Comparator, ConstantEntry, ConstantEntryKey, ExistsMark, ExpressionColumn,
    ExpressionPair, FillMessage, FractionNumber, Function, FunctionCall, InvalidPatternFault,
    LiteralText, NoColumnNamedFault, OperatorFault, OperatorName, PlanConstant, PlanExpression,
    PlanNumber, RegexReason, RenderContext, RenderReason, RenderRefusal, RowComparison,
    SourceAlias, StepNumber, UnsupportedRenderFault, WholeNumber, WithheldInput,
};
use ryo_relations::{Catalog as _, CatalogService, Relation};
use ryo_table::{CellKind, ColumnName, ColumnNumber, Count, Shape, ShapeColumn};
use ryo_tree::Presence;

/// Write a [`StepNumber`].
pub(crate) fn enc_step(writer: &mut WireWriter, step: StepNumber) {
    write_u64(
        writer,
        WireU64(u64::try_from(usize::from(step)).unwrap_or(u64::MAX)),
    );
}

/// Read a [`StepNumber`].
pub(crate) fn dec_step(reader: &mut WireReader<'_>) -> Result<StepNumber, PackDecodeFault> {
    let raw = read_u64(reader)?;
    usize::try_from(raw.0)
        .map(StepNumber::from)
        .map_err(|_err| PackDecodeFault::InvalidDomain)
}

/// Write a [`Count`].
pub(crate) fn enc_count(writer: &mut WireWriter, count: Count) {
    write_u64(
        writer,
        WireU64(u64::try_from(usize::from(count)).unwrap_or(u64::MAX)),
    );
}

/// Read a [`Count`].
pub(crate) fn dec_count(reader: &mut WireReader<'_>) -> Result<Count, PackDecodeFault> {
    let raw = read_u64(reader)?;
    usize::try_from(raw.0)
        .map(Count::from)
        .map_err(|_err| PackDecodeFault::InvalidDomain)
}

/// Write a [`Presence`] flag.
pub(crate) fn enc_presence(writer: &mut WireWriter, flag: Presence) {
    let tag = match flag {
        Presence::Absent => 0_u8,
        Presence::Present => 1_u8,
    };
    write_tag(writer, WireTag(tag));
}

/// Read a [`Presence`] flag.
pub(crate) fn dec_presence(reader: &mut WireReader<'_>) -> Result<Presence, PackDecodeFault> {
    match read_tag(reader)?.0 {
        0_u8 => Ok(Presence::Absent),
        1_u8 => Ok(Presence::Present),
        _ => Err(PackDecodeFault::InvalidPayload),
    }
}

/// Write a [`CellKind`].
pub(crate) fn enc_cell_kind(writer: &mut WireWriter, kind: CellKind) {
    let tag = match kind {
        CellKind::Node => 0_u8,
        CellKind::Symbol => 1_u8,
        CellKind::File => 2_u8,
        CellKind::Span => 3_u8,
        CellKind::Number => 4_u8,
        CellKind::Flag => 5_u8,
    };
    write_tag(writer, WireTag(tag));
}

/// Read a [`CellKind`].
pub(crate) fn dec_cell_kind(reader: &mut WireReader<'_>) -> Result<CellKind, PackDecodeFault> {
    match read_tag(reader)?.0 {
        0_u8 => Ok(CellKind::Node),
        1_u8 => Ok(CellKind::Symbol),
        2_u8 => Ok(CellKind::File),
        3_u8 => Ok(CellKind::Span),
        4_u8 => Ok(CellKind::Number),
        5_u8 => Ok(CellKind::Flag),
        _ => Err(PackDecodeFault::InvalidPayload),
    }
}

/// Schema writer for a prepared plan.
#[derive(Debug)]
pub(crate) struct ShapeEncoder<I> {
    /// Root load recorder.
    instruments: I,
}

impl<I: instrumentation::Instruments> ShapeEncoder<I> {
    /// Bind the load recorder once at cache construction.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }

    /// Schema writer for a prepared plan.
    pub(crate) fn enc_shapes(&self, writer: &mut WireWriter, shapes: &[Shape]) {
        self.instruments.measure(
            concat!(module_path!(), stringify!(::enc_shapes)).into(),
            || {
                write_slice(writer, shapes, enc_shape);
            },
        );
    }
}

/// Write a [`Shape`].
pub(crate) fn enc_shape(writer: &mut WireWriter, shape: &Shape) {
    let cols = ryo_table::table::service::columns(shape);
    write_slice(writer, cols, |buf, col| {
        write_str(buf, WireStr(col.name.as_ref()));
        enc_cell_kind(buf, col.kind);
    });
}

/// Read a [`Shape`].
pub(crate) fn dec_shape(reader: &mut WireReader<'_>) -> Result<Shape, PackDecodeFault> {
    let cols = read_vec(reader, |cur| {
        let name = ColumnName::from(read_string(cur)?.0);
        let kind = dec_cell_kind(cur)?;
        Ok(ShapeColumn { name, kind })
    })?;
    Ok(Shape::from(cols))
}

/// Write a [`Relation`] by dense catalog ordinal.
pub(crate) fn enc_relation(writer: &mut WireWriter, relation: Relation) {
    let idx = u16::try_from(usize::from(CatalogService.number_of(relation))).unwrap_or(u16::MAX);
    write_u16(writer, WireU16(idx));
}

/// Read a [`Relation`] with bounds-checked catalog lookup.
pub(crate) fn dec_relation(reader: &mut WireReader<'_>) -> Result<Relation, PackDecodeFault> {
    let idx = read_u16(reader)?.0;
    CatalogService
        .all()
        .get(usize::from(idx))
        .copied()
        .ok_or(PackDecodeFault::InvalidDomain)
}

/// Write a [`Comparator`].
pub(crate) fn enc_comparator(writer: &mut WireWriter, op: Comparator) {
    let tag = match op {
        Comparator::Equal => 0_u8,
        Comparator::NotEqual => 1_u8,
        Comparator::Less => 2_u8,
        Comparator::LessOrEqual => 3_u8,
        Comparator::Greater => 4_u8,
        Comparator::GreaterOrEqual => 5_u8,
    };
    write_tag(writer, WireTag(tag));
}

/// Read a [`Comparator`].
pub(crate) fn dec_comparator(reader: &mut WireReader<'_>) -> Result<Comparator, PackDecodeFault> {
    match read_tag(reader)?.0 {
        0_u8 => Ok(Comparator::Equal),
        1_u8 => Ok(Comparator::NotEqual),
        2_u8 => Ok(Comparator::Less),
        3_u8 => Ok(Comparator::LessOrEqual),
        4_u8 => Ok(Comparator::Greater),
        5_u8 => Ok(Comparator::GreaterOrEqual),
        _ => Err(PackDecodeFault::InvalidPayload),
    }
}

/// Write a [`Function`].
pub(crate) fn enc_function(writer: &mut WireWriter, func: Function) {
    let tag = match func {
        Function::Camel => 0_u8,
        Function::Concat => 1_u8,
        Function::EndsWith => 2_u8,
        Function::FloatTextGreaterOrEqual => 3_u8,
        Function::GlobAny => 4_u8,
        Function::IntegerSuccessor => 5_u8,
        Function::Kebab => 6_u8,
        Function::Lower => 7_u8,
        Function::Matches => 8_u8,
        Function::NaturalLess => 9_u8,
        Function::NumericGreaterOrEqual => 10_u8,
        Function::Pascal => 11_u8,
        Function::Snake => 12_u8,
        Function::StartsWith => 13_u8,
    };
    write_tag(writer, WireTag(tag));
}

/// Read a [`Function`].
pub(crate) fn dec_function(reader: &mut WireReader<'_>) -> Result<Function, PackDecodeFault> {
    match read_tag(reader)?.0 {
        0_u8 => Ok(Function::Camel),
        1_u8 => Ok(Function::Concat),
        2_u8 => Ok(Function::EndsWith),
        3_u8 => Ok(Function::FloatTextGreaterOrEqual),
        4_u8 => Ok(Function::GlobAny),
        5_u8 => Ok(Function::IntegerSuccessor),
        6_u8 => Ok(Function::Kebab),
        7_u8 => Ok(Function::Lower),
        8_u8 => Ok(Function::Matches),
        9_u8 => Ok(Function::NaturalLess),
        10_u8 => Ok(Function::NumericGreaterOrEqual),
        11_u8 => Ok(Function::Pascal),
        12_u8 => Ok(Function::Snake),
        13_u8 => Ok(Function::StartsWith),
        _ => Err(PackDecodeFault::InvalidPayload),
    }
}

/// Write an [`OperatorName`].
pub(crate) fn enc_operator_name(writer: &mut WireWriter, name: OperatorName) {
    let tag = match name {
        OperatorName::Join => 0_u8,
        OperatorName::Antijoin => 1_u8,
        OperatorName::AsOf => 2_u8,
        OperatorName::Axis => 3_u8,
        OperatorName::Base => 4_u8,
        OperatorName::Capture => 5_u8,
        OperatorName::Closure => 6_u8,
        OperatorName::Cycles => 7_u8,
        OperatorName::Difference => 8_u8,
        OperatorName::Extend => 9_u8,
        OperatorName::FitsRendered => 10_u8,
        OperatorName::Follow => 11_u8,
        OperatorName::GroupCount => 12_u8,
        OperatorName::GroupDigest => 13_u8,
        OperatorName::GroupMax => 14_u8,
        OperatorName::GroupMin => 15_u8,
        OperatorName::GroupOrdinal => 16_u8,
        OperatorName::Intersection => 17_u8,
        OperatorName::Order => 18_u8,
        OperatorName::OrderedDfs => 19_u8,
        OperatorName::OrderedMatch => 20_u8,
        OperatorName::Prefixes => 21_u8,
        OperatorName::Project => 22_u8,
        OperatorName::Rank => 23_u8,
        OperatorName::RenderSyntax => 24_u8,
        OperatorName::Replace => 25_u8,
        OperatorName::Rows => 26_u8,
        OperatorName::Select => 27_u8,
        OperatorName::SourceMatches => 28_u8,
        OperatorName::SpanBetween => 29_u8,
        OperatorName::SpanBounds => 30_u8,
        OperatorName::SubtreeClass => 31_u8,
        OperatorName::Union => 32_u8,
        OperatorName::Words => 33_u8,
        OperatorName::Worklist => 34_u8,
    };
    write_tag(writer, WireTag(tag));
}

/// Read an [`OperatorName`].
pub(crate) fn dec_operator_name(
    reader: &mut WireReader<'_>,
) -> Result<OperatorName, PackDecodeFault> {
    match read_tag(reader)?.0 {
        0_u8 => Ok(OperatorName::Join),
        1_u8 => Ok(OperatorName::Antijoin),
        2_u8 => Ok(OperatorName::AsOf),
        3_u8 => Ok(OperatorName::Axis),
        4_u8 => Ok(OperatorName::Base),
        5_u8 => Ok(OperatorName::Capture),
        6_u8 => Ok(OperatorName::Closure),
        7_u8 => Ok(OperatorName::Cycles),
        8_u8 => Ok(OperatorName::Difference),
        9_u8 => Ok(OperatorName::Extend),
        10_u8 => Ok(OperatorName::FitsRendered),
        11_u8 => Ok(OperatorName::Follow),
        12_u8 => Ok(OperatorName::GroupCount),
        13_u8 => Ok(OperatorName::GroupDigest),
        14_u8 => Ok(OperatorName::GroupMax),
        15_u8 => Ok(OperatorName::GroupMin),
        16_u8 => Ok(OperatorName::GroupOrdinal),
        17_u8 => Ok(OperatorName::Intersection),
        18_u8 => Ok(OperatorName::Order),
        19_u8 => Ok(OperatorName::OrderedDfs),
        20_u8 => Ok(OperatorName::OrderedMatch),
        21_u8 => Ok(OperatorName::Prefixes),
        22_u8 => Ok(OperatorName::Project),
        23_u8 => Ok(OperatorName::Rank),
        24_u8 => Ok(OperatorName::RenderSyntax),
        25_u8 => Ok(OperatorName::Replace),
        26_u8 => Ok(OperatorName::Rows),
        27_u8 => Ok(OperatorName::Select),
        28_u8 => Ok(OperatorName::SourceMatches),
        29_u8 => Ok(OperatorName::SpanBetween),
        30_u8 => Ok(OperatorName::SpanBounds),
        31_u8 => Ok(OperatorName::SubtreeClass),
        32_u8 => Ok(OperatorName::Union),
        33_u8 => Ok(OperatorName::Words),
        34_u8 => Ok(OperatorName::Worklist),
        _ => Err(PackDecodeFault::InvalidPayload),
    }
}

/// Write an [`ExistsMark`].
pub(crate) fn enc_exists_mark(writer: &mut WireWriter, mark: ExistsMark) {
    let tag = match mark {
        ExistsMark::Unmarked => 0_u8,
        ExistsMark::Marked => 1_u8,
    };
    write_tag(writer, WireTag(tag));
}

/// Read an [`ExistsMark`].
pub(crate) fn dec_exists_mark(reader: &mut WireReader<'_>) -> Result<ExistsMark, PackDecodeFault> {
    match read_tag(reader)?.0 {
        0_u8 => Ok(ExistsMark::Unmarked),
        1_u8 => Ok(ExistsMark::Marked),
        _ => Err(PackDecodeFault::InvalidPayload),
    }
}

/// Write an [`OperatorFault`].
pub(crate) fn enc_fault(writer: &mut WireWriter, fault: &OperatorFault) {
    match fault {
        OperatorFault::SourceNotText => write_tag(writer, WireTag(0_u8)),
        OperatorFault::LiteralRowWidth => write_tag(writer, WireTag(1_u8)),
        OperatorFault::MissingDfsOrder => write_tag(writer, WireTag(2_u8)),
        OperatorFault::DuplicateDfsOrder => write_tag(writer, WireTag(3_u8)),
        OperatorFault::DuplicateOrder => write_tag(writer, WireTag(4_u8)),
        OperatorFault::Interrupted => write_tag(writer, WireTag(5_u8)),
        OperatorFault::NoColumnNamed(inner) => {
            write_tag(writer, WireTag(6_u8));
            write_str(writer, WireStr(inner.name.as_ref()));
            enc_shape(writer, &inner.shape);
        }
        OperatorFault::InvalidPattern(inner) => {
            write_tag(writer, WireTag(7_u8));
            write_str(writer, WireStr(inner.pattern.as_ref()));
            write_str(writer, WireStr(inner.reason.as_ref()));
        }
        OperatorFault::InvalidSourceMatchSpan => write_tag(writer, WireTag(8_u8)),
        OperatorFault::InvalidSpan => write_tag(writer, WireTag(9_u8)),
        OperatorFault::InvalidSpanBounds => write_tag(writer, WireTag(10_u8)),
        OperatorFault::MissingCapture(name) => {
            write_tag(writer, WireTag(11_u8));
            write_str(writer, WireStr(name.as_ref().as_ref()));
        }
        OperatorFault::MissingInput => write_tag(writer, WireTag(12_u8)),
        OperatorFault::NoSuchColumn { index } => {
            write_tag(writer, WireTag(13_u8));
            write_u32(writer, WireU32(u32::from(*index)));
        }
        OperatorFault::NotALattice => write_tag(writer, WireTag(14_u8)),
        OperatorFault::NotRun => write_tag(writer, WireTag(15_u8)),
        OperatorFault::RenderRefused { refusal } => {
            write_tag(writer, WireTag(16_u8));
            write_str(writer, WireStr(refusal.as_ref()));
        }
        OperatorFault::ShapeMismatch => write_tag(writer, WireTag(17_u8)),
        OperatorFault::Unbound => write_tag(writer, WireTag(18_u8)),
        OperatorFault::Fill(msg) => {
            write_tag(writer, WireTag(19_u8));
            write_str(writer, WireStr(msg.as_ref()));
        }
        OperatorFault::UnboundCaptureFile => write_tag(writer, WireTag(20_u8)),
        OperatorFault::UnboundCaptureText => write_tag(writer, WireTag(21_u8)),
        OperatorFault::UnboundKey => write_tag(writer, WireTag(22_u8)),
        OperatorFault::UnsupportedRender(inner) => {
            write_tag(writer, WireTag(23_u8));
            write_str(writer, WireStr(inner.context.as_ref()));
            write_u8(writer, WireU8(u8::from(inner.reason)));
        }
        OperatorFault::Withheld(token) => {
            write_tag(writer, WireTag(24_u8));
            write_u32(writer, WireU32(u32::from(*token)));
        }
        OperatorFault::WrongBinding => write_tag(writer, WireTag(25_u8)),
        OperatorFault::WrongOperation => write_tag(writer, WireTag(26_u8)),
        OperatorFault::WrongTest => write_tag(writer, WireTag(27_u8)),
    }
}

/// Read an [`OperatorFault`].
pub(crate) fn dec_fault(reader: &mut WireReader<'_>) -> Result<OperatorFault, PackDecodeFault> {
    match read_tag(reader)?.0 {
        0_u8 => Ok(OperatorFault::SourceNotText),
        1_u8 => Ok(OperatorFault::LiteralRowWidth),
        2_u8 => Ok(OperatorFault::MissingDfsOrder),
        3_u8 => Ok(OperatorFault::DuplicateDfsOrder),
        4_u8 => Ok(OperatorFault::DuplicateOrder),
        5_u8 => Ok(OperatorFault::Interrupted),
        6_u8 => Ok(OperatorFault::NoColumnNamed(Box::new(NoColumnNamedFault {
            name: ColumnName::from(read_string(reader)?.0),
            shape: dec_shape(reader)?,
        }))),
        7_u8 => Ok(OperatorFault::InvalidPattern(Box::new(
            InvalidPatternFault {
                pattern: LiteralText::from(read_string(reader)?.0),
                reason: RegexReason::from(read_string(reader)?.0),
            },
        ))),
        8_u8 => Ok(OperatorFault::InvalidSourceMatchSpan),
        9_u8 => Ok(OperatorFault::InvalidSpan),
        10_u8 => Ok(OperatorFault::InvalidSpanBounds),
        11_u8 => Ok(OperatorFault::MissingCapture(Box::new(LiteralText::from(
            read_string(reader)?.0,
        )))),
        12_u8 => Ok(OperatorFault::MissingInput),
        13_u8 => Ok(OperatorFault::NoSuchColumn {
            index: ColumnNumber::from(read_u32(reader)?.0),
        }),
        14_u8 => Ok(OperatorFault::NotALattice),
        15_u8 => Ok(OperatorFault::NotRun),
        16_u8 => Ok(OperatorFault::RenderRefused {
            refusal: RenderRefusal::from(read_string(reader)?.0),
        }),
        17_u8 => Ok(OperatorFault::ShapeMismatch),
        18_u8 => Ok(OperatorFault::Unbound),
        19_u8 => Ok(OperatorFault::Fill(FillMessage::from(
            read_string(reader)?.0,
        ))),
        20_u8 => Ok(OperatorFault::UnboundCaptureFile),
        21_u8 => Ok(OperatorFault::UnboundCaptureText),
        22_u8 => Ok(OperatorFault::UnboundKey),
        23_u8 => Ok(OperatorFault::UnsupportedRender(Box::new(
            UnsupportedRenderFault {
                context: RenderContext::from(read_string(reader)?.0),
                reason: RenderReason::from(read_u8(reader)?.0),
            },
        ))),
        24_u8 => Ok(OperatorFault::Withheld(WithheldInput::from(
            read_u32(reader)?.0,
        ))),
        25_u8 => Ok(OperatorFault::WrongBinding),
        26_u8 => Ok(OperatorFault::WrongOperation),
        27_u8 => Ok(OperatorFault::WrongTest),
        _ => Err(PackDecodeFault::InvalidPayload),
    }
}

/// Write a [`PlanConstant`].
pub(crate) fn enc_constant(writer: &mut WireWriter, constant: &PlanConstant) {
    match constant {
        PlanConstant::Text(lit) => {
            write_tag(writer, WireTag(0_u8));
            write_str(writer, WireStr(lit.as_ref()));
        }
        PlanConstant::Number(PlanNumber::Whole(num)) => {
            write_tag(writer, WireTag(1_u8));
            write_i64(writer, WireI64(i64::from(*num)));
        }
        PlanConstant::Number(PlanNumber::Fraction(frac)) => {
            write_tag(writer, WireTag(2_u8));
            write_u64_fixed(writer, WireU64(u64::from(*frac)));
        }
        PlanConstant::List(items) => {
            write_tag(writer, WireTag(3_u8));
            write_slice(writer, items, enc_constant);
        }
        PlanConstant::Map(entries) => {
            write_tag(writer, WireTag(4_u8));
            write_slice(writer, entries, |buf, entry| {
                write_str(buf, WireStr(entry.key.as_ref()));
                enc_constant(buf, &entry.value);
            });
        }
        PlanConstant::Absent => write_tag(writer, WireTag(5_u8)),
    }
}

/// Read a [`PlanConstant`] with bounded nesting depth.
pub(crate) fn dec_constant(reader: &mut WireReader<'_>) -> Result<PlanConstant, PackDecodeFault> {
    dec_constant_depth(reader, WireDepth(0_u8))
}

/// Recursive helper for [`dec_constant`].
fn dec_constant_depth(
    reader: &mut WireReader<'_>,
    depth: WireDepth,
) -> Result<PlanConstant, PackDecodeFault> {
    let next = descend_depth(depth)?;
    match read_tag(reader)?.0 {
        0_u8 => Ok(PlanConstant::Text(LiteralText::from(
            read_string(reader)?.0,
        ))),
        1_u8 => Ok(PlanConstant::Number(PlanNumber::Whole(WholeNumber::from(
            read_i64(reader)?.0,
        )))),
        2_u8 => Ok(PlanConstant::Number(PlanNumber::Fraction(
            FractionNumber::from(read_u64_fixed(reader)?.0),
        ))),
        3_u8 => Ok(PlanConstant::List(read_vec(reader, |cur| {
            dec_constant_depth(cur, next)
        })?)),
        4_u8 => Ok(PlanConstant::Map(read_vec(reader, |cur| {
            let key = ConstantEntryKey::from(read_string(cur)?.0);
            let value = dec_constant_depth(cur, next)?;
            Ok(ConstantEntry { key, value })
        })?)),
        5_u8 => Ok(PlanConstant::Absent),
        _ => Err(PackDecodeFault::InvalidPayload),
    }
}

/// Write a [`SourceAlias`].
pub(crate) fn enc_alias(writer: &mut WireWriter, alias: &SourceAlias) {
    match alias {
        SourceAlias::Unwritten => write_tag(writer, WireTag(0_u8)),
        SourceAlias::Written(name) => {
            write_tag(writer, WireTag(1_u8));
            let text = String::from(name.clone());
            write_str(writer, WireStr(text.as_str()));
        }
    }
}

/// Read a [`SourceAlias`].
pub(crate) fn dec_alias(reader: &mut WireReader<'_>) -> Result<SourceAlias, PackDecodeFault> {
    match read_tag(reader)?.0 {
        0_u8 => Ok(SourceAlias::Unwritten),
        1_u8 => Ok(SourceAlias::Written(AliasName::from(
            read_string(reader)?.0,
        ))),
        _ => Err(PackDecodeFault::InvalidPayload),
    }
}

/// Write a [`PlanExpression`].
pub(crate) fn enc_expr(writer: &mut WireWriter, expr: &PlanExpression) {
    match expr {
        PlanExpression::And(pair) => {
            write_tag(writer, WireTag(0_u8));
            enc_expr(writer, &pair.left);
            enc_expr(writer, &pair.right);
        }
        PlanExpression::Call(call) => {
            write_tag(writer, WireTag(1_u8));
            enc_function(writer, call.function);
            write_slice(writer, &call.arguments, enc_expr);
        }
        PlanExpression::Column(col) => {
            write_tag(writer, WireTag(2_u8));
            write_str(writer, WireStr(col.column.as_ref()));
            enc_alias(writer, &col.alias);
        }
        PlanExpression::Compare(cmp) => {
            write_tag(writer, WireTag(3_u8));
            enc_comparator(writer, cmp.comparator);
            enc_expr(writer, &cmp.left);
            enc_expr(writer, &cmp.right);
        }
        PlanExpression::In(pair) => {
            write_tag(writer, WireTag(4_u8));
            enc_expr(writer, &pair.left);
            enc_expr(writer, &pair.right);
        }
        PlanExpression::List(items) => {
            write_tag(writer, WireTag(5_u8));
            write_slice(writer, items, enc_expr);
        }
        PlanExpression::Literal(constant) => {
            write_tag(writer, WireTag(6_u8));
            enc_constant(writer, constant);
        }
        PlanExpression::Not(inner) => {
            write_tag(writer, WireTag(7_u8));
            enc_expr(writer, inner);
        }
        PlanExpression::NotIn(pair) => {
            write_tag(writer, WireTag(8_u8));
            enc_expr(writer, &pair.left);
            enc_expr(writer, &pair.right);
        }
        PlanExpression::Number(PlanNumber::Whole(num)) => {
            write_tag(writer, WireTag(9_u8));
            write_i64(writer, WireI64(i64::from(*num)));
        }
        PlanExpression::Number(PlanNumber::Fraction(bits)) => {
            write_tag(writer, WireTag(10_u8));
            write_u64_fixed(writer, WireU64(u64::from(*bits)));
        }
        PlanExpression::Or(pair) => {
            write_tag(writer, WireTag(11_u8));
            enc_expr(writer, &pair.left);
            enc_expr(writer, &pair.right);
        }
    }
}

/// Read a [`PlanExpression`] with bounded nesting depth.
pub(crate) fn dec_expr(reader: &mut WireReader<'_>) -> Result<PlanExpression, PackDecodeFault> {
    dec_expr_depth(reader, WireDepth(0_u8))
}

/// Recursive helper for [`dec_expr`].
fn dec_expr_depth(
    reader: &mut WireReader<'_>,
    depth: WireDepth,
) -> Result<PlanExpression, PackDecodeFault> {
    let next = descend_depth(depth)?;
    match read_tag(reader)?.0 {
        0_u8 => Ok(PlanExpression::And(ExpressionPair {
            left: Box::new(dec_expr_depth(reader, next)?),
            right: Box::new(dec_expr_depth(reader, next)?),
        })),
        1_u8 => Ok(PlanExpression::Call(FunctionCall {
            function: dec_function(reader)?,
            arguments: read_vec(reader, |cur| dec_expr_depth(cur, next))?,
        })),
        2_u8 => Ok(PlanExpression::Column(ExpressionColumn {
            column: ColumnName::from(read_string(reader)?.0),
            alias: dec_alias(reader)?,
        })),
        3_u8 => Ok(PlanExpression::Compare(RowComparison {
            comparator: dec_comparator(reader)?,
            left: Box::new(dec_expr_depth(reader, next)?),
            right: Box::new(dec_expr_depth(reader, next)?),
        })),
        4_u8 => Ok(PlanExpression::In(ExpressionPair {
            left: Box::new(dec_expr_depth(reader, next)?),
            right: Box::new(dec_expr_depth(reader, next)?),
        })),
        5_u8 => Ok(PlanExpression::List(read_vec(reader, |cur| {
            dec_expr_depth(cur, next)
        })?)),
        6_u8 => Ok(PlanExpression::Literal(dec_constant(reader)?)),
        7_u8 => Ok(PlanExpression::Not(Box::new(dec_expr_depth(reader, next)?))),
        8_u8 => Ok(PlanExpression::NotIn(ExpressionPair {
            left: Box::new(dec_expr_depth(reader, next)?),
            right: Box::new(dec_expr_depth(reader, next)?),
        })),
        9_u8 => Ok(PlanExpression::Number(PlanNumber::Whole(
            WholeNumber::from(read_i64(reader)?.0),
        ))),
        10_u8 => Ok(PlanExpression::Number(PlanNumber::Fraction(
            FractionNumber::from(read_u64_fixed(reader)?.0),
        ))),
        11_u8 => Ok(PlanExpression::Or(ExpressionPair {
            left: Box::new(dec_expr_depth(reader, next)?),
            right: Box::new(dec_expr_depth(reader, next)?),
        })),
        _ => Err(PackDecodeFault::InvalidPayload),
    }
}
