//! Explicit canonical little-endian conversions for `MatchValue`, `Series`, and path queries.

use super::{FlowOperatorTag, SyntaxPropertyTag};
use crate::domain::match_digest::types::{
    CanonicalAtom, CanonicalByte, CanonicalCount, CanonicalI64, CanonicalText, CanonicalU16,
    CanonicalU64, MatchWork, MatchWorkBuf,
};
use ryo_plan::pattern_plan::types::{
    BoundInstructionSelector, BoundPathQuery, Comparison, MatchValue, Series,
};
use ryo_relations::description::schema::FlowOperator;
use ryo_relations::description::types::SyntaxProperty;
use ryo_ryoql::pattern::types::{OccurrenceTest, WitnessSelection};
use std::ops::AddAssign;

impl From<Comparison> for CanonicalByte {
    fn from(comparison: Comparison) -> Self {
        Self(match comparison {
            Comparison::Equal => 0_u8,
            Comparison::Unequal => 1_u8,
            Comparison::Less => 2_u8,
            Comparison::AtMost => 3_u8,
            Comparison::Greater => 4_u8,
            Comparison::AtLeast => 5_u8,
            Comparison::Matches => 6_u8,
            Comparison::Excludes => 7_u8,
            Comparison::In => 8_u8,
            Comparison::NotIn => 9_u8,
            Comparison::StartsWith => 10_u8,
            Comparison::NotStartsWith => 11_u8,
            Comparison::EndsWith => 12_u8,
            Comparison::NotEndsWith => 13_u8,
            Comparison::Glob => 14_u8,
            Comparison::NotGlob => 15_u8,
        })
    }
}

impl From<SyntaxProperty> for SyntaxPropertyTag {
    fn from(property: SyntaxProperty) -> Self {
        Self(match property {
            SyntaxProperty::ExpressionKey => 0_u8,
            SyntaxProperty::ExpressionPure => 1_u8,
            SyntaxProperty::NumericRadix => 2_u8,
            SyntaxProperty::NumericValue => 3_u8,
            SyntaxProperty::NumericDigits => 4_u8,
            SyntaxProperty::NumericSuffix => 5_u8,
            SyntaxProperty::NumericFloat => 6_u8,
            SyntaxProperty::RangeStart => 7_u8,
            SyntaxProperty::NumericOrder => 8_u8,
            SyntaxProperty::RangeEnd => 9_u8,
            SyntaxProperty::StaticName => 10_u8,
            SyntaxProperty::QualifiedName => 11_u8,
            SyntaxProperty::NumericExact => 12_u8,
            SyntaxProperty::StringDecoded => 13_u8,
            SyntaxProperty::StringRaw => 14_u8,
            SyntaxProperty::StringEscaped => 15_u8,
            SyntaxProperty::DecorationTarget => 16_u8,
            SyntaxProperty::DecorationArguments => 17_u8,
            SyntaxProperty::DecorationItem => 18_u8,
            SyntaxProperty::BindingId => 19_u8,
            SyntaxProperty::BindingKind => 20_u8,
            SyntaxProperty::BindingState => 21_u8,
            SyntaxProperty::BindingAccess => 22_u8,
            SyntaxProperty::BindingReads => 23_u8,
            SyntaxProperty::BindingWrites => 24_u8,
            SyntaxProperty::ScopeId => 25_u8,
            SyntaxProperty::FlowReachable => 26_u8,
            SyntaxProperty::FlowImplicitReturn => 27_u8,
            SyntaxProperty::PatternStatus => 28_u8,
            SyntaxProperty::PatternFlags => 29_u8,
            SyntaxProperty::PatternCharacter => 30_u8,
            SyntaxProperty::PatternClass => 31_u8,
            SyntaxProperty::BindingDepth => 32_u8,
            SyntaxProperty::BindingValueReads => 33_u8,
            SyntaxProperty::BindingDeclaration => 34_u8,
            SyntaxProperty::FlowPath => 35_u8,
            SyntaxProperty::PatternSequence => 36_u8,
            SyntaxProperty::PatternIssue => 37_u8,
            SyntaxProperty::PatternReference => 38_u8,
            SyntaxProperty::BindingTarget => 39_u8,
            SyntaxProperty::ConstantKey => 40_u8,
        })
    }
}

impl From<SyntaxProperty> for CanonicalByte {
    fn from(property: SyntaxProperty) -> Self {
        Self(SyntaxPropertyTag::from(property).0)
    }
}

impl From<FlowOperator> for FlowOperatorTag {
    fn from(operator: FlowOperator) -> Self {
        Self(match operator {
            FlowOperator::Absent => 0_u8,
            FlowOperator::LogicalOr => 1_u8,
            FlowOperator::LogicalAnd => 2_u8,
            FlowOperator::NullishCoalescing => 3_u8,
            FlowOperator::Equal => 4_u8,
            FlowOperator::NotEqual => 5_u8,
            FlowOperator::StrictEqual => 6_u8,
            FlowOperator::StrictNotEqual => 7_u8,
            FlowOperator::Less => 8_u8,
            FlowOperator::LessEqual => 9_u8,
            FlowOperator::Greater => 10_u8,
            FlowOperator::GreaterEqual => 11_u8,
            FlowOperator::Add => 12_u8,
            FlowOperator::Sub => 13_u8,
            FlowOperator::Mul => 14_u8,
            FlowOperator::Div => 15_u8,
            FlowOperator::Rem => 16_u8,
            FlowOperator::Exp => 17_u8,
            FlowOperator::BitAnd => 18_u8,
            FlowOperator::BitOr => 19_u8,
            FlowOperator::BitXor => 20_u8,
            FlowOperator::ShiftLeft => 21_u8,
            FlowOperator::ShiftRight => 22_u8,
            FlowOperator::UnsignedShiftRight => 23_u8,
            FlowOperator::In => 24_u8,
            FlowOperator::Instanceof => 25_u8,
            FlowOperator::Assign => 26_u8,
            FlowOperator::AddAssign => 27_u8,
            FlowOperator::SubAssign => 28_u8,
            FlowOperator::MulAssign => 29_u8,
            FlowOperator::DivAssign => 30_u8,
            FlowOperator::RemAssign => 31_u8,
            FlowOperator::ExpAssign => 32_u8,
            FlowOperator::ShiftLeftAssign => 33_u8,
            FlowOperator::ShiftRightAssign => 34_u8,
            FlowOperator::UnsignedShiftRightAssign => 35_u8,
            FlowOperator::BitAndAssign => 36_u8,
            FlowOperator::BitOrAssign => 37_u8,
            FlowOperator::BitXorAssign => 38_u8,
            FlowOperator::LogicalOrAssign => 39_u8,
            FlowOperator::LogicalAndAssign => 40_u8,
            FlowOperator::NullishCoalescingAssign => 41_u8,
            FlowOperator::Not => 42_u8,
            FlowOperator::BitNot => 43_u8,
            FlowOperator::Typeof => 44_u8,
            FlowOperator::Void => 45_u8,
            FlowOperator::Delete => 46_u8,
            FlowOperator::Increment => 47_u8,
            FlowOperator::Decrement => 48_u8,
        })
    }
}

impl From<FlowOperator> for CanonicalByte {
    fn from(operator: FlowOperator) -> Self {
        Self(FlowOperatorTag::from(operator).0)
    }
}

impl<'a> AddAssign<&'a MatchValue> for MatchWorkBuf<'a> {
    fn add_assign(&mut self, val: &'a MatchValue) {
        match val {
            MatchValue::Path(query) => {
                self.out.push(CanonicalAtom::Byte(CanonicalByte(0_u8)));
                self.stack.push(MatchWork::Path(query));
            }
            MatchValue::Bytes(w) => {
                self.out.push(CanonicalAtom::Byte(CanonicalByte(1_u8)));
                self.out
                    .push(CanonicalAtom::Text(CanonicalText(w.as_ref())));
            }
            MatchValue::ByteSet(words) => {
                self.out.push(CanonicalAtom::Byte(CanonicalByte(2_u8)));
                self.out
                    .push(CanonicalAtom::U64(CanonicalU64::from(CanonicalCount(
                        words.len(),
                    ))));
                self.out.extend(
                    words
                        .iter()
                        .map(|w| CanonicalAtom::Text(CanonicalText(w.as_ref()))),
                );
            }
            MatchValue::Tuple(items) => {
                self.out.push(CanonicalAtom::Byte(CanonicalByte(3_u8)));
                self.out
                    .push(CanonicalAtom::U64(CanonicalU64::from(CanonicalCount(
                        items.len(),
                    ))));
                self.stack.extend(items.iter().rev().map(MatchWork::Value));
            }
            MatchValue::TupleSet(rows) => {
                self.out.push(CanonicalAtom::Byte(CanonicalByte(4_u8)));
                self.out
                    .push(CanonicalAtom::U64(CanonicalU64::from(CanonicalCount(
                        rows.len(),
                    ))));
                self.stack
                    .extend(rows.iter().rev().map(|r| MatchWork::WordRow(r)));
            }
            MatchValue::Number(num) => {
                self.out.push(CanonicalAtom::Byte(CanonicalByte(5_u8)));
                self.out
                    .push(CanonicalAtom::I64(CanonicalI64(i64::from(*num))));
            }
            MatchValue::Read(slot, prop) => {
                self.out.push(CanonicalAtom::Byte(CanonicalByte(6_u8)));
                self.out
                    .push(CanonicalAtom::U64(CanonicalU64::from(CanonicalCount(
                        slot.0,
                    ))));
                *self += *prop;
            }
            MatchValue::Between(a, b) => {
                self.out.push(CanonicalAtom::Byte(CanonicalByte(7_u8)));
                self.out
                    .push(CanonicalAtom::U64(CanonicalU64::from(CanonicalCount(a.0))));
                self.out
                    .push(CanonicalAtom::U64(CanonicalU64::from(CanonicalCount(b.0))));
            }
            MatchValue::LeadingGap(slot) | MatchValue::TrailingGap(slot) => {
                let tag = if matches!(val, MatchValue::LeadingGap(_)) {
                    8_u8
                } else {
                    9_u8
                };
                self.out.push(CanonicalAtom::Byte(CanonicalByte(tag)));
                self.out
                    .push(CanonicalAtom::U64(CanonicalU64::from(CanonicalCount(
                        slot.0,
                    ))));
            }
            MatchValue::StripPrefix(inner, w)
            | MatchValue::StripSuffix(inner, w)
            | MatchValue::CountMatches(inner, w)
            | MatchValue::DistinctMatches(inner, w) => {
                let tag = if matches!(val, MatchValue::StripPrefix(_, _)) {
                    10_u8
                } else if matches!(val, MatchValue::StripSuffix(_, _)) {
                    11_u8
                } else if matches!(val, MatchValue::CountMatches(_, _)) {
                    16_u8
                } else {
                    17_u8
                };
                self.out.push(CanonicalAtom::Byte(CanonicalByte(tag)));
                self.stack
                    .push(MatchWork::Atom(CanonicalAtom::Text(CanonicalText(
                        w.as_ref(),
                    ))));
                self.stack.push(MatchWork::Value(inner));
            }
            MatchValue::Concat(a, b) | MatchValue::Add(a, b) | MatchValue::Subtract(a, b) => {
                let tag = if matches!(val, MatchValue::Concat(_, _)) {
                    12_u8
                } else if matches!(val, MatchValue::Add(_, _)) {
                    26_u8
                } else {
                    27_u8
                };
                self.out.push(CanonicalAtom::Byte(CanonicalByte(tag)));
                self.stack.push(MatchWork::Value(b));
                self.stack.push(MatchWork::Value(a));
            }
            MatchValue::Lower(inner)
            | MatchValue::NaturalKey(inner)
            | MatchValue::CharLen(inner)
            | MatchValue::FirstInFile(inner)
            | MatchValue::PrevInFile(inner)
            | MatchValue::PriorCountInFile(inner)
            | MatchValue::CountInFile(inner) => {
                let tag = if matches!(val, MatchValue::Lower(_)) {
                    13_u8
                } else if matches!(val, MatchValue::NaturalKey(_)) {
                    14_u8
                } else if matches!(val, MatchValue::CharLen(_)) {
                    15_u8
                } else if matches!(val, MatchValue::FirstInFile(_)) {
                    22_u8
                } else if matches!(val, MatchValue::PrevInFile(_)) {
                    23_u8
                } else if matches!(val, MatchValue::PriorCountInFile(_)) {
                    24_u8
                } else {
                    25_u8
                };
                self.out.push(CanonicalAtom::Byte(CanonicalByte(tag)));
                self.stack.push(MatchWork::Value(inner));
            }
            MatchValue::AncestorCount(slot, kinds) | MatchValue::ChildCount(slot, kinds) => {
                let tag = if matches!(val, MatchValue::AncestorCount(_, _)) {
                    18_u8
                } else {
                    19_u8
                };
                self.out.push(CanonicalAtom::Byte(CanonicalByte(tag)));
                self.out
                    .push(CanonicalAtom::U64(CanonicalU64::from(CanonicalCount(
                        slot.0,
                    ))));
                self.out
                    .push(CanonicalAtom::U64(CanonicalU64::from(CanonicalCount(
                        kinds.len(),
                    ))));
                self.out
                    .extend(kinds.iter().map(|k| CanonicalAtom::U16(CanonicalU16(k.0))));
            }
            MatchValue::Maximum(series) | MatchValue::DistinctCount(series) => {
                let tag = if matches!(val, MatchValue::Maximum(_)) {
                    20_u8
                } else {
                    21_u8
                };
                self.out.push(CanonicalAtom::Byte(CanonicalByte(tag)));
                self.stack.push(MatchWork::Series(series));
            }
        }
    }
}

impl<'a> AddAssign<&'a Series> for MatchWorkBuf<'a> {
    fn add_assign(&mut self, series: &'a Series) {
        match series {
            Series::Start(slot) => {
                self.out.push(CanonicalAtom::Byte(CanonicalByte(0_u8)));
                self.out
                    .push(CanonicalAtom::U64(CanonicalU64::from(CanonicalCount(
                        slot.0,
                    ))));
            }
            Series::Column(slot, prop) => {
                self.out.push(CanonicalAtom::Byte(CanonicalByte(1_u8)));
                self.out
                    .push(CanonicalAtom::U64(CanonicalU64::from(CanonicalCount(
                        slot.0,
                    ))));
                self.out
                    .push(CanonicalAtom::Byte(CanonicalByte::from(*prop)));
            }
            Series::Difference(a, b) | Series::PriorMax(a, b) => {
                let tag = if matches!(series, Series::Difference(_, _)) {
                    2_u8
                } else {
                    3_u8
                };
                self.out.push(CanonicalAtom::Byte(CanonicalByte(tag)));
                self.stack.push(MatchWork::Series(b));
                self.stack.push(MatchWork::Series(a));
            }
            Series::Value(val) => {
                self.out.push(CanonicalAtom::Byte(CanonicalByte(4_u8)));
                self.stack.push(MatchWork::Value(val));
            }
        }
    }
}

impl<'a> AddAssign<&'a BoundPathQuery> for MatchWorkBuf<'a> {
    fn add_assign(&mut self, query: &'a BoundPathQuery) {
        match query {
            BoundPathQuery::Void => self.out.push(CanonicalAtom::Byte(CanonicalByte(0_u8))),
            BoundPathQuery::Before(kinds, child, parent) => {
                self.out.push(CanonicalAtom::Byte(CanonicalByte(1_u8)));
                self.out
                    .push(CanonicalAtom::U64(CanonicalU64::from(CanonicalCount(
                        kinds.len(),
                    ))));
                self.out
                    .extend(kinds.iter().map(|k| CanonicalAtom::U16(CanonicalU16(k.0))));
                self.out.push(CanonicalAtom::U16(CanonicalU16(child.0)));
                self.out.push(CanonicalAtom::U16(CanonicalU16(parent.0)));
            }
            BoundPathQuery::Count(test, selectors) => {
                self.out.push(CanonicalAtom::Byte(CanonicalByte(2_u8)));
                self.out
                    .push(CanonicalAtom::Byte(CanonicalByte(match *test {
                        OccurrenceTest::Missing => 0_u8,
                        OccurrenceTest::Repeated => 1_u8,
                        OccurrenceTest::Present => 2_u8,
                        OccurrenceTest::Absent => 3_u8,
                    })));
                self.out
                    .push(CanonicalAtom::U64(CanonicalU64::from(CanonicalCount(
                        selectors.len(),
                    ))));
                self.stack
                    .extend(selectors.iter().rev().map(MatchWork::Selector));
            }
        }
    }
}

impl<'a> AddAssign<&'a BoundInstructionSelector> for MatchWorkBuf<'a> {
    fn add_assign(&mut self, selector: &'a BoundInstructionSelector) {
        let BoundInstructionSelector {
            kinds,
            operators,
            selection,
        } = selector;
        self.out
            .push(CanonicalAtom::U64(CanonicalU64::from(CanonicalCount(
                kinds.len(),
            ))));
        self.out
            .extend(kinds.iter().map(|k| CanonicalAtom::U16(CanonicalU16(k.0))));
        self.out
            .push(CanonicalAtom::U64(CanonicalU64::from(CanonicalCount(
                operators.len(),
            ))));
        for (&step, &op) in operators {
            self.out
                .push(CanonicalAtom::U64(CanonicalU64::from(CanonicalCount(
                    step.0,
                ))));
            self.out.push(CanonicalAtom::Byte(CanonicalByte::from(op)));
        }
        match *selection {
            WitnessSelection::All => self.out.push(CanonicalAtom::Byte(CanonicalByte(0_u8))),
            WitnessSelection::At(pos) => {
                self.out.push(CanonicalAtom::Byte(CanonicalByte(1_u8)));
                self.out
                    .push(CanonicalAtom::U64(CanonicalU64::from(CanonicalCount(
                        pos.0,
                    ))));
            }
        }
    }
}
