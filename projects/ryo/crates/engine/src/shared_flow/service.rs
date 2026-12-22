//! Surviving projections drive policy work. Rejected inputs publish nothing.
use super::interface::SharedFlowServicePort;
use crate::anchor_match::interface::AnchorMatchServicePort;
use crate::anchor_match::interface::AnchorSinkServicePort as _;
use crate::pack_compile::schema::{
    AnchorHit, AnchorProgram, BoundCandidate, CandidateFlow, Capture, CatalogRead, Guard,
};
use instrumentation::Instruments;
use ryo_language::SyntaxAcceptance;
use ryo_language::TokenDemand;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::policy::interface::PolicyServicePort;
use ryo_language::walk::concepts::syntax_session::interface::SyntaxSessionServicePort as _;
use ryo_language::walk::concepts::syntax_stream::interface::SyntaxStreamServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::{
    Disposition, SuppressionRequest, SyntaxValue,
};
use ryo_language::{ByteSpan, SyntaxProperty};
use ryo_plan::pattern_plan::types::{Comparison, MatchExtent, MatchProperty, MatchValue};
use ryo_table::table::types::Count;
use std::borrow::Cow;
use std::cell::OnceCell;
use std::cmp::Ordering;

/// File-local execution services.
pub(super) struct SharedFlowService<'a, W, P, A, I> {
    /// Registered grammar.
    worker: &'a W,
    /// Pack policy.
    policy: &'a P,
    /// File-local matcher factory.
    sessions: A,
    /// Caller measurements.
    instruments: I,
}
impl<'a, W, P, A, I> SharedFlowService<'a, W, P, A, I>
where
    I: Instruments,
{
    /// Construct one worker.
    pub(super) const fn new(worker: &'a W, policy: &'a P, sessions: A, instruments: I) -> Self {
        Self {
            worker,
            policy,
            sessions,
            instruments,
        }
    }
}
impl<W, P, A, I> SharedFlowServicePort for SharedFlowService<'_, W, P, A, I>
where
    A: AnchorMatchServicePort,
    W: SyntaxStreamServicePort,
    P: PolicyServicePort,
    I: Instruments,
{
    type Policy = P;
    fn execute(
        &self,
        program: &AnchorProgram,
        source: ByteSlice<'_>,
    ) -> Result<Vec<BoundCandidate>, WalkError> {
        let mut sink = self.sessions.open(program, source);
        let demand = if program.leaves {
            TokenDemand::WithTokens
        } else {
            TokenDemand::NodesOnly
        };
        let status = W::Session::from((self.worker, &mut sink)).visit(source, demand)?;
        if status != SyntaxAcceptance::Accepted {
            return Err(WalkError::Library);
        }
        let candidates = sink.finish()?;
        let mut published = Vec::new();
        let facts = OnceCell::new();
        let mut values = Vec::new();
        'candidate: for hit in candidates {
            let _span = self.instruments.span(module_path!().into());
            let flow = program.flows.get(hit.rule).ok_or(WalkError::Library)?;
            values.clear();
            for guard in &flow.conditions {
                for &CatalogRead { slot, property } in &guard.reads {
                    if !values
                        .iter()
                        .any(|(index, field, _)| (*index, *field) == (slot, property))
                    {
                        let capture = hit
                            .bindings
                            .get(usize::from(slot))
                            .ok_or(WalkError::Library)?;
                        let bytes = segment(source.into(), capture.start, capture.end)
                            .ok_or(WalkError::Library)?;
                        values.push((slot, property, self.worker.fact(bytes.into(), property)));
                    }
                }
                if holds(guard, &hit.bindings, source.into(), &values).is_none() {
                    continue 'candidate;
                }
            }
            let Some(candidate) = evaluate(flow, &hit) else {
                continue;
            };
            if let Some(request) = &flow.suppression {
                let shared = facts.get_or_init(|| {
                    let mut output = P::Facts::default();
                    self.policy.prepare(source, &mut output);
                    output
                });
                if self.policy.decide(
                    shared,
                    SuppressionRequest {
                        kind: request.kind,
                        argument: request.argument.as_ref().into(),
                        span: ByteSpan {
                            start: candidate.start.into(),
                            end: candidate.end.into(),
                        },
                    },
                ) == Disposition::Suppress
                {
                    continue;
                }
            }
            published.push(candidate);
        }
        let _publish = self
            .instruments
            .span(concat!(module_path!(), stringify!(.publish)).into());
        published.sort_unstable_by_key(|candidate| {
            (candidate.rule, candidate.id, candidate.start, candidate.end)
        });
        published.dedup();
        Ok(published)
    }
}

/// Borrowed file contents.
type SourceBytes = [u8];
/// Original source offsets.
type Coordinate = u32;
/// Arithmetic in the signed expression domain.
type SignedValue = i64;

/// Borrowed scalar values never enter a symbol dictionary.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Value<'a> {
    /// Byte slice in the rule or source.
    Bytes(Cow<'a, SourceBytes>),
    /// Coordinate or arithmetic result.
    Number(SignedValue),
}

/// Match a contiguous byte range in original coordinates.
fn segment(source: &SourceBytes, start: Coordinate, end: Coordinate) -> Option<&SourceBytes> {
    let (Ok(lo), Ok(hi)) = (usize::try_from(start), usize::try_from(end)) else {
        return None;
    };
    source.get(lo..hi)
}

/// Values already requested on one binding tuple.
type CatalogValues = [(Count, SyntaxProperty, SyntaxValue)];

/// Read source locations only when needed by a candidate.
fn property<'a>(
    slot: Capture,
    field: MatchProperty,
    source: &'a SourceBytes,
    values: &'a CatalogValues,
) -> Option<Value<'a>> {
    let number = match field {
        MatchProperty::Text => {
            return Some(Value::Bytes(segment(source, slot.start, slot.end)?.into()));
        }
        MatchProperty::Fact(fact) => {
            let (_, _, value) = values
                .iter()
                .find(|(index, property, _)| *index == slot.slot && *property == fact)?;
            return match value {
                SyntaxValue::Absent => None,
                SyntaxValue::Number(value) => Some(Value::Number((*value).into())),
                SyntaxValue::Text(text) => Some(Value::Bytes(text.as_bytes().into())),
            };
        }
        MatchProperty::Start => i64::from(slot.start),
        MatchProperty::End => i64::from(slot.end),
        MatchProperty::Line | MatchProperty::EndLine => {
            let position = if field == MatchProperty::Line {
                slot.start
            } else {
                slot.end.saturating_sub(1).max(slot.start)
            };
            let Ok(number) = i64::try_from(
                segment(source, 0, position)?
                    .split(|byte| *byte == b'\n')
                    .count(),
            ) else {
                return None;
            };
            number
        }
        MatchProperty::Column => {
            let Ok(number) = i64::try_from(
                segment(source, 0, slot.start)?
                    .rsplit(|byte| *byte == b'\n')
                    .next()?
                    .len(),
            ) else {
                return None;
            };
            number + 1
        }
    };
    Some(Value::Number(number))
}

/// Undefined operations cannot satisfy a predicate, including inequality.
fn scalar<'lhs>(
    expr: &'lhs MatchValue,
    bindings: &[Capture],
    source: &'lhs SourceBytes,
    values: &'lhs CatalogValues,
) -> Option<Value<'lhs>> {
    let read = |index: Count| bindings.get(usize::from(index));
    match expr {
        MatchValue::Bytes(text) => Some(Value::Bytes(text.as_ref().as_bytes().into())),
        MatchValue::Number(value) => Some(Value::Number(i64::from(*value))),
        MatchValue::Read(index, field) => property(*read(*index)?, *field, source, values),
        MatchValue::Between(lhs, rhs) => Some(Value::Bytes(
            segment(source, read(*lhs)?.end, read(*rhs)?.start)?.into(),
        )),
        MatchValue::StripPrefix(input, prefix) => {
            let Value::Bytes(text) = scalar(input, bindings, source, values)? else {
                return None;
            };
            let bytes = prefix.as_ref().as_bytes();
            Some(Value::Bytes(match text {
                Cow::Borrowed(text) => text.strip_prefix(bytes)?.into(),
                Cow::Owned(text) => text.strip_prefix(bytes)?.to_vec().into(),
            }))
        }
        MatchValue::Add(left, right) | MatchValue::Subtract(left, right) => {
            let Value::Number(lhs) = scalar(left, bindings, source, values)? else {
                return None;
            };
            let Value::Number(rhs) = scalar(right, bindings, source, values)? else {
                return None;
            };
            Some(Value::Number(if matches!(expr, MatchValue::Add(..)) {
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
    values: &CatalogValues,
) -> Option<()> {
    let test = &guard.condition;
    let left = scalar(&test.left, bindings, source, values)?;
    let right = scalar(&test.right, bindings, source, values)?;
    let order = left.cmp(&right);
    match test.comparison {
        Comparison::Equal => order == Ordering::Equal,
        Comparison::Unequal => order != Ordering::Equal,
        Comparison::Less => order == Ordering::Less,
        Comparison::Greater => order == Ordering::Greater,
        Comparison::AtMost => order != Ordering::Greater,
        Comparison::AtLeast => order != Ordering::Less,
        Comparison::Matches | Comparison::Excludes => {
            let Value::Bytes(bytes) = left else {
                return None;
            };
            guard.pattern.as_ref()?.is_match(&bytes) == (test.comparison == Comparison::Matches)
        }
    }
    .then_some(())
}

/// Resolve the output interval only for surviving, ordered bindings.
fn evaluate(flow: &CandidateFlow, hit: &AnchorHit) -> Option<BoundCandidate> {
    let first = hit.bindings.first()?;
    let (start, end) = match flow.extent {
        MatchExtent::Single => (first.start, first.end),
        MatchExtent::Span(index) => {
            let last = hit.bindings.get(usize::from(index))?;
            (first.start.min(last.start), first.end.max(last.end))
        }
        MatchExtent::Gap(index) => (first.end, hit.bindings.get(usize::from(index))?.start),
    };
    (start <= end).then_some(BoundCandidate {
        rule: hit.rule,
        id: first.id,
        start,
        end,
    })
}
