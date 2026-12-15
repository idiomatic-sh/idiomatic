//! Direct binary wire encoding and fail-closed decoding for primitive operator, table, and
//! relation types.

use super::super::super::types::{PackDecodeFault, PackFrameFault};
use super::super::pack_wire::types::{
    WireBytes, WireDepth, WireI64, WireOwnedBytes, WireStr, WireTag, WireU8, WireU16, WireU32,
    WireU64,
};
use ryo_operators::{
    AliasName, Comparator, ConstantEntry, ConstantEntryKey, ExistsMark, ExpressionColumn,
    ExpressionPair, FillMessage, FractionNumber, Function, FunctionCall, InvalidPatternFault,
    LiteralText, NoColumnNamedFault, OperatorFault, OperatorName, PlanConstant, PlanExpression,
    PlanNumber, RegexReason, RenderContext, RenderReason, RenderRefusal, RowComparison,
    SourceAlias, StepNumber, UnsupportedRenderFault, WholeNumber, WithheldInput,
};
use ryo_relations::{catalog::interface::Catalog, catalog::types::Relation};
use ryo_table::table::{types::{CellKind, ColumnName, Count, ShapeColumn}, schema::{ColumnNumber, Shape}};
use ryo_tree::tree_read::types::Presence;

use super::super::pack_wire::service::PackWire;

/// Relation numbering shared by cache keys and persisted programs.
/// Each ordinal must fit in the pack format's 16-bit field and resolve back to its relation.
pub(in crate::outbound::load) trait PackRelations {
    /// Return the stable wire ordinal of this catalog relation.
    fn ordinal(&self, relation: Relation) -> Count;
    /// Resolve an ordinal or reject a value outside this catalog.
    fn relation_at(&self, ordinal: Count) -> Option<Relation>;
}

impl<C: Catalog> PackRelations for C {
    fn ordinal(&self, relation: Relation) -> Count {
        self.number_of(relation)
    }

    fn relation_at(&self, ordinal: Count) -> Option<Relation> {
        self.all().get(usize::from(ordinal)).copied()
    }
}

/// Binary wire codec for primitive operator, table, and relation types.
pub(in crate::outbound::load) trait OperatorCodec: Send + Sync {
    /// Recorder selected by the load factory.
    type Instruments: instrumentation::Instruments;
    /// Write a [`StepNumber`].
    fn enc_step(&self, encoded: &mut WireOwnedBytes, step: StepNumber);
    /// Read a [`StepNumber`].
    fn dec_step(&self, unread: &mut WireBytes<'_>) -> Result<StepNumber, PackDecodeFault>;
    /// Write a [`Count`].
    fn enc_count(&self, encoded: &mut WireOwnedBytes, count: Count);
    /// Read a [`Count`].
    fn dec_count(&self, unread: &mut WireBytes<'_>) -> Result<Count, PackDecodeFault>;
    /// Write a [`Presence`] flag.
    fn enc_presence(&self, encoded: &mut WireOwnedBytes, flag: Presence);
    /// Read a [`Presence`] flag.
    fn dec_presence(&self, unread: &mut WireBytes<'_>) -> Result<Presence, PackDecodeFault>;
    /// Write a [`CellKind`].
    fn enc_cell_kind(&self, encoded: &mut WireOwnedBytes, kind: CellKind);
    /// Read a [`CellKind`].
    fn dec_cell_kind(&self, unread: &mut WireBytes<'_>) -> Result<CellKind, PackDecodeFault>;
    /// Write the ordered shape pool for a prepared plan.
    fn enc_shapes(&self, encoded: &mut WireOwnedBytes, shapes: &[Shape]);
    /// Write a [`Shape`].
    fn enc_shape(&self, encoded: &mut WireOwnedBytes, shape: &Shape);
    /// Read a [`Shape`].
    fn dec_shape(&self, unread: &mut WireBytes<'_>) -> Result<Shape, PackDecodeFault>;
    /// Write a [`Relation`] by dense catalog ordinal.
    fn enc_relation(
        &self,
        encoded: &mut WireOwnedBytes,
        relation: Relation,
    ) -> Result<(), PackFrameFault>;
    /// Read a [`Relation`] with bounds-checked catalog lookup.
    fn dec_relation(&self, unread: &mut WireBytes<'_>) -> Result<Relation, PackDecodeFault>;
    /// Write a [`Comparator`].
    fn enc_comparator(&self, encoded: &mut WireOwnedBytes, op: Comparator);
    /// Read a [`Comparator`].
    fn dec_comparator(&self, unread: &mut WireBytes<'_>) -> Result<Comparator, PackDecodeFault>;
    /// Write a [`Function`].
    fn enc_function(&self, encoded: &mut WireOwnedBytes, func: Function);
    /// Read a [`Function`].
    fn dec_function(&self, unread: &mut WireBytes<'_>) -> Result<Function, PackDecodeFault>;
    /// Write an [`OperatorName`].
    fn enc_operator_name(&self, encoded: &mut WireOwnedBytes, name: OperatorName);
    /// Read an [`OperatorName`].
    fn dec_operator_name(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<OperatorName, PackDecodeFault>;
    /// Write an [`ExistsMark`].
    fn enc_exists_mark(&self, encoded: &mut WireOwnedBytes, mark: ExistsMark);
    /// Read an [`ExistsMark`].
    fn dec_exists_mark(&self, unread: &mut WireBytes<'_>) -> Result<ExistsMark, PackDecodeFault>;
    /// Write an [`OperatorFault`].
    fn enc_fault(&self, encoded: &mut WireOwnedBytes, fault: &OperatorFault);
    /// Read an [`OperatorFault`].
    fn dec_fault(&self, unread: &mut WireBytes<'_>) -> Result<OperatorFault, PackDecodeFault>;
    /// Write a [`PlanConstant`].
    fn enc_constant(&self, encoded: &mut WireOwnedBytes, constant: &PlanConstant);
    /// Read a [`PlanConstant`] with bounded nesting depth.
    fn dec_constant(&self, unread: &mut WireBytes<'_>) -> Result<PlanConstant, PackDecodeFault>;
    /// Write a [`SourceAlias`].
    fn enc_alias(&self, encoded: &mut WireOwnedBytes, alias: &SourceAlias);
    /// Read a [`SourceAlias`].
    fn dec_alias(&self, unread: &mut WireBytes<'_>) -> Result<SourceAlias, PackDecodeFault>;
    /// Write a [`PlanExpression`].
    fn enc_expr(&self, encoded: &mut WireOwnedBytes, expr: &PlanExpression);
    /// Read a [`PlanExpression`] with bounded nesting depth.
    fn dec_expr(&self, unread: &mut WireBytes<'_>) -> Result<PlanExpression, PackDecodeFault>;
}

/// [`OperatorCodec`] implementation bound to the load recorder and pack format.
#[derive(Debug, Clone)]
pub(in crate::outbound::load) struct OperatorCodecService<W, C, I> {
    /// Binary representation and checked cursor operations.
    wire: W,
    /// Catalog defining the persisted relation ordinals.
    catalog: C,
    /// Recorder supplied by the load factory.
    instruments: I,
}

impl<W: PackWire<Instruments = I>, C: PackRelations + Send + Sync, I: instrumentation::Instruments>
    OperatorCodecService<W, C, I>
{
    /// Bind the dependencies once for all groups.
    pub(in crate::outbound::load) const fn new(wire: W, catalog: C, instruments: I) -> Self {
        Self {
            wire,
            catalog,
            instruments,
        }
    }

    /// Recursive helper for [`Self::dec_constant`].
    fn dec_constant_depth(
        &self,
        unread: &mut WireBytes<'_>,
        depth: WireDepth,
    ) -> Result<PlanConstant, PackDecodeFault> {
        let next = self.wire.descend_depth(depth)?;
        match self.wire.read_tag(unread)?.0 {
            0_u8 => Ok(PlanConstant::Text(LiteralText::from(
                self.wire.read_string(unread)?.0,
            ))),
            1_u8 => Ok(PlanConstant::Number(PlanNumber::Whole(WholeNumber::from(
                self.wire.read_i64(unread)?.0,
            )))),
            2_u8 => Ok(PlanConstant::Number(PlanNumber::Fraction(
                FractionNumber::from(self.wire.read_u64_fixed(unread)?.0),
            ))),
            3_u8 => {
                Ok(PlanConstant::List(self.wire.read_vec(unread, |cur| {
                    self.dec_constant_depth(cur, next)
                })?))
            }
            4_u8 => Ok(PlanConstant::Map(self.wire.read_vec(unread, |cur| {
                let key = ConstantEntryKey::from(self.wire.read_string(cur)?.0);
                let value = self.dec_constant_depth(cur, next)?;
                Ok(ConstantEntry { key, value })
            })?)),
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
        let next = self.wire.descend_depth(depth)?;
        match self.wire.read_tag(unread)?.0 {
            0_u8 => Ok(PlanExpression::And(ExpressionPair {
                left: Box::new(self.dec_expr_depth(unread, next)?),
                right: Box::new(self.dec_expr_depth(unread, next)?),
            })),
            1_u8 => Ok(PlanExpression::Call(FunctionCall {
                function: self.dec_function(unread)?,
                arguments: self
                    .wire
                    .read_vec(unread, |cur| self.dec_expr_depth(cur, next))?,
            })),
            2_u8 => Ok(PlanExpression::Column(ExpressionColumn {
                column: ColumnName::from(self.wire.read_string(unread)?.0),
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
            5_u8 => Ok(PlanExpression::List(
                self.wire
                    .read_vec(unread, |cur| self.dec_expr_depth(cur, next))?,
            )),
            6_u8 => Ok(PlanExpression::Literal(self.dec_constant(unread)?)),
            7_u8 => Ok(PlanExpression::Not(Box::new(
                self.dec_expr_depth(unread, next)?,
            ))),
            8_u8 => Ok(PlanExpression::NotIn(ExpressionPair {
                left: Box::new(self.dec_expr_depth(unread, next)?),
                right: Box::new(self.dec_expr_depth(unread, next)?),
            })),
            9_u8 => Ok(PlanExpression::Number(PlanNumber::Whole(
                WholeNumber::from(self.wire.read_i64(unread)?.0),
            ))),
            10_u8 => Ok(PlanExpression::Number(PlanNumber::Fraction(
                FractionNumber::from(self.wire.read_u64_fixed(unread)?.0),
            ))),
            11_u8 => Ok(PlanExpression::Or(ExpressionPair {
                left: Box::new(self.dec_expr_depth(unread, next)?),
                right: Box::new(self.dec_expr_depth(unread, next)?),
            })),
            _ => Err(PackDecodeFault::InvalidPayload),
        }
    }
}

impl<W: PackWire<Instruments = I>, C: PackRelations + Send + Sync, I: instrumentation::Instruments>
    OperatorCodec for OperatorCodecService<W, C, I>
{
    type Instruments = I;

    fn enc_step(&self, encoded: &mut WireOwnedBytes, step: StepNumber) {
        self.wire.write_u64(
            encoded,
            WireU64(u64::try_from(usize::from(step)).unwrap_or(u64::MAX)),
        );
    }

    fn dec_step(&self, unread: &mut WireBytes<'_>) -> Result<StepNumber, PackDecodeFault> {
        let raw = self.wire.read_u64(unread)?;
        usize::try_from(raw.0)
            .map(StepNumber::from)
            .map_err(|_err| PackDecodeFault::InvalidDomain)
    }

    fn enc_count(&self, encoded: &mut WireOwnedBytes, count: Count) {
        self.wire.write_u64(
            encoded,
            WireU64(u64::try_from(usize::from(count)).unwrap_or(u64::MAX)),
        );
    }

    fn dec_count(&self, unread: &mut WireBytes<'_>) -> Result<Count, PackDecodeFault> {
        let raw = self.wire.read_u64(unread)?;
        usize::try_from(raw.0)
            .map(Count::from)
            .map_err(|_err| PackDecodeFault::InvalidDomain)
    }

    fn enc_presence(&self, encoded: &mut WireOwnedBytes, flag: Presence) {
        let tag = match flag {
            Presence::Absent => 0_u8,
            Presence::Present => 1_u8,
        };
        self.wire.write_tag(encoded, WireTag(tag));
    }

    fn dec_presence(&self, unread: &mut WireBytes<'_>) -> Result<Presence, PackDecodeFault> {
        match self.wire.read_tag(unread)?.0 {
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
        self.wire.write_tag(encoded, WireTag(tag));
    }

    fn dec_cell_kind(&self, unread: &mut WireBytes<'_>) -> Result<CellKind, PackDecodeFault> {
        match self.wire.read_tag(unread)?.0 {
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
                self.wire
                    .write_slice(encoded, shapes, |buf, item| self.enc_shape(buf, item));
            },
        );
    }

    fn enc_shape(&self, encoded: &mut WireOwnedBytes, shape: &Shape) {
        let cols = ryo_table::table::schema::Shape::as_ref(shape);
        self.wire.write_slice(encoded, cols, |buf, col| {
            self.wire.write_str(buf, WireStr(col.name.as_ref()));
            self.enc_cell_kind(buf, col.kind);
        });
    }

    fn dec_shape(&self, unread: &mut WireBytes<'_>) -> Result<Shape, PackDecodeFault> {
        let cols = self.wire.read_vec(unread, |cur| {
            let name = ColumnName::from(self.wire.read_string(cur)?.0);
            let kind = self.dec_cell_kind(cur)?;
            Ok(ShapeColumn { name, kind })
        })?;
        Ok(Shape::from(cols))
    }

    fn enc_relation(
        &self,
        encoded: &mut WireOwnedBytes,
        relation: Relation,
    ) -> Result<(), PackFrameFault> {
        let ordinal = self.catalog.ordinal(relation);
        let idx =
            u16::try_from(usize::from(ordinal)).map_err(|_err| PackFrameFault::InvalidOrdinal)?;
        if self.catalog.relation_at(ordinal) != Some(relation) {
            return Err(PackFrameFault::InvalidOrdinal);
        }
        self.wire.write_u16(encoded, WireU16(idx));
        Ok(())
    }

    fn dec_relation(&self, unread: &mut WireBytes<'_>) -> Result<Relation, PackDecodeFault> {
        let idx = self.wire.read_u16(unread)?.0;
        let ordinal = Count::from(usize::from(idx));
        self.catalog
            .relation_at(ordinal)
            .filter(|relation| self.catalog.ordinal(*relation) == ordinal)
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
        self.wire.write_tag(encoded, WireTag(tag));
    }

    fn dec_comparator(&self, unread: &mut WireBytes<'_>) -> Result<Comparator, PackDecodeFault> {
        match self.wire.read_tag(unread)?.0 {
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
        self.wire.write_tag(encoded, WireTag(tag));
    }

    fn dec_function(&self, unread: &mut WireBytes<'_>) -> Result<Function, PackDecodeFault> {
        match self.wire.read_tag(unread)?.0 {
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
        self.wire.write_tag(encoded, WireTag(tag));
    }

    fn dec_operator_name(
        &self,
        unread: &mut WireBytes<'_>,
    ) -> Result<OperatorName, PackDecodeFault> {
        match self.wire.read_tag(unread)?.0 {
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
        self.wire.write_tag(encoded, WireTag(tag));
    }

    fn dec_exists_mark(&self, unread: &mut WireBytes<'_>) -> Result<ExistsMark, PackDecodeFault> {
        match self.wire.read_tag(unread)?.0 {
            0_u8 => Ok(ExistsMark::Unmarked),
            1_u8 => Ok(ExistsMark::Marked),
            _ => Err(PackDecodeFault::InvalidPayload),
        }
    }

    fn enc_fault(&self, encoded: &mut WireOwnedBytes, fault: &OperatorFault) {
        match fault {
            OperatorFault::SourceNotText => self.wire.write_tag(encoded, WireTag(0_u8)),
            OperatorFault::LiteralRowWidth => self.wire.write_tag(encoded, WireTag(1_u8)),
            OperatorFault::MissingDfsOrder => self.wire.write_tag(encoded, WireTag(2_u8)),
            OperatorFault::DuplicateDfsOrder => self.wire.write_tag(encoded, WireTag(3_u8)),
            OperatorFault::DuplicateOrder => self.wire.write_tag(encoded, WireTag(4_u8)),
            OperatorFault::Interrupted => self.wire.write_tag(encoded, WireTag(5_u8)),
            OperatorFault::NoColumnNamed(inner) => {
                self.wire.write_tag(encoded, WireTag(6_u8));
                self.wire.write_str(encoded, WireStr(inner.name.as_ref()));
                self.enc_shape(encoded, &inner.shape);
            }
            OperatorFault::InvalidPattern(inner) => {
                self.wire.write_tag(encoded, WireTag(7_u8));
                self.wire
                    .write_str(encoded, WireStr(inner.pattern.as_ref()));
                self.wire.write_str(encoded, WireStr(inner.reason.as_ref()));
            }
            OperatorFault::InvalidSourceMatchSpan => self.wire.write_tag(encoded, WireTag(8_u8)),
            OperatorFault::InvalidSpan => self.wire.write_tag(encoded, WireTag(9_u8)),
            OperatorFault::InvalidSpanBounds => self.wire.write_tag(encoded, WireTag(10_u8)),
            OperatorFault::MissingCapture(name) => {
                self.wire.write_tag(encoded, WireTag(11_u8));
                self.wire
                    .write_str(encoded, WireStr(name.as_ref().as_ref()));
            }
            OperatorFault::MissingInput => self.wire.write_tag(encoded, WireTag(12_u8)),
            OperatorFault::NoSuchColumn { index } => {
                self.wire.write_tag(encoded, WireTag(13_u8));
                self.wire.write_u32(encoded, WireU32(u32::from(*index)));
            }
            OperatorFault::NotALattice => self.wire.write_tag(encoded, WireTag(14_u8)),
            OperatorFault::NotRun => self.wire.write_tag(encoded, WireTag(15_u8)),
            OperatorFault::RenderRefused { refusal } => {
                self.wire.write_tag(encoded, WireTag(16_u8));
                self.wire.write_str(encoded, WireStr(refusal.as_ref()));
            }
            OperatorFault::ShapeMismatch => self.wire.write_tag(encoded, WireTag(17_u8)),
            OperatorFault::Unbound => self.wire.write_tag(encoded, WireTag(18_u8)),
            OperatorFault::Fill(msg) => {
                self.wire.write_tag(encoded, WireTag(19_u8));
                self.wire.write_str(encoded, WireStr(msg.as_ref()));
            }
            OperatorFault::UnboundCaptureFile => self.wire.write_tag(encoded, WireTag(20_u8)),
            OperatorFault::UnboundCaptureText => self.wire.write_tag(encoded, WireTag(21_u8)),
            OperatorFault::UnboundKey => self.wire.write_tag(encoded, WireTag(22_u8)),
            OperatorFault::UnsupportedRender(inner) => {
                self.wire.write_tag(encoded, WireTag(23_u8));
                self.wire
                    .write_str(encoded, WireStr(inner.context.as_ref()));
                self.wire.write_u8(encoded, WireU8(u8::from(inner.reason)));
            }
            OperatorFault::Withheld(token) => {
                self.wire.write_tag(encoded, WireTag(24_u8));
                self.wire.write_u32(encoded, WireU32(u32::from(*token)));
            }
            OperatorFault::WrongBinding => self.wire.write_tag(encoded, WireTag(25_u8)),
            OperatorFault::WrongOperation => self.wire.write_tag(encoded, WireTag(26_u8)),
            OperatorFault::WrongTest => self.wire.write_tag(encoded, WireTag(27_u8)),
        }
    }

    fn dec_fault(&self, unread: &mut WireBytes<'_>) -> Result<OperatorFault, PackDecodeFault> {
        match self.wire.read_tag(unread)?.0 {
            0_u8 => Ok(OperatorFault::SourceNotText),
            1_u8 => Ok(OperatorFault::LiteralRowWidth),
            2_u8 => Ok(OperatorFault::MissingDfsOrder),
            3_u8 => Ok(OperatorFault::DuplicateDfsOrder),
            4_u8 => Ok(OperatorFault::DuplicateOrder),
            5_u8 => Ok(OperatorFault::Interrupted),
            6_u8 => Ok(OperatorFault::NoColumnNamed(Box::new(NoColumnNamedFault {
                name: ColumnName::from(self.wire.read_string(unread)?.0),
                shape: self.dec_shape(unread)?,
            }))),
            7_u8 => Ok(OperatorFault::InvalidPattern(Box::new(
                InvalidPatternFault {
                    pattern: LiteralText::from(self.wire.read_string(unread)?.0),
                    reason: RegexReason::from(self.wire.read_string(unread)?.0),
                },
            ))),
            8_u8 => Ok(OperatorFault::InvalidSourceMatchSpan),
            9_u8 => Ok(OperatorFault::InvalidSpan),
            10_u8 => Ok(OperatorFault::InvalidSpanBounds),
            11_u8 => Ok(OperatorFault::MissingCapture(Box::new(LiteralText::from(
                self.wire.read_string(unread)?.0,
            )))),
            12_u8 => Ok(OperatorFault::MissingInput),
            13_u8 => Ok(OperatorFault::NoSuchColumn {
                index: ColumnNumber::from(self.wire.read_u32(unread)?.0),
            }),
            14_u8 => Ok(OperatorFault::NotALattice),
            15_u8 => Ok(OperatorFault::NotRun),
            16_u8 => Ok(OperatorFault::RenderRefused {
                refusal: RenderRefusal::from(self.wire.read_string(unread)?.0),
            }),
            17_u8 => Ok(OperatorFault::ShapeMismatch),
            18_u8 => Ok(OperatorFault::Unbound),
            19_u8 => Ok(OperatorFault::Fill(FillMessage::from(
                self.wire.read_string(unread)?.0,
            ))),
            20_u8 => Ok(OperatorFault::UnboundCaptureFile),
            21_u8 => Ok(OperatorFault::UnboundCaptureText),
            22_u8 => Ok(OperatorFault::UnboundKey),
            23_u8 => Ok(OperatorFault::UnsupportedRender(Box::new(
                UnsupportedRenderFault {
                    context: RenderContext::from(self.wire.read_string(unread)?.0),
                    reason: RenderReason::from(self.wire.read_u8(unread)?.0),
                },
            ))),
            24_u8 => Ok(OperatorFault::Withheld(WithheldInput::from(
                self.wire.read_u32(unread)?.0,
            ))),
            25_u8 => Ok(OperatorFault::WrongBinding),
            26_u8 => Ok(OperatorFault::WrongOperation),
            27_u8 => Ok(OperatorFault::WrongTest),
            _ => Err(PackDecodeFault::InvalidPayload),
        }
    }

    fn enc_constant(&self, encoded: &mut WireOwnedBytes, constant: &PlanConstant) {
        match constant {
            PlanConstant::Text(lit) => {
                self.wire.write_tag(encoded, WireTag(0_u8));
                self.wire.write_str(encoded, WireStr(lit.as_ref()));
            }
            PlanConstant::Number(PlanNumber::Whole(num)) => {
                self.wire.write_tag(encoded, WireTag(1_u8));
                self.wire.write_i64(encoded, WireI64(i64::from(*num)));
            }
            PlanConstant::Number(PlanNumber::Fraction(frac)) => {
                self.wire.write_tag(encoded, WireTag(2_u8));
                self.wire
                    .write_u64_fixed(encoded, WireU64(u64::from(*frac)));
            }
            PlanConstant::List(items) => {
                self.wire.write_tag(encoded, WireTag(3_u8));
                self.wire
                    .write_slice(encoded, items, |buf, item| self.enc_constant(buf, item));
            }
            PlanConstant::Map(entries) => {
                self.wire.write_tag(encoded, WireTag(4_u8));
                self.wire.write_slice(encoded, entries, |buf, entry| {
                    self.wire.write_str(buf, WireStr(entry.key.as_ref()));
                    self.enc_constant(buf, &entry.value);
                });
            }
            PlanConstant::Absent => self.wire.write_tag(encoded, WireTag(5_u8)),
        }
    }

    fn dec_constant(&self, unread: &mut WireBytes<'_>) -> Result<PlanConstant, PackDecodeFault> {
        self.dec_constant_depth(unread, WireDepth(0_u8))
    }

    fn enc_alias(&self, encoded: &mut WireOwnedBytes, alias: &SourceAlias) {
        match alias {
            SourceAlias::Unwritten => self.wire.write_tag(encoded, WireTag(0_u8)),
            SourceAlias::Written(name) => {
                self.wire.write_tag(encoded, WireTag(1_u8));
                let text = String::from(name.clone());
                self.wire.write_str(encoded, WireStr(text.as_str()));
            }
        }
    }

    fn dec_alias(&self, unread: &mut WireBytes<'_>) -> Result<SourceAlias, PackDecodeFault> {
        match self.wire.read_tag(unread)?.0 {
            0_u8 => Ok(SourceAlias::Unwritten),
            1_u8 => Ok(SourceAlias::Written(AliasName::from(
                self.wire.read_string(unread)?.0,
            ))),
            _ => Err(PackDecodeFault::InvalidPayload),
        }
    }

    fn enc_expr(&self, encoded: &mut WireOwnedBytes, expr: &PlanExpression) {
        match expr {
            PlanExpression::And(pair) => {
                self.wire.write_tag(encoded, WireTag(0_u8));
                self.enc_expr(encoded, &pair.left);
                self.enc_expr(encoded, &pair.right);
            }
            PlanExpression::Call(call) => {
                self.wire.write_tag(encoded, WireTag(1_u8));
                self.enc_function(encoded, call.function);
                self.wire
                    .write_slice(encoded, &call.arguments, |buf, item| {
                        self.enc_expr(buf, item);
                    });
            }
            PlanExpression::Column(col) => {
                self.wire.write_tag(encoded, WireTag(2_u8));
                self.wire.write_str(encoded, WireStr(col.column.as_ref()));
                self.enc_alias(encoded, &col.alias);
            }
            PlanExpression::Compare(cmp) => {
                self.wire.write_tag(encoded, WireTag(3_u8));
                self.enc_comparator(encoded, cmp.comparator);
                self.enc_expr(encoded, &cmp.left);
                self.enc_expr(encoded, &cmp.right);
            }
            PlanExpression::In(pair) => {
                self.wire.write_tag(encoded, WireTag(4_u8));
                self.enc_expr(encoded, &pair.left);
                self.enc_expr(encoded, &pair.right);
            }
            PlanExpression::List(items) => {
                self.wire.write_tag(encoded, WireTag(5_u8));
                self.wire
                    .write_slice(encoded, items, |buf, item| self.enc_expr(buf, item));
            }
            PlanExpression::Literal(constant) => {
                self.wire.write_tag(encoded, WireTag(6_u8));
                self.enc_constant(encoded, constant);
            }
            PlanExpression::Not(inner) => {
                self.wire.write_tag(encoded, WireTag(7_u8));
                self.enc_expr(encoded, inner);
            }
            PlanExpression::NotIn(pair) => {
                self.wire.write_tag(encoded, WireTag(8_u8));
                self.enc_expr(encoded, &pair.left);
                self.enc_expr(encoded, &pair.right);
            }
            PlanExpression::Number(PlanNumber::Whole(num)) => {
                self.wire.write_tag(encoded, WireTag(9_u8));
                self.wire.write_i64(encoded, WireI64(i64::from(*num)));
            }
            PlanExpression::Number(PlanNumber::Fraction(bits)) => {
                self.wire.write_tag(encoded, WireTag(10_u8));
                self.wire
                    .write_u64_fixed(encoded, WireU64(u64::from(*bits)));
            }
            PlanExpression::Or(pair) => {
                self.wire.write_tag(encoded, WireTag(11_u8));
                self.enc_expr(encoded, &pair.left);
                self.enc_expr(encoded, &pair.right);
            }
        }
    }

    fn dec_expr(&self, unread: &mut WireBytes<'_>) -> Result<PlanExpression, PackDecodeFault> {
        self.dec_expr_depth(unread, WireDepth(0_u8))
    }
}
