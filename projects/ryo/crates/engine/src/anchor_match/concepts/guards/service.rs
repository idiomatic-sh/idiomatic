//! Compare correlated operands in their original source coordinates.
use super::interface::GuardsServicePort;
use crate::anchor_match::schema::{FileCoordinates, GuardTest, GuardValue, SourceLineOffsets};
use crate::pack_compile::schema::{Capture, Guard};
use instrumentation::Instruments;
use ryo_language::walk::concepts::syntax_stream::schema::{
    Compatibility, FloatPrecision, SyntaxValue,
};
use ryo_language::{NameText, SyntaxProperty};
use ryo_plan::pattern_plan::types::{Comparison, MatchProperty, MatchValue};
use ryo_table::table::types::Count;
use std::borrow::Cow;
use std::cmp::Ordering;

/// A measured predicate evaluator.
pub(super) struct GuardsService<I> {
    /// Caller recorder.
    instruments: I,
}
impl<I: Instruments> GuardsService<I> {
    /// Bind the recorder.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}
impl<I: Instruments> GuardsServicePort for GuardsService<I> {
    fn accepts(&self, test: GuardTest<'_>) -> bool {
        let _span = self.instruments.span(module_path!().into());
        holds(
            test.guard,
            test.bindings,
            test.source,
            test.file,
            test.values,
            test.maximum,
        )
        .is_some()
    }
}
/// Borrowed file contents.
type SourceBytes = [u8];

/// Original source offsets.
type Coordinate = u32;
/// Arithmetic in the signed expression domain.
type SignedValue = i64;

/// Values already requested on one binding tuple.
type CatalogValues = [(Count, SyntaxProperty, SyntaxValue)];

/// Match a contiguous byte range in original coordinates.
fn segment(source: &SourceBytes, start: Coordinate, end: Coordinate) -> Option<&SourceBytes> {
    let (Ok(lo), Ok(hi)) = (usize::try_from(start), usize::try_from(end)) else {
        return None;
    };
    source.get(lo..hi)
}

/// Read source locations only when needed by a candidate.
fn property<'a>(
    slot: Capture,
    field: MatchProperty,
    source: &'a SourceBytes,
    file: &FileCoordinates<'a>,
    values: &'a CatalogValues,
) -> Option<GuardValue<'a>> {
    let number = match field {
        MatchProperty::File => return Some(GuardValue::Bytes(file.file.0.as_bytes().into())),
        MatchProperty::Text => {
            return Some(GuardValue::Bytes(
                segment(source, slot.start, slot.end)?.into(),
            ));
        }
        MatchProperty::Fact(fact) => {
            let (_, _, value) = values
                .iter()
                .find(|(index, property, _)| *index == slot.slot && *property == fact)?;
            let category =
                |name: NameText<'static>| Some(GuardValue::Bytes(name.0.as_bytes().into()));
            return match value {
                SyntaxValue::BindingState(state) => category((*state).into()),
                SyntaxValue::BindingAccess(access) => category((*access).into()),
                SyntaxValue::PatternStatus(status) => category((*status).into()),
                SyntaxValue::Absent | SyntaxValue::Items(_) => None,
                SyntaxValue::Number(value) => Some(GuardValue::Number((*value).into())),
                SyntaxValue::FloatOrder { key, precision } => {
                    Some(GuardValue::Float(key, precision))
                }
                SyntaxValue::Expression(key) => Some(GuardValue::Expression(key)),
                SyntaxValue::Text(text) => Some(GuardValue::Bytes(text.as_bytes().into())),
            };
        }
        MatchProperty::FieldIndex => {
            let Ok(index) = i64::try_from(usize::from(slot.field_index)) else {
                return None;
            };
            index
        }
        MatchProperty::Start => i64::from(slot.start),
        MatchProperty::End => i64::from(slot.end),
        MatchProperty::Line | MatchProperty::EndLine | MatchProperty::Column => {
            let position = if field == MatchProperty::EndLine {
                slot.end.saturating_sub(1).max(slot.start)
            } else {
                slot.start
            };
            let Ok(offset) = usize::try_from(position) else {
                return None;
            };
            if offset > source.len() {
                return None;
            }
            let starts = &file
                .starts
                .get_or_init(|| SourceLineOffsets::from(source))
                .0;
            let line = starts.partition_point(|start| *start <= offset);
            let value = if field == MatchProperty::Column {
                offset - *starts.get(line.checked_sub(1)?)? + 1
            } else {
                line
            };
            let Ok(number) = i64::try_from(value) else {
                return None;
            };
            number
        }
    };
    Some(GuardValue::Number(number))
}

/// Undefined operations cannot satisfy a predicate, including inequality.
fn scalar<'lhs>(
    expr: &'lhs MatchValue,
    bindings: &[Capture],
    source: &'lhs SourceBytes,
    file: &FileCoordinates<'lhs>,
    values: &'lhs CatalogValues,
    maximum: Option<SignedValue>,
) -> Option<GuardValue<'lhs>> {
    let read = |index: Count| bindings.get(usize::from(index));
    match expr {
        MatchValue::Bytes(text) => Some(GuardValue::Bytes(text.as_ref().as_bytes().into())),
        MatchValue::Path(_) => None,
        MatchValue::Number(value) => Some(GuardValue::Number(i64::from(*value))),
        MatchValue::Read(index, field) => property(*read(*index)?, *field, source, file, values),
        MatchValue::Between(lhs, rhs) => Some(GuardValue::Bytes(
            segment(source, read(*lhs)?.end, read(*rhs)?.start)?.into(),
        )),
        MatchValue::Maximum(_) | MatchValue::DistinctCount(_) | MatchValue::SameSet(..) => {
            Some(GuardValue::Number(maximum?))
        }
        MatchValue::BitLength(input, base) => {
            let GuardValue::Bytes(digits) = scalar(input, bindings, source, file, values, maximum)?
            else {
                return None;
            };
            let GuardValue::Number(base) = scalar(base, bindings, source, file, values, maximum)?
            else {
                return None;
            };
            let Ok(base) = u32::try_from(base) else {
                return None;
            };
            if !(2..=36).contains(&base) {
                return None;
            }
            let Ok(text) = std::str::from_utf8(&digits) else {
                return None;
            };
            let Ok(value) = u128::from_str_radix(&text.replace('_', Default::default()), base)
            else {
                return None;
            };
            Some(GuardValue::Number(i64::from(value.bit_width())))
        }
        MatchValue::StripSuffix(input, prefix) | MatchValue::StripPrefix(input, prefix) => {
            let GuardValue::Bytes(text) = scalar(input, bindings, source, file, values, maximum)?
            else {
                return None;
            };
            let bytes = prefix.as_ref().as_bytes();
            Some(GuardValue::Bytes(match text {
                Cow::Borrowed(text) => if matches!(expr, MatchValue::StripPrefix(..)) {
                    text.strip_prefix(bytes)?
                } else {
                    text.strip_suffix(bytes)?
                }
                .into(),
                Cow::Owned(text) => if matches!(expr, MatchValue::StripPrefix(..)) {
                    text.strip_prefix(bytes)?
                } else {
                    text.strip_suffix(bytes)?
                }
                .to_vec()
                .into(),
            }))
        }
        MatchValue::Add(left, right) | MatchValue::Subtract(left, right) => {
            let GuardValue::Number(lhs) = scalar(left, bindings, source, file, values, maximum)?
            else {
                return None;
            };
            let GuardValue::Number(rhs) = scalar(right, bindings, source, file, values, maximum)?
            else {
                return None;
            };
            Some(GuardValue::Number(if matches!(expr, MatchValue::Add(..)) {
                lhs.checked_add(rhs)?
            } else {
                lhs.checked_sub(rhs)?
            }))
        }
    }
}

/// Evaluate an already type-checked comparison.
fn holds(
    guard: &Guard,
    bindings: &[Capture],
    source: &SourceBytes,
    file: &FileCoordinates<'_>,
    values: &CatalogValues,
    maximum: Option<SignedValue>,
) -> Option<()> {
    let test = &guard.condition;
    let left = scalar(&test.left, bindings, source, file, values, maximum)?;
    let right = scalar(&test.right, bindings, source, file, values, maximum)?;
    let order = match (&left, &right) {
        (GuardValue::Expression(lhs), GuardValue::Expression(rhs))
            if Compatibility::from((*lhs, *rhs)) == Compatibility::Compatible =>
        {
            Ordering::Equal
        }
        (
            GuardValue::Float(_, FloatPrecision::Inferred(single)),
            GuardValue::Float(rhs, FloatPrecision::Single),
        ) => single.as_str().cmp(rhs),
        (
            GuardValue::Float(lhs, FloatPrecision::Single),
            GuardValue::Float(_, FloatPrecision::Inferred(single)),
        ) => (*lhs).cmp(single.as_str()),
        (GuardValue::Float(lhs, _), GuardValue::Float(rhs, _)) => lhs.cmp(rhs),
        _ => left.cmp(&right),
    };
    match test.comparison {
        Comparison::Equal => order == Ordering::Equal,
        Comparison::Unequal => order != Ordering::Equal,
        Comparison::Less => order == Ordering::Less,
        Comparison::Greater => order == Ordering::Greater,
        Comparison::AtMost => order != Ordering::Greater,
        Comparison::AtLeast => order != Ordering::Less,
        Comparison::Matches | Comparison::Excludes => {
            let GuardValue::Bytes(bytes) = left else {
                return None;
            };
            guard.pattern.as_ref()?.is_match(&bytes) == (test.comparison == Comparison::Matches)
        }
    }
    .then_some(())
}
