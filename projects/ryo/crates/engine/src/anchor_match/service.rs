//! A nested-word transducer. The stack retains only active decisions,
//! scoped reductions and projected captures.
use super::concepts::guards::interface::GuardsServicePort;
use super::concepts::transitions::interface::TransitionsServicePort;
use super::interface::{AnchorMatchServicePort, AnchorSinkServicePort};
use super::schema::{
    AnchorEntry, AnchorFrame, AnchorTraversal, Arena, LiveMatch, WaitingMatch, Witnesses,
};
use super::schema::{FileCoordinates, GuardTest};
use super::schema::{Subscription, Subscriptions, WitnessDelivery};
use crate::pack_compile::schema::{AnchorHit, AnchorProgram, Capture, Continuation, RuleBitset};

use instrumentation::Instruments;
use rustc_hash::FxHashSet;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{CommentDemand, FactRequest, FactValue};
use ryo_language::walk::concepts::syntax_visit::interface::SyntaxVisitServicePort;
use ryo_language::walk::concepts::syntax_visit::schema::{ChildKinds, SyntaxNode};
use ryo_language::{ByteSpan, KindBits, TokenDemand};
use ryo_plan::pattern_plan::types::{CaptureMode, Navigation, Seal};
use ryo_table::table::types::Count;
use std::cell::RefCell;

/// Only a completed request pass can release candidates.
enum RequestPhase {
    /// Collecting structural matches.
    Visiting,
    /// Early guards ran and the provider received all demands.
    Requested,
}

/// Matcher bound to a single file.
pub(super) struct AnchorSinkWriter<'a, I: Instruments, T, G> {
    /// Progress through the provider protocol.
    phase: RequestPhase,
    /// Early comparisons on captured input.
    guards: &'a G,
    /// Path and lazy line index.
    file: &'a FileCoordinates<'a>,
    /// Indexed transition program.
    transitions: &'a T,
    /// Worker storage returned after a balanced visit.
    pool: &'a RefCell<Arena>,
    /// Current file and nested continuations.
    traversal: AnchorTraversal<'a>,
    /// Closes when the file is finished or its traversal is rejected.
    started: Option<I::Start>,
    /// File measurement owner.
    instruments: I,
}

impl<I: Instruments, T, G> Drop for AnchorSinkWriter<'_, I, T, G> {
    fn drop(&mut self) {
        if let Some(started) = self.started.take() {
            self.instruments.leave(started, &[]);
        }
    }
}

/// Number of open scopes.
type StackDepth = usize;
/// A local continuation is viable.
type Reachable = bool;

/// Absolute original byte offset.
type Boundary = u32;
/// Borrowed bytes of a grammar element.
type SourceBytes = [u8];
/// Captures carried by one matching element.
type BindingWidth = usize;

/// A state's local acceptance conditions at close.
fn accepted(seal: Seal, hold: &Witnesses) -> Option<()> {
    match seal {
        Seal::Exists | Seal::First | Seal::Last => (hold.count != 0).then_some(()),
        Seal::Absent => (hold.count == 0).then_some(()),
        Seal::Count(number) => (hold.count == usize::from(number)).then_some(()),
        Seal::MoreThan(number) => (hold.count > usize::from(number)).then_some(()),
    }
}

/// A nearest test always stops at the first enclosing kind, including a failed predicate.
fn seal_scope(
    program: &AnchorProgram,
    stack: &mut [AnchorFrame],
    product: &mut Vec<Capture>,
    emitted: &mut Vec<AnchorHit>,
    frame: &mut AnchorFrame,
    reductions: &mut [Vec<Vec<Witnesses>>],
) -> Result<(), WalkError> {
    for mut waiting in frame.pending.drain(..) {
        let code = program
            .code
            .get(waiting.active.state.0)
            .ok_or(WalkError::Library)?;
        let mut outstanding = false;
        for (edge, hold) in code.edges.iter().zip(&mut waiting.active.edges) {
            if !matches!(
                edge.axis,
                Navigation::Ancestor | Navigation::Parent | Navigation::Nearest
            ) || hold.closed
            {
                continue;
            }
            let target = program.code.get(edge.target.0).ok_or(WalkError::Library)?;
            if edge.axis == Navigation::Parent
                || (edge.axis == Navigation::Nearest && target.kinds.contains(&frame.node.kind))
            {
                hold.closed = true;
            } else {
                outstanding |= stack
                    .iter()
                    .any(|owner| target.kinds.contains(&owner.node.kind));
            }
        }
        if outstanding {
            stack
                .last_mut()
                .ok_or(WalkError::Library)?
                .pending
                .push(waiting);
            continue;
        }
        if satisfied(code, &waiting.active, ScopePhase::Closed).is_some() {
            combine(code, &waiting.active, &mut waiting.bindings, product);
            emit(&code.emit, code.width, &waiting.bindings, emitted)?;
        }
        recycle(waiting.active, reductions);
    }
    Ok(())
}
/// Which facts are known at this point in the traversal.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ScopePhase {
    /// The enclosing scopes can still contribute witnesses.
    Local,
    /// Every required scope is complete.
    Closed,
}

/// Local witnesses must pass even when an outer predicate is not yet available.
#[inline]
fn satisfied(code: &Continuation, active: &LiveMatch, phase: ScopePhase) -> Option<()> {
    code.edges
        .iter()
        .zip(&active.edges)
        .all(|(edge, hold)| {
            (phase == ScopePhase::Local
                && matches!(
                    edge.axis,
                    Navigation::Ancestor
                        | Navigation::Parent
                        | Navigation::Nearest
                        | Navigation::Before
                        | Navigation::Next
                ))
                || accepted(edge.seal, hold).is_some()
        })
        .then_some(())
}

/// Form rows only from witnesses in this one complete enclosing match.
/// Every edge has a fixed width. Alternatives occupy consecutive chunks.
fn combine(
    code: &Continuation,
    active: &LiveMatch,
    rows: &mut Vec<Capture>,
    product: &mut Vec<Capture>,
) {
    let mut width = usize::from(code.bind != CaptureMode::Local);
    for (edge, hold) in code.edges.iter().zip(&active.edges) {
        if edge.width == 0 {
            continue;
        }
        if width == 0 {
            rows.extend_from_slice(&hold.slots);
        } else {
            product.clear();
            for prefix in rows.chunks_exact(width) {
                for choice in hold.slots.chunks_exact(edge.width) {
                    product.extend_from_slice(prefix);
                    product.extend_from_slice(choice);
                }
            }
            std::mem::swap(rows, product);
        }
        width += edge.width;
    }
}

/// Copy only the selected source ranges, never the underlying source.
fn capture(
    code: &Continuation,
    node: SyntaxNode,
    end: Boundary,
    bytes: &SourceBytes,
    rows: &mut Vec<Capture>,
) -> Result<(), WalkError> {
    rows.clear();
    let slot = match code.bind {
        CaptureMode::Project => Count(0),
        CaptureMode::Operand(index) => index,
        CaptureMode::Local => return Ok(()),
    };
    if let Some(pattern) = &code.projection {
        for found in pattern.captures_iter(bytes) {
            let span = found.get(1).ok_or(WalkError::Library)?;
            rows.push(Capture {
                field_index: 0_usize.into(),
                slot,
                id: node.id,
                start: node.start
                    + u32::try_from(span.start()).map_err(|_error| WalkError::Library)?,
                end: node.start + u32::try_from(span.end()).map_err(|_error| WalkError::Library)?,
            });
        }
    } else {
        rows.push(Capture {
            field_index: 0_usize.into(),
            slot,
            id: node.id,
            start: node.start,
            end,
        });
    }
    Ok(())
}

/// Deliver the selected node span to all subscribed destinations.
fn emit(
    bits: &RuleBitset,
    width: BindingWidth,
    bindings: &[Capture],
    out: &mut Vec<AnchorHit>,
) -> Result<(), WalkError> {
    for (index, word) in bits.0.iter().enumerate() {
        let mut pending = *word;
        while pending != 0 {
            let bit = pending.trailing_zeros();
            let Ok(offset) = usize::try_from(bit) else {
                return Err(WalkError::Library);
            };
            let rule = index * 64 + offset;
            if width == 0 {
                return Err(WalkError::Library);
            }
            for row in bindings.chunks_exact(width) {
                let mut ordered = row.to_vec();
                ordered.sort_unstable_by_key(|capture| capture.slot);
                out.push(AnchorHit {
                    rule,
                    bindings: ordered,
                });
            }
            pending &= pending - 1;
        }
    }
    Ok(())
}

/// Return a complete set of reduction slots to its width class.
#[inline]
fn recycle(active: LiveMatch, pool: &mut [Vec<Vec<Witnesses>>]) {
    if !active.edges.is_empty()
        && let Some(free) = pool.get_mut(active.edges.len())
    {
        free.push(active.edges);
    }
}

/// The prefix back to the last newline contains only indentation.
fn line_head(prefix: &SourceBytes) -> Reachable {
    prefix
        .iter()
        .rev()
        .take_while(|&&byte| byte != b'\n')
        .all(u8::is_ascii_whitespace)
}

/// Evaluate source tests after the local child reductions succeed.
#[inline]
fn accepts_local(
    code: &Continuation,
    active: &LiveMatch,
    bytes: &SourceBytes,
    line: Count,
    ancestors: &[AnchorFrame],
) -> Reachable {
    code.source
        .as_ref()
        .is_none_or(|expected| expected.as_slice() == bytes)
        && code.line.is_none_or(|wanted| wanted == line)
        && satisfied(
            code,
            active,
            if ancestors.is_empty() {
                ScopePhase::Closed
            } else {
                ScopePhase::Local
            },
        )
        .is_some()
        && code.required.iter().all(|test| test.is_match(bytes))
        && !code.forbidden.iter().any(|test| test.is_match(bytes))
}

impl<I: Instruments, T: TransitionsServicePort, G: GuardsServicePort> SyntaxVisitServicePort
    for AnchorSinkWriter<'_, I, T, G>
{
    #[inline]
    fn wants_fields(&self, parent: KindBits) -> bool {
        self.traversal
            .program
            .fields
            .get(usize::from(u16::from(parent)))
            == Some(&true)
    }
    #[inline]
    fn wants_tag(&self, kind: KindBits) -> bool {
        self.traversal
            .program
            .enter
            .0
            .get(usize::from(u16::from(kind)))
            .is_some_and(|branch| !branch.exact.is_empty())
    }
    #[inline]
    fn token_demand(&self, kind: KindBits) -> TokenDemand {
        let sink = &self.traversal;
        let index = usize::from(u16::from(kind));
        if sink.reachable(index)
            && sink.program.enter.0.get(index).is_some_and(|branch| {
                branch.minimum_history == 0
                    || (sink.ignored_depth == 0
                        && sink.depth > 0
                        && sink
                            .arena
                            .stack
                            .get(sink.depth - 1)
                            .is_some_and(|parent| parent.previous.len() >= branch.minimum_history))
            })
        {
            TokenDemand::WithTokens
        } else {
            TokenDemand::NodesOnly
        }
    }
    fn requests(&mut self, output: &mut Vec<FactRequest>) -> Result<CommentDemand, WalkError> {
        self.traversal.status?;
        if !matches!(self.phase, RequestPhase::Visiting)
            || self.traversal.depth != 0
            || self.traversal.ignored_depth != 0
        {
            return Err(WalkError::Library);
        }
        let program = self.traversal.program;
        let source = self.traversal.source;
        self.traversal.emitted.retain(|hit| {
            program.flows.get(hit.rule).is_none_or(|flow| {
                flow.early.iter().all(|guard| {
                    self.guards.accepts(GuardTest {
                        guard,
                        bindings: &hit.bindings,
                        source: source.into(),
                        file: self.file,
                        values: &[],
                        maximum: None,
                    })
                })
            })
        });
        let mut demand = CommentDemand::Dormant;
        let mut seen = FxHashSet::default();
        for hit in &self.traversal.emitted {
            let flow = self
                .traversal
                .program
                .flows
                .get(hit.rule)
                .ok_or(WalkError::Library)?;
            if flow.comment.is_some() {
                demand = CommentDemand::Requested;
            }
            for read in &flow.contextual {
                let capture = hit
                    .bindings
                    .get(usize::from(read.slot))
                    .ok_or(WalkError::Library)?;
                let span = ByteSpan {
                    start: capture.start.into(),
                    end: capture.end.into(),
                };
                if seen.insert((span, read.property)) {
                    output.push(FactRequest {
                        span,
                        property: read.property,
                        value: FactValue::Pending,
                    });
                }
            }
        }
        self.phase = RequestPhase::Requested;
        Ok(demand)
    }
    #[inline]
    fn wants_children(&self, kind: KindBits) -> bool {
        self.traversal
            .program
            .lookahead
            .get(usize::from(u16::from(kind)))
            == Some(&true)
    }
    #[inline]
    fn begin_node(&mut self, kind: KindBits, children: ChildKinds) -> bool {
        let sink = &mut self.traversal;
        let requested = sink.reachable(usize::from(u16::from(kind)));
        sink.available = if requested { children.0 } else { u64::MAX };
        sink.ignored_depth += usize::from(!requested);
        requested
    }
    #[inline]
    fn enter(&mut self, node: SyntaxNode) {
        let sink = &mut self.traversal;
        if matches!(self.phase, RequestPhase::Requested) {
            sink.status = Err(WalkError::Library);
            return;
        }
        if sink.status.is_ok() {
            sink.status = (|| {
                if sink.program.lines {
                    let source = <&[u8]>::from(sink.source);
                    let (Ok(lo), Ok(hi)) =
                        (usize::try_from(sink.scanned), usize::try_from(node.start))
                    else {
                        return Err(WalkError::Library);
                    };
                    let Some(segment) = source.get(lo..hi) else {
                        return Err(WalkError::Library);
                    };
                    sink.line.0 += segment.split(|byte| *byte == b'\n').count() - 1;
                    sink.scanned = node.start;
                }
                // An otherwise unobserved parent becomes a sibling scope only
                // when a reachable child arrives. Its kind cannot be an ancestor target.
                if sink.ignored_depth > 0 {
                    let gap = sink.ignored_depth - 1;
                    sink.ignored_depth = 0;
                    sink.push(
                        SyntaxNode {
                            kind: u32::MAX,
                            ..node
                        },
                        gap,
                    )?;
                }
                sink.push(node, 0)?;
                sink.available = u64::MAX;
                self.transitions.enter(AnchorEntry {
                    program: sink.program,
                    path: sink
                        .arena
                        .stack
                        .get_mut(..sink.depth)
                        .ok_or(WalkError::Library)?,
                    subscriptions: &mut sink.arena.subscriptions,
                    reductions: &mut sink.arena.reductions,
                    enabled: &mut sink.arena.enabled,
                })?;
                Ok(())
            })();
        }
    }
    #[inline]
    fn leave(&mut self, end: Boundary) {
        if self.traversal.ignored_depth > 0 {
            self.traversal.ignored_depth -= 1;
            return;
        }
        if self.traversal.status.is_ok() {
            let sink = &mut self.traversal;
            sink.status = (|| {
                sink.depth = sink.depth.checked_sub(1).ok_or(WalkError::Library)?;
                let (ancestors, remaining) = sink.arena.stack.split_at_mut(sink.depth);
                let Some(frame) = remaining.first_mut() else {
                    return Err(WalkError::Library);
                };
                sink.ignored_depth = frame.gap;
                let descendants = sink.arena.subscriptions.close(sink.program, frame)?;
                let node = frame.node;
                let source = <&[u8]>::from(sink.source);
                let (Ok(start), Ok(finish)) = (usize::try_from(node.start), usize::try_from(end))
                else {
                    return Err(WalkError::Library);
                };
                let Some(bytes) = source.get(start..finish) else {
                    return Err(WalkError::Library);
                };
                if frame.live.is_empty() && frame.witnessed.is_empty() && frame.pending.is_empty() {
                    return Ok(());
                }

                for active in frame.live.drain(..).chain(frame.witnessed.drain(..)) {
                    let state = active.state;
                    let Some(code) = sink.program.code.get(state.0) else {
                        return Err(WalkError::Library);
                    };
                    if !accepts_local(code, &active, bytes, frame.line, ancestors) {
                        recycle(active, &mut sink.arena.reductions);
                        continue;
                    }
                    if code.line_head && !line_head(source.get(..start).ok_or(WalkError::Library)?)
                    {
                        recycle(active, &mut sink.arena.reductions);
                        continue;
                    }
                    capture(code, node, end, bytes, &mut sink.arena.bindings)?;
                    if code.projection.is_some() && sink.arena.bindings.is_empty() {
                        recycle(active, &mut sink.arena.reductions);
                        continue;
                    }
                    if code.delayed
                        && let Some(parent) = ancestors.last_mut()
                    {
                        for edge in &code.edges {
                            if matches!(edge.axis, Navigation::Before | Navigation::Next) {
                                parent.children |= edge.kinds;
                            }
                        }
                        parent.pending.push(WaitingMatch {
                            parent: sink.depth,
                            node,
                            active,
                            bindings: sink.arena.bindings.clone(),
                        });
                        continue;
                    }
                    combine(
                        code,
                        &active,
                        &mut sink.arena.bindings,
                        &mut sink.arena.product,
                    );
                    emit(
                        &code.emit,
                        code.width,
                        &sink.arena.bindings,
                        &mut sink.emitted,
                    )?;
                    self.transitions.deliver(WitnessDelivery {
                        program: sink.program,
                        ancestors,
                        descendants,
                        pending: &mut frame.pending,
                        reductions: &mut sink.arena.reductions,
                        state,
                        node,
                        bindings: &sink.arena.bindings,
                    })?;
                    recycle(active, &mut sink.arena.reductions);
                }
                if frame.pending.is_empty() {
                    return Ok(());
                }
                seal_scope(
                    sink.program,
                    ancestors,
                    &mut sink.arena.product,
                    &mut sink.emitted,
                    frame,
                    &mut sink.arena.reductions,
                )?;

                Ok(())
            })();
        }
    }
}
impl<I: Instruments, T: TransitionsServicePort, G: GuardsServicePort> AnchorSinkServicePort
    for AnchorSinkWriter<'_, I, T, G>
{
    fn finish(mut self) -> Result<Vec<AnchorHit>, WalkError> {
        self.traversal.status?;
        if !matches!(self.phase, RequestPhase::Requested)
            || self.traversal.depth != 0
            || self.traversal.ignored_depth != 0
        {
            return Err(WalkError::Library);
        }
        *self.pool.borrow_mut() = std::mem::take(&mut self.traversal.arena);
        Ok(std::mem::take(&mut self.traversal.emitted))
    }
}

/// Select the observer once for all files of a worker.
pub(super) struct AnchorMatchService<I, T, G> {
    /// Predicate evaluator shared across both stages.
    guards: G,
    /// Indexed transition program.
    transitions: T,
    /// Storage available to the next file.
    pool: RefCell<Arena>,
    /// Shared recorder.
    instruments: I,
}

impl<I: Instruments, T: TransitionsServicePort, G: GuardsServicePort> AnchorMatchService<I, T, G> {
    /// Bind a worker recorder.
    pub(super) fn new(instruments: I, guards: G, transitions: T) -> Self {
        Self {
            instruments,
            guards,
            pool: RefCell::default(),
            transitions,
        }
    }
}
impl<I: Instruments, T: TransitionsServicePort, G: GuardsServicePort> AnchorMatchServicePort
    for AnchorMatchService<I, T, G>
{
    fn matches_guard(&self, test: GuardTest<'_>) -> bool {
        self.guards.accepts(test)
    }
    type Sink<'a>
        = AnchorSinkWriter<'a, I, T, G>
    where
        Self: 'a;
    fn open<'a>(
        &'a self,
        program: &'a AnchorProgram,
        source: ByteSlice<'a>,
        file: &'a FileCoordinates<'a>,
    ) -> Self::Sink<'a> {
        Self::Sink::new(
            &self.guards,
            file,
            &self.transitions,
            &self.pool,
            program,
            source,
            self.instruments.clone(),
        )
    }
}
impl<'a, I: Instruments, T: TransitionsServicePort, G: GuardsServicePort>
    AnchorSinkWriter<'a, I, T, G>
{
    /// Start the file in the worker storage, which is returned at finish.
    pub(super) fn new(
        guards: &'a G,
        file: &'a FileCoordinates<'a>,
        transitions: &'a T,
        pool: &'a RefCell<Arena>,
        program: &'a AnchorProgram,
        source: ByteSlice<'a>,
        instruments: I,
    ) -> Self {
        let mut arena = pool.replace(Arena::default());
        arena
            .subscriptions
            .scoped
            .resize_with(program.enter.0.len(), Vec::new);
        arena
            .subscriptions
            .descendants
            .resize_with(program.enter.0.len(), Vec::new);
        arena.subscriptions.demand.clone_from(&program.starts);
        arena
            .enabled
            .words
            .resize(program.independent.0.len(), (0, 0));
        let width = program.reduction_width;
        arena.reductions.resize_with(width + 1, Vec::new);
        Self {
            phase: RequestPhase::Visiting,
            guards,
            file,
            transitions,
            pool,
            started: Some(instruments.enter(module_path!().into())),
            instruments,
            traversal: AnchorTraversal {
                status: Ok(()),
                program,
                source,
                arena,
                emitted: Vec::new(),
                scanned: 0,
                line: Count(1),
                depth: 0,
                ignored_depth: 0,
                available: u64::MAX,
            },
        }
    }
}
impl Subscriptions {
    /// Retire only buckets opened by this scope.
    #[inline]
    fn close(
        &mut self,
        program: &AnchorProgram,
        frame: &AnchorFrame,
    ) -> Result<&[Subscription], WalkError> {
        while self.registered.len() > frame.mark {
            let kind = self.registered.pop().ok_or(WalkError::Library)?;
            *self.demand.get_mut(kind).ok_or(WalkError::Library)? -= 1;
            let _closed = self
                .descendants
                .get_mut(kind)
                .and_then(Vec::pop)
                .ok_or(WalkError::Library)?;
        }
        let index = usize::try_from(frame.node.kind).map_err(|_err| WalkError::Library)?;
        if let Some(starts) = program.scopes.get(index) {
            for &(target, _) in starts.iter().rev() {
                *self.demand.get_mut(target).ok_or(WalkError::Library)? -= 1;
                let _retired = self
                    .scoped
                    .get_mut(target)
                    .and_then(Vec::pop)
                    .ok_or(WalkError::Library)?;
            }
        }
        Ok(self.descendants.get(index).map_or(&[], Vec::as_slice))
    }
}
impl AnchorTraversal<'_> {
    /// Any independent, direct or dynamically subscribed transition.
    #[inline]
    fn reachable(&self, index: StackDepth) -> Reachable {
        self.arena
            .subscriptions
            .demand
            .get(index)
            .is_some_and(|count| *count != 0)
            || (self.ignored_depth == 0
                && self.depth > 0
                && self.arena.stack.get(self.depth - 1).is_some_and(|frame| {
                    frame.children & (1_u64 << (index % 64)) != 0
                        && (!frame.pending.is_empty()
                            || !frame.inherited.is_empty()
                            || usize::try_from(frame.node.kind).is_ok_and(|parent| {
                                self.program
                                    .children
                                    .get(parent)
                                    .and_then(|row| row.get(index))
                                    == Some(&true)
                            }))
                }))
    }
    /// Reuse the next frame of the worker stack.
    #[inline]
    fn push(&mut self, node: SyntaxNode, gap: StackDepth) -> Result<(), WalkError> {
        let stack = &mut self.arena.stack;
        if stack.len() == self.depth {
            stack.push(AnchorFrame {
                node,
                line: self.line,
                inherited: Vec::new(),
                available: u64::MAX,
                children: 0,
                gap,
                mark: 0,
                latent: Vec::new(),
                history: Vec::new(),
                live: Vec::new(),
                witnessed: Vec::new(),
                previous: Vec::new(),
                pending: Vec::new(),
            });
        }
        let frame = stack.get_mut(self.depth).ok_or(WalkError::Library)?;
        self.depth += 1;
        frame.node = node;
        frame.available = self.available;
        frame.line = self.line;
        frame.mark = self.arena.subscriptions.registered.len();
        frame.gap = gap;
        frame.children = 0;
        frame.previous.clear();
        frame.history.clear();
        frame.latent.clear();
        frame.inherited.clear();

        Ok(())
    }
}
