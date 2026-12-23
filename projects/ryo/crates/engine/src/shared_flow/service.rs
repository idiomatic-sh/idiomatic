//! Surviving projections drive policy work. Rejected inputs publish nothing.
use super::concepts::directives::interface::DirectivesServicePort;
use super::concepts::flow_reachability::interface::FlowReachabilityServicePort;
use super::interface::SharedFlowServicePort;
use super::schema::{
    CandidateProjection, DirectiveBatch, FactDomain, FactStorage, FileLineIndex, FileLocations,
    GuardEvaluation, ItemText, OutputIdentity, Projections, SpellingCatalog, WindowMaximum,
};
use super::schema::{DiagnosticOutput, SharedFlowCount, SharedFlowTotals};
use crate::anchor_match::interface::AnchorMatchServicePort;
use crate::anchor_match::interface::AnchorSinkServicePort as _;
use crate::pack_compile::schema::{
    AnchorHit, AnchorProgram, BoundCandidate, CandidateFlow, Capture, CatalogRead, Guard,
};
use instrumentation::{Instruments, PointName};

use ryo_language::NameText;
use ryo_language::SyntaxAcceptance;

use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::policy::interface::PolicyServicePort;
use ryo_language::walk::concepts::syntax_session::interface::SyntaxSessionServicePort as _;
use ryo_language::walk::concepts::syntax_stream::interface::SyntaxStreamServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::ScopedAnnotation;
use ryo_language::walk::concepts::syntax_stream::schema::{
    DiagnosticDemand, Disposition, FileAnalysis, FileFacts, SuppressionRequest, SyntaxItem,
    SyntaxValue,
};

use crate::anchor_match::schema::{FileCoordinates, GuardFailure, GuardTest, GuardVerdict};
use crate::pack_compile::schema::{PublicationPolicy, RowExpansion, WindowGrouping};
use ryo_language::{ByteSpan, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    Comparison, MatchExtent, MatchProperty, MatchValue, PolicyRequest, PolicyScope, Series,
};
use ryo_table::table::types::Count;
use std::cell::{OnceCell, RefCell};

use std::collections::{BTreeMap, BTreeSet};

/// File measurement owned by this operation.
enum SharedFlowPoint {
    /// One invocation including rejected inputs.
    Execute,
}
impl From<SharedFlowPoint> for PointName {
    fn from(point: SharedFlowPoint) -> Self {
        match point {
            SharedFlowPoint::Execute => module_path!().into(),
        }
    }
}
/// Borrowed file contents.
type SourceBytes = [u8];

/// Original source offsets.
type Coordinate = u32;
/// Arithmetic in the signed expression domain.
type SignedValue = i64;

/// Facts already materialized for this capture tuple.
type CatalogValues = [(Count, SyntaxProperty, SyntaxValue)];

/// Pending rows paired with the facts materialized before expansion.
type PendingRow = (AnchorHit, Vec<(Count, SyntaxProperty, SyntaxValue)>);

/// Match a contiguous byte range in original coordinates.
fn segment(
    source: &SourceBytes,
    start: Coordinate,
    end: Coordinate,
) -> Result<&SourceBytes, GuardFailure> {
    let (Ok(lo), Ok(hi)) = (usize::try_from(start), usize::try_from(end)) else {
        return Err(GuardFailure::Range);
    };
    source.get(lo..hi).ok_or(GuardFailure::Range)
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
    fn column(input: &Series, rows: &[PendingRow]) -> Result<Vec<SignedValue>, GuardFailure> {
        let read = |expr| Self::column(expr, rows);
        match input {
            Series::Start(slot) => rows
                .iter()
                .map(|(row, _)| {
                    row.bindings
                        .get(usize::from(*slot))
                        .map(|item| i64::from(item.start))
                        .ok_or(GuardFailure::Undefined)
                })
                .collect(),
            Series::Column(slot, field) => rows
                .iter()
                .map(|(_, facts)| {
                    let (_, _, SyntaxValue::Number(number)) = facts
                        .iter()
                        .find(|(index, property, _)| index == slot && property == field)
                        .ok_or(GuardFailure::Undefined)?
                    else {
                        return Err(GuardFailure::Undefined);
                    };
                    Ok(i64::from(*number))
                })
                .collect(),
            Series::Difference(lhs, rhs) => read(lhs)?
                .into_iter()
                .zip(read(rhs)?)
                .map(|(left, right)| left.checked_sub(right).ok_or(GuardFailure::Undefined))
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
                Ok(output)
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
    ) -> Result<GuardVerdict, WalkError>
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
            let bytes = segment(source.into(), capture.start, capture.end)
                .map_err(|_error| WalkError::Library)?;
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
                    return Ok(GuardVerdict::Reject);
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
                return Ok(GuardVerdict::Reject);
            }
            if let SyntaxValue::Items(elements) = &fact {
                expand(pending, hit, *capture, property, elements, values)?;
                return Ok(GuardVerdict::Reject);
            }
            values.push((slot, property, fact));
        }
        Ok(
            if matches!(guard.condition.right, MatchValue::Path(_))
                || matches!(
                    guard.condition.left,
                    MatchValue::Maximum(_) | MatchValue::DistinctCount(_) | MatchValue::SameSet(..)
                )
                || self
                    .sessions
                    .matches_guard(GuardTest {
                        guard,
                        bindings: &hit.bindings,
                        source: source.into(),
                        file: &locations.file,
                        values,
                        maximum: Err(GuardFailure::Undefined),
                    })
                    .is_ok()
            {
                GuardVerdict::Admit
            } else {
                GuardVerdict::Reject
            },
        )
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
            let owners =
                (flow.collection == RowExpansion::Collection).then(|| original.bindings.clone());
            pending.push((original, Vec::new()));
            'candidate: while let Some((hit, items)) = pending.pop() {
                values.clear();
                values.extend(items);
                for guard in &flow.conditions {
                    if self.materialize(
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
                    )? == GuardVerdict::Reject
                    {
                        continue 'candidate;
                    }
                }
                if flow.aggregate == WindowGrouping::Window {
                    let key = OutputIdentity::try_from((flow.extent, &hit))
                        .map_err(|_error| WalkError::Library)?
                        .0;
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
            let maxima = Self::windows(flow, &group, source.into())?;
            for (hit, facts) in group {
                if maxima.iter().all(|WindowMaximum { guard, value }| {
                    self.sessions
                        .matches_guard(GuardTest {
                            guard,
                            bindings: &hit.bindings,
                            source: source.into(),
                            file: &locations.file,
                            values: &facts,
                            maximum: *value,
                        })
                        .is_ok()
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
                starts: FileLineIndex::from((locations, <&[u8]>::from(source))).0,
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
        if let Ok(CandidateProjection(candidate)) =
            CandidateProjection::try_from((flow, hit, locations, <&[u8]>::from(source)))
        {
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
            if let PublicationPolicy::Suppress(request) = &flow.suppression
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
            if matches!(flow.suppression, PublicationPolicy::Comments(_))
                && !locations.comments.is_empty()
            {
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
    ) -> Result<Vec<WindowMaximum<'g>>, WalkError> {
        flow.conditions
            .iter()
            .filter_map(|guard| {
                if let MatchValue::SameSet(lhs, rhs) = guard.condition.left {
                    let column = |slot: Count| {
                        group
                            .iter()
                            .map(|(hit, _)| {
                                let item = hit
                                    .bindings
                                    .get(usize::from(slot))
                                    .ok_or(GuardFailure::Undefined)?;
                                segment(source, item.start, item.end)
                            })
                            .collect::<Result<BTreeSet<_>, GuardFailure>>()
                    };
                    return Some(Ok(WindowMaximum {
                        guard,
                        value: column(lhs)
                            .and_then(|left| column(rhs).map(|right| i64::from(left == right))),
                    }));
                }
                if let MatchValue::DistinctCount(input) = &guard.condition.left {
                    return Some(match Self::column(input, group) {
                        Ok(column) => {
                            i64::try_from(column.into_iter().collect::<BTreeSet<_>>().len())
                                .map_err(|_error| WalkError::Library)
                                .map(|count| WindowMaximum {
                                    guard,
                                    value: Ok(count),
                                })
                        }
                        Err(error) => Ok(WindowMaximum {
                            guard,
                            value: Err(error),
                        }),
                    });
                }
                let MatchValue::Maximum(input) = &guard.condition.left else {
                    return None;
                };
                let maximum = Self::column(input, group)
                    .and_then(|column| column.into_iter().max().ok_or(GuardFailure::Undefined));
                Some(Ok(WindowMaximum {
                    guard,
                    value: maximum,
                }))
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
        self.run_file(program, file, source, DiagnosticOutput::Skip)
    }
    fn execute_diagnosed(
        &self,
        program: &AnchorProgram,
        file: NameText<'_>,
        source: ByteSlice<'_>,
        diagnostics: &mut Vec<ByteSpan>,
    ) -> Result<Vec<BoundCandidate>, WalkError> {
        self.run_file(
            program,
            file,
            source,
            DiagnosticOutput::Collect(diagnostics),
        )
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
        diagnostics: DiagnosticOutput<'_>,
    ) -> Result<Vec<BoundCandidate>, WalkError> {
        let started = self.instruments.enter(SharedFlowPoint::Execute.into());
        let mut totals = SharedFlowTotals::default();
        let result = (|| {
            let coordinates = FileCoordinates::from((file, W::BINDING_BYTES));
            let mut sink = self.sessions.open(program, source, &coordinates);
            let demand = sink.file_token_demand();
            let mut facts = FileFacts {
                diagnose: match diagnostics {
                    DiagnosticOutput::Skip => DiagnosticDemand::FactsOnly,
                    DiagnosticOutput::Collect(_) => DiagnosticDemand::Include,
                },
                ..FileFacts::default()
            };
            let status = W::Session::from((
                self.worker,
                &mut sink,
                &mut self.catalog.borrow_mut().storage,
            ))
            .visit(file, source, demand, &mut facts);
            totals.fact_requests =
                u64::try_from(facts.requests.len()).map_err(|_error| WalkError::Library)?;
            totals.cfg_files = u64::from(facts.analysis == FileAnalysis::ControlFlow);
            totals.semantic_files = u64::from(facts.analysis != FileAnalysis::Syntax);
            if let DiagnosticOutput::Collect(out) = diagnostics {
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
                        let binding = hit
                            .bindings
                            .get(usize::from(slot))
                            .ok_or(GuardFailure::Undefined)?;
                        let bytes = segment(source.into(), binding.start, binding.end)?;
                        Ok::<_, GuardFailure>(self.worker.expression_prefix(bytes.into()))
                    };
                    flow.conditions.iter().all(|guard| {
                        if let (
                            Comparison::Equal,
                            MatchValue::Read(
                                lhs,
                                MatchProperty::Fact(SyntaxProperty::ExpressionKey),
                            ),
                            MatchValue::Read(
                                rhs,
                                MatchProperty::Fact(SyntaxProperty::ExpressionKey),
                            ),
                        ) = (
                            &guard.condition.comparison,
                            &guard.condition.left,
                            &guard.condition.right,
                        ) && let (Ok(left), Ok(right)) = (prefix(*lhs), prefix(*rhs))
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

            let mut published = self.select(program, source, &locations, candidates)?;
            self.publish(&mut published);
            totals.candidates_published =
                u64::try_from(published.len()).map_err(|_error| WalkError::Library)?;
            Ok(published)
        })();
        self.instruments.leave(
            started,
            &[
                SharedFlowCount::FactRequests(totals.fact_requests).into(),
                SharedFlowCount::CfgFiles(totals.cfg_files).into(),
                SharedFlowCount::SemanticFiles(totals.semantic_files).into(),
                SharedFlowCount::CandidatesPublished(totals.candidates_published).into(),
            ],
        );
        result
    }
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
