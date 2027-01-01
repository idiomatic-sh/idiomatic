//! Single-pass zero-suballocation canonical `MatchPlan` conversions via `MatchWorkBuf`.

use super::{
    CanonicalAtom, CanonicalByte, CanonicalCount, CanonicalI64, CanonicalText, CanonicalU16,
    CanonicalU32, CanonicalU64, MatchWork, MatchWorkBuf,
};
use ryo_plan::pattern_plan::types::{
    BoundWrapperBranch, BoundWrapperField, CaptureMode, EdgeKey, EdgePath, EmissionPolicy,
    LineSpatialFilter, MatchClause, MatchCondition, MatchElement, MatchExtent, MatchPlan,
    MatchProperty, Navigation, OrBranches, PolicyRequest, PolicyScope, Seal, SpanBound,
    StructuralEdge, StructuralFactValue, StructuralMatch, StructuralTest, Wrapper,
};
use std::ops::AddAssign;

/// Fixed 4-byte little-endian IR root tag framing [`MatchPlan`] canonical atom streams (`MPLN`).
const MATCH_PLAN_TAG: CanonicalU32 = CanonicalU32(0x4E4C_504D_u32);

impl From<CanonicalCount> for CanonicalU64 {
    fn from(count: CanonicalCount) -> Self {
        match u64::try_from(count.0) {
            Ok(wide) => Self(wide),
            Err(_) => Self(u64::MAX),
        }
    }
}

impl<'a> AddAssign<MatchWork<'a>> for MatchWorkBuf<'a> {
    fn add_assign(&mut self, work: MatchWork<'a>) {
        match work {
            MatchWork::Atom(atom) => self.out.push(atom),
            MatchWork::Plan(plan) => *self += plan,
            MatchWork::Clause(clause) => *self += clause,
            MatchWork::Node(node) => *self += node,
            MatchWork::Test(test) => *self += test,
            MatchWork::Edge(edge) => *self += edge,
            MatchWork::Branch(branch) => *self += branch,
            MatchWork::Capture(capture) => match capture {
                CaptureMode::Project => self.out.push(CanonicalAtom::Byte(CanonicalByte(0_u8))),
                CaptureMode::Operand(slot) | CaptureMode::KeyOnly(slot) => {
                    let tag = if matches!(capture, CaptureMode::Operand(_)) {
                        1_u8
                    } else {
                        2_u8
                    };
                    self.out.push(CanonicalAtom::Byte(CanonicalByte(tag)));
                    self.out
                        .push(CanonicalAtom::U64(CanonicalU64::from(CanonicalCount(
                            slot.0,
                        ))));
                }
                CaptureMode::Local => self.out.push(CanonicalAtom::Byte(CanonicalByte(3_u8))),
            },
            MatchWork::Extent(extent) => *self += extent,
            MatchWork::Condition(cond) => *self += cond,
            MatchWork::OrGroup(group) => *self += group,
            MatchWork::CondList(list) => {
                self.out
                    .push(CanonicalAtom::U64(CanonicalU64::from(CanonicalCount(
                        list.len(),
                    ))));
                self.stack
                    .extend(list.iter().rev().map(MatchWork::Condition));
            }
            MatchWork::Policy(policy) => *self += policy,
            MatchWork::Value(val) => *self += val,
            MatchWork::Series(series) => *self += series,
            MatchWork::Path(path) => *self += path,
            MatchWork::Selector(sel) => *self += sel,
            MatchWork::WordRow(row) => {
                self.out
                    .push(CanonicalAtom::U64(CanonicalU64::from(CanonicalCount(
                        row.len(),
                    ))));
                self.out.extend(
                    row.iter()
                        .map(|w| CanonicalAtom::Text(CanonicalText(w.as_ref()))),
                );
            }
        }
    }
}

impl AddAssign<MatchProperty> for MatchWorkBuf<'_> {
    fn add_assign(&mut self, property: MatchProperty) {
        match property {
            MatchProperty::Fact(prop) => {
                self.out.push(CanonicalAtom::Byte(CanonicalByte(0_u8)));
                self.out
                    .push(CanonicalAtom::Byte(CanonicalByte::from(prop)));
            }
            MatchProperty::File => self.out.push(CanonicalAtom::Byte(CanonicalByte(1_u8))),
            MatchProperty::FileLines => self.out.push(CanonicalAtom::Byte(CanonicalByte(2_u8))),
            MatchProperty::FileExecutable => {
                self.out.push(CanonicalAtom::Byte(CanonicalByte(3_u8)));
            }
            MatchProperty::FileModule => self.out.push(CanonicalAtom::Byte(CanonicalByte(4_u8))),
            MatchProperty::FileReadable => self.out.push(CanonicalAtom::Byte(CanonicalByte(5_u8))),
            MatchProperty::Text => self.out.push(CanonicalAtom::Byte(CanonicalByte(6_u8))),
            MatchProperty::Op => self.out.push(CanonicalAtom::Byte(CanonicalByte(7_u8))),
            MatchProperty::FieldIndex => self.out.push(CanonicalAtom::Byte(CanonicalByte(8_u8))),
            MatchProperty::Start => self.out.push(CanonicalAtom::Byte(CanonicalByte(9_u8))),
            MatchProperty::End => self.out.push(CanonicalAtom::Byte(CanonicalByte(10_u8))),
            MatchProperty::Line => self.out.push(CanonicalAtom::Byte(CanonicalByte(11_u8))),
            MatchProperty::EndLine => self.out.push(CanonicalAtom::Byte(CanonicalByte(12_u8))),
            MatchProperty::Column => self.out.push(CanonicalAtom::Byte(CanonicalByte(13_u8))),
        }
    }
}

impl<'a> AddAssign<&'a MatchPlan> for MatchWorkBuf<'a> {
    fn add_assign(&mut self, plan: &'a MatchPlan) {
        let MatchPlan {
            first,
            alternatives,
        } = plan;
        self.out.push(CanonicalAtom::U32(MATCH_PLAN_TAG));
        self.stack
            .extend(alternatives.iter().rev().map(MatchWork::Clause));
        self.stack
            .push(MatchWork::Atom(CanonicalAtom::U64(CanonicalU64::from(
                CanonicalCount(alternatives.len()),
            ))));
        self.stack.push(MatchWork::Clause(first));
    }
}

impl<'a> AddAssign<&'a MatchClause> for MatchWorkBuf<'a> {
    fn add_assign(&mut self, clause: &'a MatchClause) {
        let MatchClause {
            root,
            extent,
            conditions,
            or_groups,
            suppression,
        } = clause;
        self.stack.push(MatchWork::Policy(suppression));
        self.stack
            .extend(or_groups.iter().rev().map(MatchWork::OrGroup));
        self.stack
            .push(MatchWork::Atom(CanonicalAtom::U64(CanonicalU64::from(
                CanonicalCount(or_groups.len()),
            ))));
        self.stack.push(MatchWork::CondList(conditions));
        self.stack.push(MatchWork::Extent(*extent));
        self.stack.push(MatchWork::Node(root));
    }
}

impl<'a> AddAssign<&'a MatchCondition> for MatchWorkBuf<'a> {
    fn add_assign(&mut self, cond: &'a MatchCondition) {
        let MatchCondition {
            left,
            comparison,
            right,
        } = cond;
        self.stack.push(MatchWork::Value(right));
        self.stack
            .push(MatchWork::Atom(CanonicalAtom::Byte(CanonicalByte::from(
                *comparison,
            ))));
        self.stack.push(MatchWork::Value(left));
    }
}

impl<'a> AddAssign<&'a OrBranches> for MatchWorkBuf<'a> {
    fn add_assign(&mut self, group: &'a OrBranches) {
        self.out
            .push(CanonicalAtom::U64(CanonicalU64::from(CanonicalCount(
                group.0.len(),
            ))));
        self.stack.extend(
            group
                .0
                .iter()
                .rev()
                .map(|branch| MatchWork::CondList(branch)),
        );
    }
}

impl<'a> AddAssign<&'a StructuralMatch> for MatchWorkBuf<'a> {
    fn add_assign(&mut self, node: &'a StructuralMatch) {
        let StructuralMatch {
            element,
            kinds,
            line_spatial,
            tests,
            edges,
            capture,
        } = node;
        self.out
            .push(CanonicalAtom::Byte(CanonicalByte(match *element {
                MatchElement::Node => 0_u8,
                MatchElement::Token => 1_u8,
                MatchElement::Element => 2_u8,
                MatchElement::File => 3_u8,
                MatchElement::Line => 4_u8,
            })));
        self.out
            .push(CanonicalAtom::U64(CanonicalU64::from(CanonicalCount(
                kinds.len(),
            ))));
        self.out
            .extend(kinds.iter().map(|k| CanonicalAtom::U16(CanonicalU16(k.0))));
        match line_spatial {
            LineSpatialFilter::Any => self.out.push(CanonicalAtom::Byte(CanonicalByte(0_u8))),
            LineSpatialFilter::Outside(fk) | LineSpatialFilter::Inside(fk) => {
                let tag = if matches!(line_spatial, LineSpatialFilter::Outside(_)) {
                    1_u8
                } else {
                    2_u8
                };
                self.out.push(CanonicalAtom::Byte(CanonicalByte(tag)));
                self.out
                    .push(CanonicalAtom::U64(CanonicalU64::from(CanonicalCount(
                        fk.len(),
                    ))));
                self.out
                    .extend(fk.iter().map(|k| CanonicalAtom::U16(CanonicalU16(k.0))));
            }
        }
        self.out
            .push(CanonicalAtom::U64(CanonicalU64::from(CanonicalCount(
                tests.len(),
            ))));
        self.out
            .push(CanonicalAtom::U64(CanonicalU64::from(CanonicalCount(
                edges.len(),
            ))));
        self.stack.push(MatchWork::Capture(*capture));
        self.stack.extend(edges.iter().rev().map(MatchWork::Edge));
        self.stack.extend(tests.iter().rev().map(MatchWork::Test));
    }
}

impl<'a> AddAssign<&'a StructuralTest> for MatchWorkBuf<'a> {
    fn add_assign(&mut self, test: &'a StructuralTest) {
        match test {
            StructuralTest::Matches(w)
            | StructuralTest::Excludes(w)
            | StructuralTest::Capture(w)
            | StructuralTest::Op(w)
            | StructuralTest::ExcludeOp(w)
            | StructuralTest::Source(w)
            | StructuralTest::ExcludeSource(w)
            | StructuralTest::StartsWith(w)
            | StructuralTest::NotStartsWith(w)
            | StructuralTest::EndsWith(w)
            | StructuralTest::NotEndsWith(w) => {
                let tag = if matches!(test, StructuralTest::Matches(_)) {
                    0_u8
                } else if matches!(test, StructuralTest::Excludes(_)) {
                    1_u8
                } else if matches!(test, StructuralTest::Capture(_)) {
                    2_u8
                } else if matches!(test, StructuralTest::Source(_)) {
                    6_u8
                } else if matches!(test, StructuralTest::StartsWith(_)) {
                    9_u8
                } else if matches!(test, StructuralTest::NotStartsWith(_)) {
                    10_u8
                } else if matches!(test, StructuralTest::EndsWith(_)) {
                    11_u8
                } else if matches!(test, StructuralTest::NotEndsWith(_)) {
                    12_u8
                } else if matches!(test, StructuralTest::Op(_)) {
                    17_u8
                } else if matches!(test, StructuralTest::ExcludeOp(_)) {
                    18_u8
                } else {
                    19_u8
                };
                self.out.push(CanonicalAtom::Byte(CanonicalByte(tag)));
                self.out
                    .push(CanonicalAtom::Text(CanonicalText(w.as_ref())));
            }
            StructuralTest::Tag(kinds) => {
                self.out.push(CanonicalAtom::Byte(CanonicalByte(3_u8)));
                self.out
                    .push(CanonicalAtom::U64(CanonicalU64::from(CanonicalCount(
                        kinds.len(),
                    ))));
                self.out
                    .extend(kinds.iter().map(|k| CanonicalAtom::U16(CanonicalU16(k.0))));
            }
            StructuralTest::OpSpelling(words)
            | StructuralTest::ExcludeOpSpelling(words)
            | StructuralTest::SourceOneOf(words)
            | StructuralTest::ExcludeSourceOneOf(words) => {
                let tag = if matches!(test, StructuralTest::OpSpelling(_)) {
                    4_u8
                } else if matches!(test, StructuralTest::ExcludeOpSpelling(_)) {
                    5_u8
                } else if matches!(test, StructuralTest::SourceOneOf(_)) {
                    7_u8
                } else {
                    8_u8
                };
                self.out.push(CanonicalAtom::Byte(CanonicalByte(tag)));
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
            StructuralTest::Line(line) => {
                self.out.push(CanonicalAtom::Byte(CanonicalByte(13_u8)));
                self.out
                    .push(CanonicalAtom::U64(CanonicalU64::from(CanonicalCount(
                        line.0,
                    ))));
            }
            StructuralTest::LineHead => self.out.push(CanonicalAtom::Byte(CanonicalByte(14_u8))),
            StructuralTest::Fact {
                property,
                comparison,
                value,
            } => {
                self.out.push(CanonicalAtom::Byte(CanonicalByte(15_u8)));
                self.out
                    .push(CanonicalAtom::Byte(CanonicalByte::from(*property)));
                self.out
                    .push(CanonicalAtom::Byte(CanonicalByte::from(*comparison)));
                *self += value;
            }
            StructuralTest::Join {
                other_slot,
                other_prop,
                self_prop,
                comparison,
            } => {
                self.out.push(CanonicalAtom::Byte(CanonicalByte(16_u8)));
                self.out
                    .push(CanonicalAtom::U64(CanonicalU64::from(CanonicalCount(
                        other_slot.0,
                    ))));
                *self += *other_prop;
                *self += *self_prop;
                self.out
                    .push(CanonicalAtom::Byte(CanonicalByte::from(*comparison)));
            }
        }
    }
}

impl<'a> AddAssign<&'a StructuralFactValue> for MatchWorkBuf<'a> {
    fn add_assign(&mut self, value: &'a StructuralFactValue) {
        match value {
            StructuralFactValue::Bytes(w) => {
                self.out.push(CanonicalAtom::Byte(CanonicalByte(0_u8)));
                self.out
                    .push(CanonicalAtom::Text(CanonicalText(w.as_ref())));
            }
            StructuralFactValue::ByteSet(words) => {
                self.out.push(CanonicalAtom::Byte(CanonicalByte(1_u8)));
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
            StructuralFactValue::Number(num) => {
                self.out.push(CanonicalAtom::Byte(CanonicalByte(2_u8)));
                self.out
                    .push(CanonicalAtom::I64(CanonicalI64(i64::from(*num))));
            }
        }
    }
}

impl<'a> AddAssign<&'a StructuralEdge> for MatchWorkBuf<'a> {
    fn add_assign(&mut self, edge: &'a StructuralEdge) {
        let StructuralEdge {
            navigation,
            through,
            seal,
            key,
            target,
        } = edge;
        match *navigation {
            Navigation::Field(field) => {
                self.out.push(CanonicalAtom::Byte(CanonicalByte(0_u8)));
                self.out.push(CanonicalAtom::U16(CanonicalU16(field.0)));
            }
            Navigation::Child => self.out.push(CanonicalAtom::Byte(CanonicalByte(1_u8))),
            Navigation::Descendant => self.out.push(CanonicalAtom::Byte(CanonicalByte(2_u8))),
            Navigation::Nearest => self.out.push(CanonicalAtom::Byte(CanonicalByte(3_u8))),
            Navigation::Parent => self.out.push(CanonicalAtom::Byte(CanonicalByte(4_u8))),
            Navigation::Ancestor => self.out.push(CanonicalAtom::Byte(CanonicalByte(5_u8))),
            Navigation::After => self.out.push(CanonicalAtom::Byte(CanonicalByte(6_u8))),
            Navigation::Before => self.out.push(CanonicalAtom::Byte(CanonicalByte(7_u8))),
            Navigation::Prev => self.out.push(CanonicalAtom::Byte(CanonicalByte(8_u8))),
            Navigation::Prior => self.out.push(CanonicalAtom::Byte(CanonicalByte(9_u8))),
            Navigation::Leading => self.out.push(CanonicalAtom::Byte(CanonicalByte(10_u8))),
            Navigation::Next => self.out.push(CanonicalAtom::Byte(CanonicalByte(11_u8))),
            Navigation::Declaration => self.out.push(CanonicalAtom::Byte(CanonicalByte(12_u8))),
            Navigation::Shadowed => self.out.push(CanonicalAtom::Byte(CanonicalByte(13_u8))),
        }
        match *seal {
            Seal::Exists => self.out.push(CanonicalAtom::Byte(CanonicalByte(0_u8))),
            Seal::Absent => self.out.push(CanonicalAtom::Byte(CanonicalByte(1_u8))),
            Seal::Count(c) | Seal::MoreThan(c) => {
                let tag = if matches!(*seal, Seal::Count(_)) {
                    2_u8
                } else {
                    3_u8
                };
                self.out.push(CanonicalAtom::Byte(CanonicalByte(tag)));
                self.out
                    .push(CanonicalAtom::U64(CanonicalU64::from(CanonicalCount(c.0))));
            }
            Seal::First => self.out.push(CanonicalAtom::Byte(CanonicalByte(4_u8))),
            Seal::Last => self.out.push(CanonicalAtom::Byte(CanonicalByte(5_u8))),
        }
        match *key {
            EdgeKey::Unkeyed => self.out.push(CanonicalAtom::Byte(CanonicalByte(0_u8))),
            EdgeKey::Equal {
                sibling,
                owner,
                property,
            } => {
                self.out.push(CanonicalAtom::Byte(CanonicalByte(1_u8)));
                self.out
                    .push(CanonicalAtom::U64(CanonicalU64::from(CanonicalCount(
                        sibling.0,
                    ))));
                self.out
                    .push(CanonicalAtom::U64(CanonicalU64::from(CanonicalCount(
                        owner.0,
                    ))));
                *self += property;
            }
        }
        self.stack.push(MatchWork::Node(target));
        match through {
            EdgePath::Direct => self.out.push(CanonicalAtom::Byte(CanonicalByte(0_u8))),
            EdgePath::Through(Wrapper { kind, field }) => {
                self.out.push(CanonicalAtom::Byte(CanonicalByte(1_u8)));
                self.out.push(CanonicalAtom::U16(CanonicalU16(kind.0)));
                self.out.push(CanonicalAtom::U16(CanonicalU16(field.0)));
            }
            EdgePath::ThroughAny(branches) => {
                self.out.push(CanonicalAtom::Byte(CanonicalByte(2_u8)));
                self.out
                    .push(CanonicalAtom::U64(CanonicalU64::from(CanonicalCount(
                        branches.len(),
                    ))));
                self.stack
                    .extend(branches.iter().rev().map(MatchWork::Branch));
            }
            EdgePath::Outside(kinds) => {
                self.out.push(CanonicalAtom::Byte(CanonicalByte(3_u8)));
                self.out
                    .push(CanonicalAtom::U64(CanonicalU64::from(CanonicalCount(
                        kinds.len(),
                    ))));
                self.out
                    .extend(kinds.iter().map(|k| CanonicalAtom::U16(CanonicalU16(k.0))));
            }
        }
    }
}

impl<'a> AddAssign<&'a BoundWrapperBranch> for MatchWorkBuf<'a> {
    fn add_assign(&mut self, branch: &'a BoundWrapperBranch) {
        let BoundWrapperBranch { kind, field, tests } = branch;
        self.out.push(CanonicalAtom::U16(CanonicalU16(kind.0)));
        match *field {
            BoundWrapperField::Field(code) => {
                self.out.push(CanonicalAtom::Byte(CanonicalByte(0_u8)));
                self.out.push(CanonicalAtom::U16(CanonicalU16(code.0)));
            }
            BoundWrapperField::Any => self.out.push(CanonicalAtom::Byte(CanonicalByte(1_u8))),
        }
        self.out
            .push(CanonicalAtom::U64(CanonicalU64::from(CanonicalCount(
                tests.len(),
            ))));
        self.stack.extend(tests.iter().rev().map(MatchWork::Test));
    }
}

impl AddAssign<MatchExtent> for MatchWorkBuf<'_> {
    fn add_assign(&mut self, extent: MatchExtent) {
        match extent {
            MatchExtent::Exclude(slot)
            | MatchExtent::ExcludeSpan(slot)
            | MatchExtent::Span(slot)
            | MatchExtent::Keyed(slot) => {
                let tag = if matches!(extent, MatchExtent::Exclude(_)) {
                    0_u8
                } else if matches!(extent, MatchExtent::ExcludeSpan(_)) {
                    1_u8
                } else if matches!(extent, MatchExtent::Span(_)) {
                    5_u8
                } else {
                    6_u8
                };
                self.out.push(CanonicalAtom::Byte(CanonicalByte(tag)));
                self.out
                    .push(CanonicalAtom::U64(CanonicalU64::from(CanonicalCount(
                        slot.0,
                    ))));
            }
            MatchExtent::First => self.out.push(CanonicalAtom::Byte(CanonicalByte(2_u8))),
            MatchExtent::Single => self.out.push(CanonicalAtom::Byte(CanonicalByte(3_u8))),
            MatchExtent::Line => self.out.push(CanonicalAtom::Byte(CanonicalByte(4_u8))),
            MatchExtent::ExcludeLine => self.out.push(CanonicalAtom::Byte(CanonicalByte(8_u8))),
            MatchExtent::Bounds(start, end) | MatchExtent::ExcludeBounds(start, end) => {
                let tag = if matches!(extent, MatchExtent::Bounds(..)) {
                    7_u8
                } else {
                    9_u8
                };
                self.out.push(CanonicalAtom::Byte(CanonicalByte(tag)));
                for bound in [start, end] {
                    let (btag, slot) = match bound {
                        SpanBound::Start(s) => (0_u8, s),
                        SpanBound::End(s) => (1_u8, s),
                        SpanBound::LineStart(s) => (2_u8, s),
                        SpanBound::NextLine(s) => (3_u8, s),
                    };
                    self.out.push(CanonicalAtom::Byte(CanonicalByte(btag)));
                    self.out
                        .push(CanonicalAtom::U64(CanonicalU64::from(CanonicalCount(
                            slot.0,
                        ))));
                }
            }
        }
    }
}

impl<'a> AddAssign<&'a EmissionPolicy> for MatchWorkBuf<'a> {
    fn add_assign(&mut self, policy: &'a EmissionPolicy) {
        match policy {
            EmissionPolicy::Unconditional => {
                self.out.push(CanonicalAtom::Byte(CanonicalByte(0_u8)));
            }
            EmissionPolicy::Suppress(PolicyRequest { argument, owner }) => {
                self.out.push(CanonicalAtom::Byte(CanonicalByte(1_u8)));
                self.out
                    .push(CanonicalAtom::Text(CanonicalText(argument.as_ref())));
                match *owner {
                    PolicyScope::Finding => self.out.push(CanonicalAtom::Byte(CanonicalByte(0_u8))),
                    PolicyScope::Binding(slot) => {
                        self.out.push(CanonicalAtom::Byte(CanonicalByte(1_u8)));
                        self.out
                            .push(CanonicalAtom::U64(CanonicalU64::from(CanonicalCount(
                                slot.0,
                            ))));
                    }
                }
            }
            EmissionPolicy::Comments {
                rules,
                directive,
                entry,
            }
            | EmissionPolicy::AuditComments {
                rules,
                directive,
                entry,
            } => {
                let tag = if matches!(policy, EmissionPolicy::Comments { .. }) {
                    2_u8
                } else {
                    3_u8
                };
                self.out.push(CanonicalAtom::Byte(CanonicalByte(tag)));
                self.out
                    .push(CanonicalAtom::U64(CanonicalU64::from(CanonicalCount(
                        rules.len(),
                    ))));
                self.out.extend(
                    rules
                        .iter()
                        .map(|w| CanonicalAtom::Text(CanonicalText(w.as_ref()))),
                );
                self.out
                    .push(CanonicalAtom::Text(CanonicalText(directive.as_ref())));
                self.out
                    .push(CanonicalAtom::Text(CanonicalText(entry.as_ref())));
            }
        }
    }
}
