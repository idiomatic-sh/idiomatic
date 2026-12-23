//! Surviving projections drive policy work. Rejected inputs publish nothing.
use super::concepts::directives::interface::DirectivesServicePort;
use super::concepts::flow_reachability::interface::FlowReachabilityServicePort;
use super::interface::SharedFlowServicePort;
use super::schema::{
    DirectiveBatch, FactDomain, FactStorage, FileLocations, GuardEvaluation, ItemText, Projections,
    SpellingCatalog, WindowMaximum,
};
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
use ryo_language::walk::concepts::syntax_stream::schema::ScopedAnnotation;
use ryo_language::walk::concepts::syntax_stream::schema::{
    Disposition, FileFacts, SuppressionRequest, SyntaxItem, SyntaxValue,
};

use crate::anchor_match::schema::{FileCoordinates, GuardTest, SourceLineOffsets};
use ryo_language::{ByteSpan, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    Comparison, MatchExtent, MatchProperty, MatchValue, PolicyRequest, PolicyScope, Series,
};
use ryo_table::table::types::Count;
use std::cell::{OnceCell, RefCell};

use std::collections::{BTreeMap, BTreeSet};

/// Borrowed file contents.
type SourceBytes = [u8];
/// Byte index into the borrowed source.
type SourceIndex = usize;
/// Original source offsets.
type Coordinate = u32;
/// Arithmetic in the signed expression domain.
type SignedValue = i64;

/// Facts already materialized for this capture tuple.
type CatalogValues = [(Count, SyntaxProperty, SyntaxValue)];

/// Pending rows paired with the facts materialized before expansion.
type PendingRow = (AnchorHit, Vec<(Count, SyntaxProperty, SyntaxValue)>);
/// A row was not expanded into new witnesses.
type Retained = bool;
/// Match a contiguous byte range in original coordinates.
fn segment(source: &SourceBytes, start: Coordinate, end: Coordinate) -> Option<&SourceBytes> {
    let (Ok(lo), Ok(hi)) = (usize::try_from(start), usize::try_from(end)) else {
        return None;
    };
    source.get(lo..hi)
}

/// Store line starts once for all guards and projections of the file.
fn line_starts<'a>(file: &'a FileLocations<'_>, source: &SourceBytes) -> &'a [SourceIndex] {
    &file
        .file
        .starts
        .get_or_init(|| SourceLineOffsets::from(source))
        .0
}
/// File-local execution services.
pub(super) struct SharedFlowService<'a, W: SyntaxStreamServicePort, P, A, D, G, I> {
    /// Comment policy.
    directives: D,
    /// Region-local path evaluator.
    reachability: G,
    /// Registered grammar.
    worker: &'a W,
    /// Pack policy.
    policy: &'a P,
    /// File-local matcher factory.
    sessions: A,
    /// Relative facts of this grammar worker.
    catalog: RefCell<SpellingCatalog<W::Storage>>,
    /// Caller measurements.
    instruments: I,
}
impl<'a, W: SyntaxStreamServicePort, P, A, D, G, I> SharedFlowService<'a, W, P, A, D, G, I>
where
    I: Instruments,
    D: DirectivesServicePort,
    G: FlowReachabilityServicePort,
    A: AnchorMatchServicePort,
{
    /// Rotate before insertion. Oversized facts live only for their requesting row.
    fn read(
        &self,
        cache: &mut SpellingCatalog<W::Storage>,
        file: NameText<'_>,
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
        let value = self
            .worker
            .fact(&mut cache.storage, file, bytes.into(), property);
        let size = bytes.len()
            + size_of::<Box<SourceBytes>>()
            + size_of::<SyntaxValue>()
            + FactStorage::from(&value).0;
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
    /// Read only the columns in this guard. An expanded collection schedules its own rows.
    fn materialize(
        &self,
        guard: &Guard,
        hit: &AnchorHit,
        bindings: &[Capture],
        state: &mut GuardEvaluation<'_, '_, W::Storage>,
    ) -> Result<Retained, WalkError>
    where
        W: SyntaxStreamServicePort,
    {
        let GuardEvaluation {
            flow,
            source,
            locations,
            catalog,
            pending,
            values,
        } = state;
        let source = *source;
        for &CatalogRead { slot, property } in &guard.reads {
            if values
                .iter()
                .any(|(index, field, _)| (*index, *field) == (slot, property))
            {
                continue;
            }
            let capture = bindings.get(usize::from(slot)).ok_or(WalkError::Library)?;
            let bytes =
                segment(source.into(), capture.start, capture.end).ok_or(WalkError::Library)?;
            let fact = if flow.contextual.contains(&CatalogRead { slot, property }) {
                let span = ByteSpan {
                    start: capture.start.into(),
                    end: capture.end.into(),
                };
                locations
                    .answers
                    .get(&(span, property))
                    .ok_or(WalkError::Library)?
                    .clone()
            } else {
                self.read(catalog, locations.file.file, bytes, property)
            };
            let FactDomain = FactDomain::try_from((property, &fact))?;
            if let MatchValue::Path(query) = &guard.condition.right {
                let SyntaxValue::Number(index) = fact else {
                    return Ok(false);
                };
                let entry =
                    usize::try_from(i64::from(index)).map_err(|_error| WalkError::Library)?;
                for span in
                    self.reachability
                        .paths(&locations.graph, entry.into(), query, *capture)?
                {
                    let mut next = hit.clone();
                    let target = next
                        .bindings
                        .get_mut(usize::from(slot))
                        .ok_or(WalkError::Library)?;
                    target.start = span.start.into();
                    target.end = span.end.into();
                    let mut projected = values.clone();
                    projected.push((slot, property, SyntaxValue::Number(index)));
                    pending.push((next, projected));
                }
                return Ok(false);
            }
            if let SyntaxValue::Items(elements) = &fact {
                expand(pending, hit, *capture, property, elements, values)?;
                return Ok(false);
            }
            values.push((slot, property, fact));
        }
        Ok(matches!(guard.condition.right, MatchValue::Path(_))
            || matches!(
                guard.condition.left,
                MatchValue::Maximum(_) | MatchValue::DistinctCount(_) | MatchValue::SameSet(..)
            )
            || self.sessions.matches_guard(GuardTest {
                guard,
                bindings: &hit.bindings,
                source: source.into(),
                file: &locations.file,
                values,
                maximum: None,
            }))
    }
    /// Expand and filter each correlated row before evaluating grouped predicates.
    fn select(
        &self,
        program: &AnchorProgram,
        source: ByteSlice<'_>,
        locations: &FileLocations<'_>,
        candidates: Vec<AnchorHit>,
    ) -> Result<Vec<BoundCandidate>, WalkError>
    where
        W: SyntaxStreamServicePort,
        P: PolicyServicePort,
    {
        let mut output = Projections::default();
        let mut catalog = self.catalog.borrow_mut();
        catalog.entries.clear();
        catalog.size = 0;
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
                    if !self.materialize(
                        guard,
                        &hit,
                        owners.as_ref().unwrap_or(&hit.bindings),
                        &mut GuardEvaluation {
                            flow,
                            source,
                            locations,
                            catalog: &mut catalog,
                            pending: &mut pending,
                            values: &mut values,
                        },
                    )? {
                        continue 'candidate;
                    }
                }
                if flow.aggregate {
                    let key = projection_key(flow.extent, &hit).ok_or(WalkError::Library)?;
                    groups
                        .entry((hit.rule, key.id, key.start, key.end))
                        .or_insert_with(Vec::new)
                        .push((hit, std::mem::take(&mut values)));
                } else {
                    self.project(&hit, flow, locations, source, &mut output)?;
                }
            }
        }
        for ((rule, ..), group) in groups {
            let flow = program.flows.get(rule).ok_or(WalkError::Library)?;
            let maxima = Self::windows(flow, &group, source.into());
            for (hit, facts) in group {
                if maxima.iter().all(|WindowMaximum { guard, value }| {
                    self.sessions.matches_guard(GuardTest {
                        guard,
                        bindings: &hit.bindings,
                        source: source.into(),
                        file: &locations.file,
                        values: &facts,
                        maximum: *value,
                    })
                }) {
                    self.project(&hit, flow, locations, source, &mut output)?;
                }
            }
        }
        let Projections {
            mut published,
            mut governed,
            earliest,
            excluded,
            ..
        } = output;
        if !governed.is_empty() {
            self.directives.apply(DirectiveBatch {
                program,
                source: source.into(),
                starts: line_starts(locations, source.into()),
                comments: &locations.comments,
                rows: &mut governed,
                published: &mut published,
            })?;
        }
        published.retain(|item| {
            !excluded.contains(&((item.rule, item.id), (item.start, item.end)))
                && earliest
                    .get(&(item.rule, item.id))
                    .is_none_or(|span| *span == (item.start, item.end))
        });
        Ok(published)
    }
    /// Collect one row under its projection and policy.
    fn project(
        &self,
        hit: &AnchorHit,
        flow: &CandidateFlow,
        locations: &FileLocations<'_>,
        source: ByteSlice<'_>,
        output: &mut Projections<P::Facts>,
    ) -> Result<(), WalkError>
    where
        P: PolicyServicePort,
    {
        if let Some(candidate) = evaluate(flow, hit, locations, source.into()) {
            if matches!(flow.extent, MatchExtent::Exclude(_)) {
                let _present = output.excluded.insert((
                    (candidate.rule, candidate.id),
                    (candidate.start, candidate.end),
                ));
                return Ok(());
            }
            if flow.extent == MatchExtent::First {
                let span = (candidate.start, candidate.end);
                let first = output
                    .earliest
                    .entry((candidate.rule, candidate.id))
                    .or_insert(span);
                *first = span.min(*first);
            }
            if let Some(request) = &flow.suppression
                && self.disposition(
                    request,
                    &locations.annotations,
                    &output.policy,
                    source,
                    hit,
                    candidate,
                )? == Disposition::Suppress
            {
                return Ok(());
            }
            if flow.comment.is_some() && !locations.comments.is_empty() {
                output.governed.push((candidate, hit.rule));
            } else {
                output.published.push(candidate);
            }
        }
        Ok(())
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
                if let MatchValue::DistinctCount(input) = &guard.condition.left {
                    let value = Self::column(input, group).and_then(|column| {
                        let Ok(size) =
                            i64::try_from(column.into_iter().collect::<BTreeSet<_>>().len())
                        else {
                            return None;
                        };
                        Some(size)
                    });
                    return Some(WindowMaximum { guard, value });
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
    pub(super) fn new(
        directives: D,
        reachability: G,
        worker: &'a W,
        policy: &'a P,
        sessions: A,
        instruments: I,
    ) -> Self {
        Self {
            directives,
            reachability,
            worker,
            policy,
            sessions,
            catalog: RefCell::default(),
            instruments,
        }
    }
}
impl<W, P, A, D, G, I> SharedFlowServicePort for SharedFlowService<'_, W, P, A, D, G, I>
where
    A: AnchorMatchServicePort,
    W: SyntaxStreamServicePort,
    P: PolicyServicePort,
    I: Instruments,
    D: DirectivesServicePort,
    G: FlowReachabilityServicePort,
{
    type Policy = P;
    fn execute(
        &self,
        program: &AnchorProgram,
        file: NameText<'_>,
        source: ByteSlice<'_>,
    ) -> Result<Vec<BoundCandidate>, WalkError> {
        self.run_file(program, file, source, None)
    }
    fn execute_diagnosed(
        &self,
        program: &AnchorProgram,
        file: NameText<'_>,
        source: ByteSlice<'_>,
        diagnostics: &mut Vec<ByteSpan>,
    ) -> Result<Vec<BoundCandidate>, WalkError> {
        self.run_file(program, file, source, Some(diagnostics))
    }
}

impl<
    W: SyntaxStreamServicePort,
    P: PolicyServicePort,
    A: AnchorMatchServicePort,
    D: DirectivesServicePort,
    G: FlowReachabilityServicePort,
    I: Instruments,
> SharedFlowService<'_, W, P, A, D, G, I>
{
    /// Request provider diagnostics only when the caller supplied a destination.
    fn run_file(
        &self,
        program: &AnchorProgram,
        file: NameText<'_>,
        source: ByteSlice<'_>,
        diagnostics: Option<&mut Vec<ByteSpan>>,
    ) -> Result<Vec<BoundCandidate>, WalkError> {
        let coordinates = FileCoordinates::from(file);
        let mut sink = self.sessions.open(program, source, &coordinates);
        let demand = if program.leaves {
            TokenDemand::WithTokens
        } else {
            TokenDemand::NodesOnly
        };
        let mut facts = FileFacts {
            diagnose: diagnostics.is_some(),
            ..FileFacts::default()
        };
        let status = W::Session::from((
            self.worker,
            &mut sink,
            &mut self.catalog.borrow_mut().storage,
        ))
        .visit(file, source, demand, &mut facts);
        if let Some(out) = diagnostics {
            out.append(&mut facts.diagnostics);
        }
        match status? {
            SyntaxAcceptance::Rejected => return Err(WalkError::Rejected),
            SyntaxAcceptance::Undetermined => return Err(WalkError::Library),
            SyntaxAcceptance::Accepted => {}
        }
        let mut candidates = sink.finish()?;
        let locations = FileLocations::try_from((coordinates, facts))?;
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

/// Group and publish by the same identity, independent of the reported range.
fn projection_key(extent: MatchExtent, hit: &AnchorHit) -> Option<&Capture> {
    match extent {
        MatchExtent::Keyed(slot) | MatchExtent::Exclude(slot) => {
            hit.bindings.get(usize::from(slot))
        }
        MatchExtent::First
        | MatchExtent::Single
        | MatchExtent::Span(_)
        | MatchExtent::FromLine(_)
        | MatchExtent::ThroughLine(_)
        | MatchExtent::Gap(_)
        | MatchExtent::LineUntil(_)
        | MatchExtent::Since(_)
        | MatchExtent::Until(_) => hit.bindings.first(),
    }
}

/// Resolve the output interval only for surviving, ordered bindings.
fn evaluate(
    flow: &CandidateFlow,
    hit: &AnchorHit,
    file: &FileLocations<'_>,
    source: &SourceBytes,
) -> Option<BoundCandidate> {
    let first = hit.bindings.first()?;
    let (start, end) = match flow.extent {
        MatchExtent::Exclude(_)
        | MatchExtent::First
        | MatchExtent::Single
        | MatchExtent::Keyed(_) => (first.start, first.end),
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
        id: projection_key(flow.extent, hit)?.id,
        start,
        end,
    })
}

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
        if matches!(
            property,
            SyntaxProperty::BindingDeclaration | SyntaxProperty::BindingTarget
        ) {
            target.start = item.span.start.into();
            target.end = item.span.end.into();
            if property == SyntaxProperty::BindingDeclaration {
                target.id = target.start;
            }
        } else {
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
        }
        let mut projected = values.to_vec();
        projected.push((
            slot,
            property,
            SyntaxValue::Text(ItemText::try_from((property, item))?.0),
        ));
        pending.push((next, projected));
    }

    Ok(())
}
