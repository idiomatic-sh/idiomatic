//! Surviving projections drive policy work. Rejected inputs publish nothing.
use super::interface::SharedFlowServicePort;
use crate::anchor_match::interface::AnchorMatchServicePort;
use crate::anchor_match::interface::AnchorSinkServicePort as _;
use crate::pack_compile::schema::{
    AnchorHit, AnchorProgram, BoundCandidate, CandidateFlow, Capture, CatalogRead, Guard,
};
use instrumentation::Instruments;
use rustc_hash::FxHashMap;
use ryo_language::NameText;
use ryo_language::SyntaxAcceptance;
use ryo_language::TokenDemand;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::policy::interface::PolicyServicePort;
use ryo_language::walk::concepts::syntax_session::interface::SyntaxSessionServicePort as _;
use ryo_language::walk::concepts::syntax_stream::interface::SyntaxStreamServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::ScopedAnnotation;
use ryo_language::walk::concepts::syntax_stream::schema::{
    Compatibility, Disposition, ExpressionKey, FloatPrecision, LiteralKey, SuppressionRequest,
    SyntaxItem, SyntaxValue,
};
use ryo_language::{ByteSpan, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    Comparison, MatchExtent, MatchProperty, MatchValue, PolicyRequest, PolicyScope, Series,
};
use ryo_table::table::types::Count;
use std::borrow::Cow;
use std::cell::{OnceCell, RefCell};
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

/// Maximum of one correlated column and the predicate that consumes it.
struct WindowMaximum<'a> {
    /// Aggregate comparison.
    guard: &'a Guard,
    /// Empty for an undefined arithmetic result.
    value: Option<SignedValue>,
}

/// Bytes occupied by fact keys and values.
type CatalogSize = usize;
/// Facts depend exclusively on a property and its captured bytes. All returned
/// spans are relative, so identical spellings can share the provider result.
#[derive(Default)]
struct Catalog {
    /// Owned keys never retain the input file.
    entries: FxHashMap<SyntaxProperty, FxHashMap<Box<SourceBytes>, SyntaxValue>>,
    /// Bytes accounted for by the keys and values of this generation.
    size: CatalogSize,
}

/// Heap storage owned by the value, with exact-sized slices.
fn owned_bytes(value: &SyntaxValue) -> CatalogSize {
    match value {
        SyntaxValue::Text(text) => text.capacity(),
        SyntaxValue::Expression(key) => {
            key.shape.len()
                + size_of_val(&*key.literals)
                + key
                    .literals
                    .iter()
                    .map(|literal| match literal {
                        LiteralKey::Integer(suffix) => suffix.len(),
                        LiteralKey::Single(_)
                        | LiteralKey::Double(_)
                        | LiteralKey::Inferred(..) => 0,
                    })
                    .sum::<CatalogSize>()
        }
        SyntaxValue::Items(items) => {
            size_of_val(&**items) + items.iter().map(|item| item.key.len()).sum::<CatalogSize>()
        }
        SyntaxValue::FloatOrder { key, precision } => {
            key.capacity()
                + match precision {
                    FloatPrecision::Inferred(single) => single.capacity(),
                    FloatPrecision::Single | FloatPrecision::Double => 0,
                }
        }
        SyntaxValue::Absent | SyntaxValue::Number(_) => 0,
    }
}

/// File-local execution services.
pub(super) struct SharedFlowService<'a, W, P, A, I> {
    /// Registered grammar.
    worker: &'a W,
    /// Pack policy.
    policy: &'a P,
    /// File-local matcher factory.
    sessions: A,
    /// Relative facts of this grammar worker.
    catalog: RefCell<Catalog>,
    /// Caller measurements.
    instruments: I,
}
impl<'a, W, P, A, I> SharedFlowService<'a, W, P, A, I>
where
    I: Instruments,
{
    /// Rotate before insertion. Oversized facts live only for their requesting row.
    fn read(
        &self,
        cache: &mut Catalog,
        bytes: &SourceBytes,
        property: SyntaxProperty,
    ) -> SyntaxValue
    where
        W: SyntaxStreamServicePort,
    {
        let budget = 1024 * 1024;
        if let Some(value) = cache
            .entries
            .get(&property)
            .and_then(|column| column.get(bytes))
        {
            return value.clone();
        }
        let value = self.worker.fact(bytes.into(), property);
        let size = bytes.len()
            + size_of::<Box<SourceBytes>>()
            + size_of::<SyntaxValue>()
            + owned_bytes(&value);
        if size <= budget {
            if cache.size + size > budget {
                cache.entries.clear();
                cache.size = 0;
            }
            cache.size += size;
            let _old = cache
                .entries
                .entry(property)
                .or_default()
                .insert(bytes.into(), value.clone());
        }
        value
    }
    /// Evaluate a numeric window only on this terminal's correlated witnesses.
    fn column(input: &Series, rows: &[PendingRow]) -> Option<Vec<SignedValue>> {
        let read = |expr| Self::column(expr, rows);
        match input {
            Series::Start(slot) => rows
                .iter()
                .map(|(row, _)| Some(i64::from(row.bindings.get(usize::from(*slot))?.start)))
                .collect(),
            Series::Column(slot, field) => rows
                .iter()
                .map(|(_, facts)| {
                    let (_, _, SyntaxValue::Number(number)) = facts
                        .iter()
                        .find(|(index, property, _)| index == slot && property == field)?
                    else {
                        return None;
                    };
                    Some(i64::from(*number))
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
    /// Canonicalize accepted spans after all candidate predicates.
    fn publish(&self, published: &mut Vec<BoundCandidate>) {
        let _span = self
            .instruments
            .span(concat!(module_path!(), stringify!(.publish)).into());
        published.sort_unstable_by_key(|candidate| {
            (candidate.rule, candidate.id, candidate.start, candidate.end)
        });
        published.dedup();
    }
    /// Resolve policy only on a surviving diagnostic.
    fn disposition(
        &self,
        request: &PolicyRequest,
        annotations: &[ScopedAnnotation],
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
            self.policy.prepare(source, annotations, &mut output);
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
    /// Expand and filter each correlated row before evaluating grouped predicates.
    fn select(
        &self,
        program: &AnchorProgram,
        source: ByteSlice<'_>,
        locations: &Locations<'_>,
        candidates: Vec<AnchorHit>,
    ) -> Result<Vec<BoundCandidate>, WalkError>
    where
        W: SyntaxStreamServicePort,
        P: PolicyServicePort,
    {
        let mut published = Vec::new();
        let policy_facts = OnceCell::new();
        let mut publish = |hit: &AnchorHit, flow: &CandidateFlow| -> Result<(), WalkError> {
            if let Some(candidate) = evaluate(flow, hit, locations, source.into()) {
                if let Some(request) = &flow.suppression
                    && self.disposition(
                        request,
                        &locations.annotations,
                        &policy_facts,
                        source,
                        hit,
                        candidate,
                    )? == Disposition::Suppress
                {
                    return Ok(());
                }
                published.push(candidate);
            }
            Ok(())
        };

        let mut catalog = self.catalog.borrow_mut();
        let mut values = Vec::new();
        let mut pending = Vec::new();
        let mut groups = BTreeMap::new();
        for original in candidates {
            let flow = program.flows.get(original.rule).ok_or(WalkError::Library)?;
            // Keep immutable owners for fact reads even when a collection projects item coordinates.
            let owners = flow.collection.then(|| original.bindings.clone());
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
                        let capture = owners
                            .as_ref()
                            .unwrap_or(&hit.bindings)
                            .get(usize::from(slot))
                            .ok_or(WalkError::Library)?;
                        let bytes = segment(source.into(), capture.start, capture.end)
                            .ok_or(WalkError::Library)?;
                        let fact = self.read(&mut catalog, bytes, property);
                        if let SyntaxValue::Items(elements) = &fact {
                            expand(&mut pending, &hit, *capture, property, elements, &values)?;
                            continue 'candidate;
                        }
                        values.push((slot, property, fact));
                    }
                    if !matches!(
                        guard.condition.left,
                        MatchValue::Maximum(_) | MatchValue::SameSet(..)
                    ) && holds(
                        guard,
                        &hit.bindings,
                        source.into(),
                        locations,
                        &values,
                        None,
                    )
                    .is_none()
                    {
                        continue 'candidate;
                    }
                }
                if flow.aggregate {
                    let key = hit.bindings.first().ok_or(WalkError::Library)?;
                    groups
                        .entry((hit.rule, key.id, key.start, key.end))
                        .or_insert_with(Vec::new)
                        .push((hit, std::mem::take(&mut values)));
                } else {
                    publish(&hit, flow)?;
                }
            }
        }
        for ((rule, ..), group) in groups {
            let flow = program.flows.get(rule).ok_or(WalkError::Library)?;
            let maxima = Self::windows(flow, &group, source.into());
            for (hit, facts) in group {
                if maxima.iter().all(|WindowMaximum { guard, value }| {
                    holds(
                        guard,
                        &hit.bindings,
                        source.into(),
                        locations,
                        &facts,
                        *value,
                    )
                    .is_some()
                }) {
                    publish(&hit, flow)?;
                }
            }
        }
        Ok(published)
    }
    /// Compute each window on the correlated rows of a single projection.
    fn windows<'g>(
        flow: &'g CandidateFlow,
        group: &[PendingRow],
        source: &SourceBytes,
    ) -> Vec<WindowMaximum<'g>> {
        flow.conditions
            .iter()
            .filter_map(|guard| {
                if let MatchValue::SameSet(lhs, rhs) = guard.condition.left {
                    let column = |slot: Count| {
                        group
                            .iter()
                            .map(|(hit, _)| {
                                let item = hit.bindings.get(usize::from(slot))?;
                                segment(source, item.start, item.end)
                            })
                            .collect::<Option<BTreeSet<_>>>()
                    };
                    return Some(WindowMaximum {
                        guard,
                        value: column(lhs)
                            .zip(column(rhs))
                            .map(|(left, right)| i64::from(left == right)),
                    });
                }
                let MatchValue::Maximum(input) = &guard.condition.left else {
                    return None;
                };
                let maximum =
                    Self::column(input, group).and_then(|column| column.into_iter().max());
                Some(WindowMaximum {
                    guard,
                    value: maximum,
                })
            })
            .collect()
    }
    /// Construct one worker.
    pub(super) fn new(worker: &'a W, policy: &'a P, sessions: A, instruments: I) -> Self {
        Self {
            worker,
            policy,
            sessions,
            catalog: RefCell::default(),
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
        let mut annotations = Vec::new();
        let status =
            W::Session::from((self.worker, &mut sink)).visit(source, demand, &mut annotations)?;
        match status {
            SyntaxAcceptance::Rejected => return Err(WalkError::Rejected),
            SyntaxAcceptance::Undetermined => return Err(WalkError::Library),
            SyntaxAcceptance::Accepted => {}
        }
        let mut candidates = sink.finish()?;
        let locations = Locations {
            annotations,
            file,
            starts: OnceCell::new(),
        };
        // Guards over borrowed bytes and coordinates run before allocating a fact cache.
        candidates.retain(|hit| {
            program.flows.get(hit.rule).is_none_or(|flow| {
                let prefix = |slot: Count| {
                    let binding = hit.bindings.get(usize::from(slot))?;
                    let bytes = segment(source.into(), binding.start, binding.end)?;
                    Some(self.worker.expression_prefix(bytes.into()))
                };
                flow.conditions.iter().all(|guard| {
                    if let (
                        Comparison::Equal,
                        MatchValue::Read(lhs, MatchProperty::Fact(SyntaxProperty::ExpressionKey)),
                        MatchValue::Read(rhs, MatchProperty::Fact(SyntaxProperty::ExpressionKey)),
                    ) = (
                        &guard.condition.comparison,
                        &guard.condition.left,
                        &guard.condition.right,
                    ) && let (Some(left), Some(right)) = (prefix(*lhs), prefix(*rhs))
                    {
                        return left
                            .zip(right)
                            .all(|(left_byte, right_byte)| left_byte == right_byte);
                    }
                    true
                }) && flow.early.iter().all(|guard| {
                    holds(guard, &hit.bindings, source.into(), &locations, &[], None).is_some()
                })
            })
        });
        if candidates.is_empty() {
            return Ok(Vec::new());
        }
        let _span = self.instruments.span(module_path!().into());

        let mut published = self.select(program, source, &locations, candidates)?;
        self.publish(&mut published);
        Ok(published)
    }
}

/// Borrowed file contents.
type SourceBytes = [u8];
/// Original source offsets.
type Coordinate = u32;
/// Arithmetic in the signed expression domain.
type SignedValue = i64;

/// Canonical ordered bytes.
type OrderKey = str;
/// Borrowed scalar values never enter a symbol dictionary.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Value<'a> {
    /// Byte slice in the rule or source.
    Bytes(Cow<'a, SourceBytes>),
    /// Coordinate or arithmetic result.
    Number(SignedValue),
    /// Contextual expression comparison.
    Expression(&'a ExpressionKey),
    /// Compare inferred floating literals at the precision of their peer.
    Float(&'a OrderKey, &'a FloatPrecision),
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

/// Byte index into the borrowed source.
type SourceIndex = usize;

/// Line starts are indexed at most once on the first coordinate read.
struct Locations<'a> {
    /// Scopes recorded during the grammar visit.
    annotations: Vec<ScopedAnnotation>,
    /// Repository-relative path.
    file: NameText<'a>,
    /// Start offset of each line including the first.
    starts: OnceCell<Vec<SourceIndex>>,
}

/// Store line starts once for all guards and projections of the file.
fn line_starts<'a>(file: &'a Locations<'_>, source: &SourceBytes) -> &'a [SourceIndex] {
    file.starts.get_or_init(|| {
        std::iter::once(0)
            .chain(
                source
                    .iter()
                    .enumerate()
                    .filter_map(|(index, byte)| (*byte == b'\n').then_some(index + 1)),
            )
            .collect()
    })
}
/// Read source locations only when needed by a candidate.
fn property<'a>(
    slot: Capture,
    field: MatchProperty,
    source: &'a SourceBytes,
    file: &Locations<'a>,
    values: &'a CatalogValues,
) -> Option<Value<'a>> {
    let number = match field {
        MatchProperty::File => return Some(Value::Bytes(file.file.0.as_bytes().into())),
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
                SyntaxValue::FloatOrder { key, precision } => Some(Value::Float(key, precision)),
                SyntaxValue::Expression(key) => Some(Value::Expression(key)),
                SyntaxValue::Text(text) => Some(Value::Bytes(text.as_bytes().into())),
            };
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
            let starts = line_starts(file, source);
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
    Some(Value::Number(number))
}

/// Undefined operations cannot satisfy a predicate, including inequality.
fn scalar<'lhs>(
    expr: &'lhs MatchValue,
    bindings: &[Capture],
    source: &'lhs SourceBytes,
    file: &Locations<'lhs>,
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
        MatchValue::Maximum(_) | MatchValue::SameSet(..) => Some(Value::Number(maximum?)),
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
    file: &Locations<'_>,
    values: &CatalogValues,
    maximum: Option<SignedValue>,
) -> Option<()> {
    let test = &guard.condition;
    let left = scalar(&test.left, bindings, source, file, values, maximum)?;
    let right = scalar(&test.right, bindings, source, file, values, maximum)?;
    let order = match (&left, &right) {
        (Value::Expression(lhs), Value::Expression(rhs))
            if Compatibility::from((*lhs, *rhs)) == Compatibility::Compatible =>
        {
            Ordering::Equal
        }
        (
            Value::Float(_, FloatPrecision::Inferred(single)),
            Value::Float(rhs, FloatPrecision::Single),
        ) => single.as_str().cmp(rhs),
        (
            Value::Float(lhs, FloatPrecision::Single),
            Value::Float(_, FloatPrecision::Inferred(single)),
        ) => (*lhs).cmp(single.as_str()),
        (Value::Float(lhs, _), Value::Float(rhs, _)) => lhs.cmp(rhs),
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
            let Value::Bytes(bytes) = left else {
                return None;
            };
            guard.pattern.as_ref()?.is_match(&bytes) == (test.comparison == Comparison::Matches)
        }
    }
    .then_some(())
}

/// Resolve the output interval only for surviving, ordered bindings.
fn evaluate(
    flow: &CandidateFlow,
    hit: &AnchorHit,
    file: &Locations<'_>,
    source: &SourceBytes,
) -> Option<BoundCandidate> {
    let first = hit.bindings.first()?;
    let (start, end) = match flow.extent {
        MatchExtent::Single => (first.start, first.end),
        MatchExtent::Span(index) => {
            let last = hit.bindings.get(usize::from(index))?;
            (first.start.min(last.start), first.end.max(last.end))
        }
        MatchExtent::FromLine(index) | MatchExtent::LineUntil(index) => {
            let starts = line_starts(file, source);
            let last = hit.bindings.get(usize::from(index))?;
            let Ok(pos) = usize::try_from(first.start.min(last.start)) else {
                return None;
            };
            let line = starts.partition_point(|start| *start <= pos);
            let Ok(begin) = u32::try_from(*starts.get(line.checked_sub(1)?)?) else {
                return None;
            };
            (
                begin,
                if matches!(flow.extent, MatchExtent::LineUntil(_)) {
                    last.start
                } else {
                    first.end.max(last.end)
                },
            )
        }
        MatchExtent::ThroughLine(index) => {
            let last = hit.bindings.get(usize::from(index))?;
            let Ok(pos) = usize::try_from(last.end.saturating_sub(1).max(last.start)) else {
                return None;
            };
            let starts = line_starts(file, source);
            let line = starts.partition_point(|start| *start <= pos);
            let Ok(end) = u32::try_from(starts.get(line).copied().unwrap_or(source.len())) else {
                return None;
            };
            (first.start, end)
        }
        MatchExtent::Since(index) => (first.end, hit.bindings.get(usize::from(index))?.end),
        MatchExtent::Until(index) => (first.start, hit.bindings.get(usize::from(index))?.start),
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
    elements: &[SyntaxItem],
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
        projected.push((slot, property, SyntaxValue::Text(item.key.to_string())));
        pending.push((next, projected));
    }

    Ok(())
}
