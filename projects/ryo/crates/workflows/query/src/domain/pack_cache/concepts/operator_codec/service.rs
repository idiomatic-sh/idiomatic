//! Direct binary wire encoding and fail-closed decoding for primitive operator, table, and
//! relation types.

use super::super::super::types::PackDecodeFault;
use super::super::pack_relations::interface::PackRelationsServicePort;
use super::super::pack_wire::interface::PackWireServicePort;
use super::super::pack_wire::types::{
    WireBytes, WireDepth, WireI64, WireLen, WireOwnedBytes, WireStr, WireTag, WireU8, WireU16,
    WireU32, WireU64,
};
use super::interface::OperatorCodecServicePort;
use crate::domain::pack_cache::types::PackFrameFault;
use crate::domain::pack_cache::types::PackRelationLookup;
use instrumentation::Instruments;
use ryo_operators::compare::types::{
    AliasName, Comparator, ConstantEntry, ConstantEntryKey, ExpressionColumn, ExpressionPair,
    FractionNumber, Function, FunctionCall, LiteralText, PlanConstant, PlanExpression, PlanNumber,
    RegexReason, RowComparison, SourceAlias, WholeNumber,
};
use ryo_operators::operands::types::ExistsMark;
use ryo_operators::operator_catalog::errors::{
    FillMessage, InvalidPatternFault, NoColumnNamedFault, OperatorFault, RenderContext,
    RenderReason, RenderRefusal, UnsupportedRenderFault, WithheldInput,
};
use ryo_operators::operator_catalog::types::OperatorName;
use ryo_operators::steps::types::StepNumber;
use ryo_relations::catalog::types::Relation;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{CellKind, ColumnName, Count, ShapeColumn};
use ryo_tree::tree_read::types::Presence;
use std::sync::Arc;

/// [`OperatorCodecServicePort`] implementation bound to the load recorder and pack format.
#[derive(Debug)]
pub(super) struct OperatorCodecService<I, OperatorWireFormat> {
    /// Recorder supplied by the composition root.
    instruments: I,
    /// Wire format.
    format: OperatorWireFormat,
}
/// Wire format.
pub(super) struct OperatorWireFormat<W, C> {
    /// Binary representation and checked cursor operations.
    wire: W,
    /// Shared catalog defining the persisted relation ordinals.
    catalog: Arc<C>,
}

impl<W: Clone, C, I: Clone> Clone for OperatorCodecService<I, OperatorWireFormat<W, C>> {
    fn clone(&self) -> Self {
        Self {
            instruments: self.instruments.clone(),
            format: OperatorWireFormat {
                wire: self.format.wire.clone(),
                catalog: Arc::clone(&self.format.catalog),
            },
        }
    }
}

impl<W: PackWireServicePort<Instruments = I>, C: PackRelationsServicePort, I: Instruments>
    OperatorCodecService<I, OperatorWireFormat<W, C>>
{
    /// Bind the dependencies once for all groups.
    pub(super) fn new(wire: W, catalog: C, instruments: I) -> Self {
        Self {
            instruments,
            format: OperatorWireFormat {
                wire,
                catalog: Arc::new(catalog),
            },
        }
    }

    /// Recursive helper for [`Self::dec_constant`].
    fn dec_constant_depth(
        &self,
        unread: &mut WireBytes<'_>,
        depth: WireDepth,
    ) -> Result<PlanConstant, PackDecodeFault> {
        let wire = &self.format.wire;
        let next = wire.descend_depth(depth)?;
        match wire.read_tag(unread)?.0 {
            0_u8 => Ok(PlanConstant::Text(LiteralText::from(
                wire.read_string(unread)?.0,
            ))),
            1_u8 => Ok(PlanConstant::Number(PlanNumber::Whole(WholeNumber::from(
                wire.read_i64(unread)?.0,
            )))),
            2_u8 => Ok(PlanConstant::Number(PlanNumber::Fraction(
                FractionNumber::from(wire.read_u64_fixed(unread)?.0),
            ))),
            3_u8 => {
                let header = wire.read_vec_header(unread)?;
                let mut items = Vec::with_capacity(header.prealloc.0);
                for _ in 0..header.count.0 {
                    items.push(self.dec_constant_depth(unread, next)?);
                }
                Ok(PlanConstant::List(items))
            }
            4_u8 => {
                let header = wire.read_vec_header(unread)?;
                let mut entries = Vec::with_capacity(header.prealloc.0);
                for _ in 0..header.count.0 {
                    let key = ConstantEntryKey::from(wire.read_string(unread)?.0);
                    let value = self.dec_constant_depth(unread, next)?;
                    entries.push(ConstantEntry { key, value });
                }
                Ok(PlanConstant::Map(entries))
            }
            5_u8 => Ok(PlanConstant::Absent),
            _ => Err(PackDecodeFault::InvalidPayload),
        }
    }

    /// Recursive helper for [`Self::dec_expr`].
    fn dec_expr_depth(
        &self,
        unread: &mut WireBytes<'_>,
        depth: WireDepth,
    ) -> Result<PlanExpression, PackDecodeFault> {
        let wire = &self.format.wire;
        let next = wire.descend_depth(depth)?;
        match wire.read_tag(unread)?.0 {
            0_u8 => Ok(PlanExpression::And(ExpressionPair {
                left: Box::new(self.dec_expr_depth(unread, next)?),
                right: Box::new(self.dec_expr_depth(unread, next)?),
            })),
            1_u8 => {
                let function = self.dec_function(unread)?;
                let header = wire.read_vec_header(unread)?;
                let mut arguments = Vec::with_capacity(header.prealloc.0);
                for _ in 0..header.count.0 {
                    arguments.push(self.dec_expr_depth(unread, next)?);
                }
                Ok(PlanExpression::Call(FunctionCall {
                    function,
                    arguments,
                }))
            }
            2_u8 => Ok(PlanExpression::Column(ExpressionColumn {
                column: ColumnName::from(wire.read_string(unread)?.0),
                alias: self.dec_alias(unread)?,
            })),
            3_u8 => Ok(PlanExpression::Compare(RowComparison {
                comparator: self.dec_comparator(unread)?,
                left: Box::new(self.dec_expr_depth(unread, next)?),
                right: Box::new(self.dec_expr_depth(unread, next)?),
            })),
            4_u8 => Ok(PlanExpression::In(ExpressionPair {
                left: Box::new(self.dec_expr_depth(unread, next)?),
                right: Box::new(self.dec_expr_depth(unread, next)?),
            })),
            5_u8 => {
                let header = wire.read_vec_header(unread)?;
                let mut items = Vec::with_capacity(header.prealloc.0);
                for _ in 0..header.count.0 {
                    items.push(self.dec_expr_depth(unread, next)?);
                }
                Ok(PlanExpression::List(items))
            }
            6_u8 => Ok(PlanExpression::Literal(self.dec_constant(unread)?)),
            7_u8 => Ok(PlanExpression::Not(Box::new(
                self.dec_expr_depth(unread, next)?,
            ))),
            8_u8 => Ok(PlanExpression::NotIn(ExpressionPair {
                left: Box::new(self.dec_expr_depth(unread, next)?),
                right: Box::new(self.dec_expr_depth(unread, next)?),
            })),
            9_u8 => Ok(PlanExpression::Number(PlanNumber::Whole(
                WholeNumber::from(wire.read_i64(unread)?.0),
            ))),
            10_u8 => Ok(PlanExpression::Number(PlanNumber::Fraction(
                FractionNumber::from(wire.read_u64_fixed(unread)?.0),
            ))),
            11_u8 => Ok(PlanExpression::Or(ExpressionPair {
                left: Box::new(self.dec_expr_depth(unread, next)?),
                right: Box::new(self.dec_expr_depth(unread, next)?),
            })),
            _ => Err(PackDecodeFault::InvalidPayload),
        }
    }
}

impl<W: PackWireServicePort<Instruments = I>, C: PackRelationsServicePort, I: Instruments>
    OperatorCodecServicePort for OperatorCodecService<I, OperatorWireFormat<W, C>>
{
    type Instruments = I;

    fn enc_step(&self, encoded: &mut WireOwnedBytes, step: StepNumber) {
        self.format.wire.write_u64(
            encoded,
            WireU64(u64::try_from(usize::from(step)).unwrap_or(u64::MAX)),
        );
    }

    fn dec_step(&self, unread: &mut WireBytes<'_>) -> Result<StepNumber, PackDecodeFault> {
        let raw = self.format.wire.read_u64(unread)?;
        usize::try_from(raw.0)
            .map(StepNumber::from)
            .map_err(|_err| PackDecodeFault::InvalidDomain)
    }

    fn enc_count(&self, encoded: &mut WireOwnedBytes, count: Count) {
        self.format.wire.write_u64(
            encoded,
            WireU64(u64::try_from(usize::from(count)).unwrap_or(u64::MAX)),
        );
    }

    fn dec_count(&self, unread: &mut WireBytes<'_>) -> Result<Count, PackDecodeFault> {
        let raw = self.format.wire.read_u64(unread)?;
        usize::try_from(raw.0)
            .map(Count::from)
            .map_err(|_err| PackDecodeFault::InvalidDomain)
    }

    fn enc_presence(&self, encoded: &mut WireOwnedBytes, flag: Presence) {
        let tag = match flag {
            Presence::Absent => 0_u8,
            Presence::Present => 1_u8,
        };
        self.format.wire.write_tag(encoded, WireTag(tag));
    }

    fn dec_presence(&self, unread: &mut WireBytes<'_>) -> Result<Presence, PackDecodeFault> {
        match self.format.wire.read_tag(unread)?.0 {
            0_u8 => Ok(Presence::Absent),
            1_u8 => Ok(Presence::Present),
            _ => Err(PackDecodeFault::InvalidPayload),
        }
    }

    fn enc_cell_kind(&self, encoded: &mut WireOwnedBytes, kind: CellKind) {
        let tag = match kind {
            CellKind::Node => 0_u8,
            CellKind::Symbol => 1_u8,
            CellKind::File => 2_u8,
            CellKind::Span => 3_u8,
            CellKind::Number => 4_u8,
            CellKind::Flag => 5_u8,
        };
        self.format.wire.write_tag(encoded, WireTag(tag));
    }

    fn dec_cell_kind(&self, unread: &mut WireBytes<'_>) -> Result<CellKind, PackDecodeFault> {
        match self.format.wire.read_tag(unread)?.0 {
            0_u8 => Ok(CellKind::Node),
            1_u8 => Ok(CellKind::Symbol),
            2_u8 => Ok(CellKind::File),
            3_u8 => Ok(CellKind::Span),
            4_u8 => Ok(CellKind::Number),
            5_u8 => Ok(CellKind::Flag),
            _ => Err(PackDecodeFault::InvalidPayload),
        }
    }

    fn enc_shapes(&self, encoded: &mut WireOwnedBytes, shapes: &[Shape]) {
        self.instruments.measure(
            concat!(module_path!(), stringify!(::enc_shapes)).into(),
            || {
                self.format.wire.write_len(encoded, WireLen(shapes.len()));
                for item in shapes {
                    self.enc_shape(encoded, item);
                }
            },
        );
    }

    fn enc_shape(&self, encoded: &mut WireOwnedBytes, shape: &Shape) {
        let wire = &self.format.wire;
        let cols = Shape::as_ref(shape);
        wire.write_len(encoded, WireLen(cols.len()));
        for col in cols {
            wire.write_str(encoded, WireStr(col.name.as_ref()));
            self.enc_cell_kind(encoded, col.kind);
        }
    }

    fn dec_shape(&self, unread: &mut WireBytes<'_>) -> Result<Shape, PackDecodeFault> {
        let wire = &self.format.wire;
        let header = wire.read_vec_header(unread)?;
        let mut cols = Vec::with_capacity(header.prealloc.0);
        for _ in 0..header.count.0 {
            let name = ColumnName::from(wire.read_string(unread)?.0);
            let kind = self.dec_cell_kind(unread)?;
            cols.push(ShapeColumn { name, kind });
        }
        Ok(Shape::from(cols))
    }

    fn enc_relation(
        &self,
        encoded: &mut WireOwnedBytes,
        relation: Relation,
    ) -> Result<(), PackFrameFault> {
        let catalog = &self.format.catalog;
        let ordinal = catalog.ordinal(relation);
        let idx =
            u16::try_from(usize::from(ordinal)).map_err(|_err| PackFrameFault::InvalidOrdinal)?;
        if catalog.relation_at(ordinal) != PackRelationLookup::Found(relation) {
            return Err(PackFrameFault::InvalidOrdinal);
        }
        self.format.wire.write_u16(encoded, WireU16(idx));
        Ok(())
    }

    fn dec_relation(&self, unread: &mut WireBytes<'_>) -> Result<Relation, PackDecodeFault> {
        let catalog = &self.format.catalog;
        let idx = self.format.wire.read_u16(unread)?.0;
        let ordinal = Count::from(usize::from(idx));
        Option::from(catalog.relation_at(ordinal))
            .filter(|relation| catalog.ordinal(*relation) == ordinal)
            .ok_or(PackDecodeFault::InvalidDomain)
    }

    fn enc_comparator(&self, encoded: &mut WireOwnedBytes, op: Comparator) {
        let tag = match op {
            Comparator::Equal => 0_u8,
            Comparator::NotEqual => 1_u8,
            Comparator::Less => 2_u8,
            Comparator::LessOrEqual => 3_u8,
            Comparator::Greater => 4_u8,
            Comparator::GreaterOrEqual => 5_u8,
        };
        self.format.wire.write_tag(encoded, WireTag(tag));
    }

    fn dec_comparator(&self, unread: &mut WireBytes<'_>) -> Result<Comparator, PackDecodeFault> {
        match self.format.wire.read_tag(unread)?.0 {
            0_u8 => Ok(Comparator::Equal),
            1_u8 => Ok(Comparator::NotEqual),
            2_u8 => Ok(Comparator::Less),
            3_u8 => Ok(Comparator::LessOrEqual),
            4_u8 => Ok(Comparator::Greater),
            5_u8 => Ok(Comparator::GreaterOrEqual),
            _ => Err(PackDecodeFault::InvalidPayload),
        }
    }

    fn enc_function(&self, encoded: &mut WireOwnedBytes, func: Function) {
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
        self.format.wire.write_tag(encoded, WireTag(tag));
    }

    fn dec_function(&self, unread: &mut WireBytes<'_>) -> Result<Function, PackDecodeFault> {
        match self.format.wire.read_tag(unread)?.0 {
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

    fn enc_operator_name(&self, encoded: &mut WireOwnedBytes, name: OperatorName) {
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
        self.format.wire.write_tag(encoded, WireTag(tag));
    }

    fn dec_operator_name(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<OperatorName, PackDecodeFault> {
        match self.format.wire.read_tag(unread)?.0 {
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

    fn enc_exists_mark(&self, encoded: &mut WireOwnedBytes, mark: ExistsMark) {
        let tag = match mark {
            ExistsMark::Unmarked => 0_u8,
            ExistsMark::Marked => 1_u8,
        };
        self.format.wire.write_tag(encoded, WireTag(tag));
    }

    fn dec_exists_mark(&self, unread: &mut WireBytes<'_>) -> Result<ExistsMark, PackDecodeFault> {
        match self.format.wire.read_tag(unread)?.0 {
            0_u8 => Ok(ExistsMark::Unmarked),
            1_u8 => Ok(ExistsMark::Marked),
            _ => Err(PackDecodeFault::InvalidPayload),
        }
    }

    fn enc_fault(&self, encoded: &mut WireOwnedBytes, fault: &OperatorFault) {
        let wire = &self.format.wire;
        match fault {
            OperatorFault::SourceNotText => wire.write_tag(encoded, WireTag(0_u8)),
            OperatorFault::LiteralRowWidth => wire.write_tag(encoded, WireTag(1_u8)),
            OperatorFault::MissingDfsOrder => wire.write_tag(encoded, WireTag(2_u8)),
            OperatorFault::DuplicateDfsOrder => wire.write_tag(encoded, WireTag(3_u8)),
            OperatorFault::DuplicateOrder => wire.write_tag(encoded, WireTag(4_u8)),
            OperatorFault::Interrupted => wire.write_tag(encoded, WireTag(5_u8)),
            OperatorFault::NoColumnNamed(inner) => {
                wire.write_tag(encoded, WireTag(6_u8));
                wire.write_str(encoded, WireStr(inner.name.as_ref()));
                self.enc_shape(encoded, &inner.shape);
            }
            OperatorFault::InvalidPattern(inner) => {
                wire.write_tag(encoded, WireTag(7_u8));
                wire.write_str(encoded, WireStr(inner.pattern.as_ref()));
                wire.write_str(encoded, WireStr(inner.reason.as_ref()));
            }
            OperatorFault::InvalidSourceMatchSpan => wire.write_tag(encoded, WireTag(8_u8)),
            OperatorFault::InvalidSpan => wire.write_tag(encoded, WireTag(9_u8)),
            OperatorFault::InvalidSpanBounds => wire.write_tag(encoded, WireTag(10_u8)),
            OperatorFault::MissingCapture(name) => {
                wire.write_tag(encoded, WireTag(11_u8));
                wire.write_str(encoded, WireStr(name.as_ref().as_ref()));
            }
            OperatorFault::MissingInput => wire.write_tag(encoded, WireTag(12_u8)),
            OperatorFault::NoSuchColumn { index } => {
                wire.write_tag(encoded, WireTag(13_u8));
                wire.write_u32(encoded, WireU32(u32::from(*index)));
            }
            OperatorFault::NotALattice => wire.write_tag(encoded, WireTag(14_u8)),
            OperatorFault::NotRun => wire.write_tag(encoded, WireTag(15_u8)),
            OperatorFault::RenderRefused { refusal } => {
                wire.write_tag(encoded, WireTag(16_u8));
                wire.write_str(encoded, WireStr(refusal.as_ref()));
            }
            OperatorFault::ShapeMismatch => wire.write_tag(encoded, WireTag(17_u8)),
            OperatorFault::Unbound => wire.write_tag(encoded, WireTag(18_u8)),
            OperatorFault::Fill(msg) => {
                wire.write_tag(encoded, WireTag(19_u8));
                wire.write_str(encoded, WireStr(msg.as_ref()));
            }
            OperatorFault::UnboundCaptureFile => wire.write_tag(encoded, WireTag(20_u8)),
            OperatorFault::UnboundCaptureText => wire.write_tag(encoded, WireTag(21_u8)),
            OperatorFault::UnboundKey => wire.write_tag(encoded, WireTag(22_u8)),
            OperatorFault::UnsupportedRender(inner) => {
                wire.write_tag(encoded, WireTag(23_u8));
                wire.write_str(encoded, WireStr(inner.context.as_ref()));
                wire.write_u8(encoded, WireU8(u8::from(inner.reason)));
            }
            OperatorFault::Withheld(token) => {
                wire.write_tag(encoded, WireTag(24_u8));
                wire.write_u32(encoded, WireU32(u32::from(*token)));
            }
            OperatorFault::WrongBinding => wire.write_tag(encoded, WireTag(25_u8)),
            OperatorFault::WrongOperation => wire.write_tag(encoded, WireTag(26_u8)),
            OperatorFault::WrongTest => wire.write_tag(encoded, WireTag(27_u8)),
        }
    }

    fn dec_fault(&self, unread: &mut WireBytes<'_>) -> Result<OperatorFault, PackDecodeFault> {
        let wire = &self.format.wire;
        match wire.read_tag(unread)?.0 {
            0_u8 => Ok(OperatorFault::SourceNotText),
            1_u8 => Ok(OperatorFault::LiteralRowWidth),
            2_u8 => Ok(OperatorFault::MissingDfsOrder),
            3_u8 => Ok(OperatorFault::DuplicateDfsOrder),
            4_u8 => Ok(OperatorFault::DuplicateOrder),
            5_u8 => Ok(OperatorFault::Interrupted),
            6_u8 => Ok(OperatorFault::NoColumnNamed(Box::new(NoColumnNamedFault {
                name: ColumnName::from(wire.read_string(unread)?.0),
                shape: self.dec_shape(unread)?,
            }))),
            7_u8 => Ok(OperatorFault::InvalidPattern(Box::new(
                InvalidPatternFault {
                    pattern: LiteralText::from(wire.read_string(unread)?.0),
                    reason: RegexReason::from(wire.read_string(unread)?.0),
                },
            ))),
            8_u8 => Ok(OperatorFault::InvalidSourceMatchSpan),
            9_u8 => Ok(OperatorFault::InvalidSpan),
            10_u8 => Ok(OperatorFault::InvalidSpanBounds),
            11_u8 => Ok(OperatorFault::MissingCapture(Box::new(LiteralText::from(
                wire.read_string(unread)?.0,
            )))),
            12_u8 => Ok(OperatorFault::MissingInput),
            13_u8 => Ok(OperatorFault::NoSuchColumn {
                index: ColumnNumber::from(wire.read_u32(unread)?.0),
            }),
            14_u8 => Ok(OperatorFault::NotALattice),
            15_u8 => Ok(OperatorFault::NotRun),
            16_u8 => Ok(OperatorFault::RenderRefused {
                refusal: RenderRefusal::from(wire.read_string(unread)?.0),
            }),
            17_u8 => Ok(OperatorFault::ShapeMismatch),
            18_u8 => Ok(OperatorFault::Unbound),
            19_u8 => Ok(OperatorFault::Fill(FillMessage::from(
                wire.read_string(unread)?.0,
            ))),
            20_u8 => Ok(OperatorFault::UnboundCaptureFile),
            21_u8 => Ok(OperatorFault::UnboundCaptureText),
            22_u8 => Ok(OperatorFault::UnboundKey),
            23_u8 => Ok(OperatorFault::UnsupportedRender(Box::new(
                UnsupportedRenderFault {
                    context: RenderContext::from(wire.read_string(unread)?.0),
                    reason: RenderReason::from(wire.read_u8(unread)?.0),
                },
            ))),
            24_u8 => Ok(OperatorFault::Withheld(WithheldInput::from(
                wire.read_u32(unread)?.0,
            ))),
            25_u8 => Ok(OperatorFault::WrongBinding),
            26_u8 => Ok(OperatorFault::WrongOperation),
            27_u8 => Ok(OperatorFault::WrongTest),
            _ => Err(PackDecodeFault::InvalidPayload),
        }
    }

    fn enc_constant(&self, encoded: &mut WireOwnedBytes, constant: &PlanConstant) {
        let wire = &self.format.wire;
        match constant {
            PlanConstant::Text(lit) => {
                wire.write_tag(encoded, WireTag(0_u8));
                wire.write_str(encoded, WireStr(lit.as_ref()));
            }
            PlanConstant::Number(PlanNumber::Whole(num)) => {
                wire.write_tag(encoded, WireTag(1_u8));
                wire.write_i64(encoded, WireI64(i64::from(*num)));
            }
            PlanConstant::Number(PlanNumber::Fraction(frac)) => {
                wire.write_tag(encoded, WireTag(2_u8));
                wire.write_u64_fixed(encoded, WireU64(u64::from(*frac)));
            }
            PlanConstant::List(items) => {
                wire.write_tag(encoded, WireTag(3_u8));
                wire.write_len(encoded, WireLen(items.len()));
                for item in items {
                    self.enc_constant(encoded, item);
                }
            }
            PlanConstant::Map(entries) => {
                wire.write_tag(encoded, WireTag(4_u8));
                wire.write_len(encoded, WireLen(entries.len()));
                for entry in entries {
                    wire.write_str(encoded, WireStr(entry.key.as_ref()));
                    self.enc_constant(encoded, &entry.value);
                }
            }
            PlanConstant::Absent => wire.write_tag(encoded, WireTag(5_u8)),
        }
    }

    fn dec_constant(&self, unread: &mut WireBytes<'_>) -> Result<PlanConstant, PackDecodeFault> {
        self.dec_constant_depth(unread, WireDepth(0_u8))
    }

    fn enc_alias(&self, encoded: &mut WireOwnedBytes, alias: &SourceAlias) {
        let wire = &self.format.wire;
        match alias {
            SourceAlias::Unwritten => wire.write_tag(encoded, WireTag(0_u8)),
            SourceAlias::Written(name) => {
                wire.write_tag(encoded, WireTag(1_u8));
                let text = String::from(name.clone());
                wire.write_str(encoded, WireStr(text.as_str()));
            }
        }
    }

    fn dec_alias(&self, unread: &mut WireBytes<'_>) -> Result<SourceAlias, PackDecodeFault> {
        let wire = &self.format.wire;
        match wire.read_tag(unread)?.0 {
            0_u8 => Ok(SourceAlias::Unwritten),
            1_u8 => Ok(SourceAlias::Written(AliasName::from(
                wire.read_string(unread)?.0,
            ))),
            _ => Err(PackDecodeFault::InvalidPayload),
        }
    }

    fn enc_expr(&self, encoded: &mut WireOwnedBytes, expr: &PlanExpression) {
        let wire = &self.format.wire;
        match expr {
            PlanExpression::And(pair) => {
                wire.write_tag(encoded, WireTag(0_u8));
                self.enc_expr(encoded, &pair.left);
                self.enc_expr(encoded, &pair.right);
            }
            PlanExpression::Call(call) => {
                wire.write_tag(encoded, WireTag(1_u8));
                self.enc_function(encoded, call.function);
                wire.write_len(encoded, WireLen(call.arguments.len()));
                for item in &call.arguments {
                    self.enc_expr(encoded, item);
                }
            }
            PlanExpression::Column(col) => {
                wire.write_tag(encoded, WireTag(2_u8));
                wire.write_str(encoded, WireStr(col.column.as_ref()));
                self.enc_alias(encoded, &col.alias);
            }
            PlanExpression::Compare(cmp) => {
                wire.write_tag(encoded, WireTag(3_u8));
                self.enc_comparator(encoded, cmp.comparator);
                self.enc_expr(encoded, &cmp.left);
                self.enc_expr(encoded, &cmp.right);
            }
            PlanExpression::In(pair) => {
                wire.write_tag(encoded, WireTag(4_u8));
                self.enc_expr(encoded, &pair.left);
                self.enc_expr(encoded, &pair.right);
            }
            PlanExpression::List(items) => {
                wire.write_tag(encoded, WireTag(5_u8));
                wire.write_len(encoded, WireLen(items.len()));
                for item in items {
                    self.enc_expr(encoded, item);
                }
            }
            PlanExpression::Literal(constant) => {
                wire.write_tag(encoded, WireTag(6_u8));
                self.enc_constant(encoded, constant);
            }
            PlanExpression::Not(inner) => {
                wire.write_tag(encoded, WireTag(7_u8));
                self.enc_expr(encoded, inner);
            }
            PlanExpression::NotIn(pair) => {
                wire.write_tag(encoded, WireTag(8_u8));
                self.enc_expr(encoded, &pair.left);
                self.enc_expr(encoded, &pair.right);
            }
            PlanExpression::Number(PlanNumber::Whole(num)) => {
                wire.write_tag(encoded, WireTag(9_u8));
                wire.write_i64(encoded, WireI64(i64::from(*num)));
            }
            PlanExpression::Number(PlanNumber::Fraction(bits)) => {
                wire.write_tag(encoded, WireTag(10_u8));
                wire.write_u64_fixed(encoded, WireU64(u64::from(*bits)));
            }
            PlanExpression::Or(pair) => {
                wire.write_tag(encoded, WireTag(11_u8));
                self.enc_expr(encoded, &pair.left);
                self.enc_expr(encoded, &pair.right);
            }
        }
    }

    fn dec_expr(&self, unread: &mut WireBytes<'_>) -> Result<PlanExpression, PackDecodeFault> {
        self.dec_expr_depth(unread, WireDepth(0_u8))
    }
}
