//! Surviving projections drive policy work. Rejected inputs publish nothing.
use super::interface::SharedFlowServicePort;
use crate::anchor_match::interface::AnchorMatchServicePort;
use crate::anchor_match::interface::AnchorSinkServicePort as _;
use crate::pack_compile::schema::{
    AnchorHit, AnchorProgram, BoundCandidate, CandidateFlow, Capture, CatalogRead, Guard,
};
use instrumentation::Instruments;
use ryo_language::NameText;
use ryo_language::SyntaxAcceptance;
use ryo_language::TokenDemand;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::policy::interface::PolicyServicePort;
use ryo_language::walk::concepts::syntax_session::interface::SyntaxSessionServicePort as _;
use ryo_language::walk::concepts::syntax_stream::interface::SyntaxStreamServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::{
    Disposition, SuppressionRequest, SyntaxItem, SyntaxValue,
};
use ryo_language::{ByteSpan, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    Comparison, MatchExtent, MatchProperty, MatchValue, PolicyRequest, PolicyScope, Series,
};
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
    /// Evaluate a numeric window only on this terminal's correlated witnesses.
    fn column(
        &self,
        input: &Series,
        rows: &[AnchorHit],
        source: &SourceBytes,
    ) -> Option<Vec<SignedValue>>
    where
        W: SyntaxStreamServicePort,
    {
        let read = |expr| self.column(expr, rows, source);
        match input {
            Series::Column(slot, field) => rows
                .iter()
                .map(|row| {
                    let capture = row.bindings.get(usize::from(*slot))?;
                    let SyntaxValue::Number(number) = self
                        .worker
                        .fact(segment(source, capture.start, capture.end)?.into(), *field)
                    else {
                        return None;
                    };
                    Some(i64::from(number))
                })
                .collect(),
            Series::Difference(lhs, rhs) => read(lhs)?
                .into_iter()
                .zip(read(rhs)?)
                .map(|(left, right)| left.checked_sub(right))
                .collect(),
            Series::PriorMax(values, keys) => {
                let mut output = read(values)?;
                let mut order = read(keys)?
                    .into_iter()
                    .zip(output.iter_mut())
                    .collect::<Vec<_>>();
                order.sort_by_key(|(key, _)| *key);
                let mut maximum = None;
                for (_, value) in order {
                    let current = *value;
                    *value = maximum.unwrap_or(current);
                    maximum = Some(current.max(*value));
                }
                Some(output)
            }
        }
    }
    /// Resolve policy only on a surviving diagnostic.
    fn disposition(
        &self,
        request: &PolicyRequest,
        facts: &OnceCell<P::Facts>,
        source: ByteSlice<'_>,
        hit: &AnchorHit,
        candidate: BoundCandidate,
    ) -> Result<Disposition, WalkError>
    where
        P: PolicyServicePort,
    {
        let shared = facts.get_or_init(|| {
            let mut output = P::Facts::default();
            self.policy.prepare(source, &mut output);
            output
        });
        let (start, end) = if let PolicyScope::Binding(index) = request.owner {
            let owner = hit
                .bindings
                .get(usize::from(index))
                .ok_or(WalkError::Library)?;
            (owner.start, owner.end)
        } else {
            (candidate.start, candidate.end)
        };
        Ok(self.policy.decide(
            shared,
            SuppressionRequest {
                kind: request.kind,
                argument: request.argument.as_ref().into(),
                span: ByteSpan {
                    start: start.into(),
                    end: end.into(),
                },
            },
        ))
    }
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
        file: NameText<'_>,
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
        let mut pending = Vec::new();
        let mut remaining = candidates.into_iter().peekable();
        while let Some(original) = remaining.next() {
            let _span = self.instruments.span(module_path!().into());
            let flow = program.flows.get(original.rule).ok_or(WalkError::Library)?;
            let mut group = Vec::new();
            if flow
                .conditions
                .iter()
                .any(|guard| matches!(guard.condition.left, MatchValue::Maximum(_)))
            {
                while let Some(row) = remaining.next_if(|row| {
                    row.rule == original.rule && row.bindings.first() == original.bindings.first()
                }) {
                    group.push(row);
                }
                group.push(original.clone());
            }
            pending.push((original, Vec::new()));
            'candidate: while let Some((hit, items)) = pending.pop() {
                values.clear();
                values.extend(items);
                for guard in &flow.conditions {
                    for &CatalogRead { slot, property } in &guard.reads {
                        if values
                            .iter()
                            .any(|(index, field, _)| (*index, *field) == (slot, property))
                        {
                            continue;
                        }
                        let capture = hit
                            .bindings
                            .get(usize::from(slot))
                            .ok_or(WalkError::Library)?;
                        let bytes = segment(source.into(), capture.start, capture.end)
                            .ok_or(WalkError::Library)?;
                        let fact = self.worker.fact(bytes.into(), property);
                        if let SyntaxValue::Items(elements) = fact {
                            expand(&mut pending, &hit, *capture, property, elements, &values)?;
                            continue 'candidate;
                        }
                        values.push((slot, property, fact));
                    }
                    let maximum = if let MatchValue::Maximum(input) = &guard.condition.left {
                        self.column(input, &group, source.into())
                            .and_then(|column| column.into_iter().max())
                    } else {
                        None
                    };
                    if holds(guard, &hit.bindings, source.into(), file, &values, maximum).is_none()
                    {
                        continue 'candidate;
                    }
                }
                let Some(candidate) = evaluate(flow, &hit) else {
                    continue;
                };
                if let Some(request) = &flow.suppression
                    && self.disposition(request, &facts, source, &hit, candidate)?
                        == Disposition::Suppress
                {
                    continue;
                }
                published.push(candidate);
            }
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
    file: NameText<'a>,
    values: &'a CatalogValues,
) -> Option<Value<'a>> {
    let number = match field {
        MatchProperty::File => return Some(Value::Bytes(file.0.as_bytes().into())),
        MatchProperty::Text => {
            return Some(Value::Bytes(segment(source, slot.start, slot.end)?.into()));
        }
        MatchProperty::Fact(fact) => {
            let (_, _, value) = values
                .iter()
                .find(|(index, property, _)| *index == slot.slot && *property == fact)?;
            return match value {
                SyntaxValue::Absent | SyntaxValue::Items(_) => None,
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
    file: NameText<'lhs>,
    values: &'lhs CatalogValues,
    maximum: Option<SignedValue>,
) -> Option<Value<'lhs>> {
    let read = |index: Count| bindings.get(usize::from(index));
    match expr {
        MatchValue::Bytes(text) => Some(Value::Bytes(text.as_ref().as_bytes().into())),
        MatchValue::Number(value) => Some(Value::Number(i64::from(*value))),
        MatchValue::Read(index, field) => property(*read(*index)?, *field, source, file, values),
        MatchValue::Between(lhs, rhs) => Some(Value::Bytes(
            segment(source, read(*lhs)?.end, read(*rhs)?.start)?.into(),
        )),
        MatchValue::Maximum(_) => Some(Value::Number(maximum?)),
        MatchValue::BitLength(input, base) => {
            let Value::Bytes(digits) = scalar(input, bindings, source, file, values, maximum)?
            else {
                return None;
            };
            let Value::Number(base) = scalar(base, bindings, source, file, values, maximum)? else {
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
            Some(Value::Number(i64::from(value.bit_width())))
        }
        MatchValue::StripSuffix(input, prefix) | MatchValue::StripPrefix(input, prefix) => {
            let Value::Bytes(text) = scalar(input, bindings, source, file, values, maximum)? else {
                return None;
            };
            let bytes = prefix.as_ref().as_bytes();
            Some(Value::Bytes(match text {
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
            let Value::Number(lhs) = scalar(left, bindings, source, file, values, maximum)? else {
                return None;
            };
            let Value::Number(rhs) = scalar(right, bindings, source, file, values, maximum)? else {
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
    file: NameText<'_>,
    values: &CatalogValues,
    maximum: Option<SignedValue>,
) -> Option<()> {
    let test = &guard.condition;
    let left = scalar(&test.left, bindings, source, file, values, maximum)?;
    let right = scalar(&test.right, bindings, source, file, values, maximum)?;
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
        rule: flow.rule,
        id: first.id,
        start,
        end,
    })
}

/// Pending rows paired with the facts materialized before expansion.
type PendingRow = (AnchorHit, Vec<(Count, SyntaxProperty, SyntaxValue)>);

/// Expand a collection inside its own binding. Coordinates remain relative
/// to the original file, and sibling bindings keep their identities.
fn expand(
    pending: &mut Vec<PendingRow>,
    hit: &AnchorHit,
    capture: Capture,
    property: SyntaxProperty,
    elements: Vec<SyntaxItem>,
    values: &CatalogValues,
) -> Result<(), WalkError> {
    let slot = capture.slot;
    for item in elements {
        let mut next = hit.clone();
        let target = next
            .bindings
            .get_mut(usize::from(slot))
            .ok_or(WalkError::Library)?;
        target.start = capture
            .start
            .checked_add(u32::from(item.span.start))
            .ok_or(WalkError::Library)?;
        target.end = capture
            .start
            .checked_add(u32::from(item.span.end))
            .ok_or(WalkError::Library)?;
        if target.start > target.end || target.end > capture.end {
            return Err(WalkError::Library);
        }
        let mut projected = values.to_vec();
        projected.push((slot, property, SyntaxValue::Text(item.key)));
        pending.push((next, projected));
    }

    Ok(())
}
