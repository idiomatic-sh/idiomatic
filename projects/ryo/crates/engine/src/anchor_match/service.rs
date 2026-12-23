//! A nested-word transducer. The stack retains only active decisions,
//! scoped reductions and projected captures.
use super::concepts::guards::interface::GuardsServicePort;
use super::concepts::transitions::interface::TransitionsServicePort;
use super::interface::{AnchorMatchServicePort, AnchorSinkServicePort};
use super::schema::{
    AnchorClosing, AnchorEntry, AnchorFrame, AnchorTraversal, Arena, Completed, LeafEntry,
    LiveMatch, WaitingMatch, Witnesses,
};
use super::schema::{
    AnchorEmission, AnchorPreparation, AnchorProjection, AnchorSettlement, FileCoordinates,
    GuardTest,
};
use super::schema::{Subscriptions, WitnessDelivery};
use crate::pack_compile::schema::{
    AnchorHit, AnchorProgram, Capture, Continuation, ContinuationId, TagSwitch,
};

use instrumentation::Instruments;

use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{CommentDemand, FactRequest};
use ryo_language::walk::concepts::syntax_visit::interface::SyntaxVisitServicePort;
use ryo_language::walk::concepts::syntax_visit::schema::{ChildKinds, SyntaxNode, VisitDecision};
use ryo_language::{KindBits, TokenDemand};
use ryo_plan::pattern_plan::types::Navigation;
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
pub(super) struct AnchorSinkWriter<'a, W, I: Instruments> {
    /// Progress through the provider protocol.
    phase: RequestPhase,
    /// Completed event dispatch.
    worker: &'a W,
    /// File recorder.
    instruments: &'a I,
    /// Current file and nested continuations.
    traversal: AnchorTraversal<'a>,
    /// Closes when the file is finished or its traversal is rejected.
    started: Option<I::Start>,
}

impl<I: Instruments, W> Drop for AnchorSinkWriter<'_, W, I> {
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
/// An event without a frame.
type LeafEvent = bool;

/// Return a complete set of reduction slots to its width class.
#[inline]
fn recycle(active: LiveMatch, pool: &mut [Vec<Vec<Witnesses>>]) {
    if !active.edges.is_empty()
        && let Some(free) = pool.get_mut(active.edges.len())
    {
        free.push(active.edges);
    }
}

/// The difference of preorder totals excludes both the owner and prior siblings.
#[inline]
fn count_descendants(
    code: &Continuation,
    active: &mut LiveMatch,
    nested: &[StackDepth],
) -> Result<(), WalkError> {
    for (edge, hold) in code.edges.iter().zip(&mut active.edges) {
        if edge.axis == Navigation::Descendant
            && let Some(slot) = edge.counter
        {
            hold.count = *nested.get(slot).ok_or(WalkError::Library)? - hold.count;
        }
    }
    Ok(())
}

/// Keep only terminals requiring future evidence on the pending stack.
fn delay(
    parent: &mut AnchorFrame,
    code: &Continuation,
    active: LiveMatch,
    node: SyntaxNode,
    depth: StackDepth,
    bindings: &[Capture],
) {
    for edge in &code.edges {
        if matches!(edge.axis, Navigation::Before | Navigation::Next) {
            parent.children |= edge.kinds;
        }
    }
    parent.pending.push(WaitingMatch {
        parent: depth,
        node,
        active,
        bindings: bindings.to_vec(),
    });
}

impl<I: Instruments, T: TransitionsServicePort, G: GuardsServicePort> SyntaxVisitServicePort
    for AnchorSinkWriter<'_, AnchorMatchService<I, T, G>, I>
{
    #[inline]
    fn wants_fields(&self, parent: KindBits) -> bool {
        self.traversal
            .branch(parent)
            .is_some_and(|branch| branch.fields)
    }
    #[inline]
    fn wants_tag(&self, kind: KindBits) -> bool {
        self.traversal
            .branch(kind)
            .is_some_and(|branch| !branch.exact.is_empty())
    }
    #[inline]
    fn wants_tokens(&self, possible: ChildKinds) -> bool {
        let sink = &self.traversal;
        sink.arena.subscriptions.tokens != 0
            || sink.arena.subscriptions.lexical & possible.0 != 0
            || (sink
                .parent()
                .is_some_and(|parent| parent.children & sink.program.tokens & possible.0 != 0))
    }
    #[inline]
    fn token_demand(&self, kind: KindBits) -> TokenDemand {
        let sink = &self.traversal;
        let index = usize::from(u16::from(kind));
        if sink.reachable(index)
            && sink.program.enter.0.get(index).is_some_and(|branch| {
                branch.minimum_history == 0
                    || (sink
                        .parent()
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
        output.clear();
        let demand =
            self.worker
                .guards
                .requests(self.traversal.program, &self.traversal.emitted, output)?;
        output.sort_unstable_by_key(|read| (read.span, read.property));
        output.dedup_by_key(|read| (read.span, read.property));
        self.phase = RequestPhase::Requested;
        Ok(demand)
    }
    #[inline]
    fn wants_children(&self, kind: KindBits) -> bool {
        self.traversal
            .branch(kind)
            .is_some_and(|branch| branch.lookahead)
    }
    #[inline]
    fn begin_node(&mut self, kind: KindBits, children: ChildKinds) -> VisitDecision {
        let sink = &mut self.traversal;
        let index = usize::from(u16::from(kind));
        if sink.reachable(index) {
            let bounds = sink.program.subtrees.get(index).and_then(Option::as_ref);
            sink.available = bounds.map_or(children.0, |row| children.0 & row.children);
            return VisitDecision::Enter;
        }
        let subscriptions = &sink.arena.subscriptions;
        if !subscriptions
            .descend
            .get(index)
            .copied()
            .unwrap_or(subscriptions.active)
        {
            return VisitDecision::SkipSubtree;
        }
        sink.ignored_depth += 1;
        VisitDecision::Descend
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
                sink.observe(node)?;
                sink.push(node, 0)?;
                sink.available = u64::MAX;
                self.worker.transitions.enter(AnchorEntry {
                    suffix: <&[u8]>::from(sink.source)
                        .get(usize::try_from(node.start).map_err(|_err| WalkError::Library)?..)
                        .ok_or(WalkError::Library)?,
                    nested: &sink.arena.nested,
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
    fn visit_leaf(&mut self, node: SyntaxNode, end: Boundary) {
        let sink = &mut self.traversal;
        if !matches!(self.phase, RequestPhase::Visiting) {
            sink.status = Err(WalkError::Library);
            return;
        }
        if sink.status.is_ok() && usize::try_from(node.kind).is_ok_and(|kind| sink.reachable(kind))
        {
            sink.status = (|| {
                sink.observe(node)?;
                let event = sink.completed(node, sink.line, end, true)?;
                self.worker.transitions.leaf(LeafEntry {
                    traversal: sink,
                    node,
                    bytes: event.bytes,
                })?;
                self.worker.settle(AnchorClosing { path: sink, event })
            })();
        }
    }
    #[inline]
    fn leave(&mut self, end: Boundary) {
        let sink = &mut self.traversal;
        if sink.ignored_depth > 0 {
            sink.ignored_depth -= 1;
            return;
        }
        if sink.status.is_ok() {
            sink.status = (|| {
                sink.depth = sink.depth.checked_sub(1).ok_or(WalkError::Library)?;
                let frame = sink.arena.stack.get(sink.depth).ok_or(WalkError::Library)?;
                sink.ignored_depth = frame.gap;
                close(sink.program, &mut sink.arena.subscriptions, frame)?;
                let event = sink.completed(frame.node, frame.line, end, false)?;
                self.worker.settle(AnchorClosing { path: sink, event })
            })();
        }
    }
}
impl<I: Instruments, T: TransitionsServicePort, G: GuardsServicePort> AnchorMatchService<I, T, G> {
    /// Apply local spellings and propagate completed reductions.
    #[inline]
    fn settle(&self, mut closing: AnchorClosing<'_, '_>) -> Result<(), WalkError> {
        let Completed {
            node,
            bytes,
            leaf: is_leaf,
            ..
        } = closing.event;
        let sink = &mut *closing.path;
        let program = sink.program;
        let index = usize::try_from(node.kind).map_err(|_e| WalkError::Library)?;
        if let Some(branch) = program.enter.0.get(index) {
            if let Some(parent) = sink
                .arena
                .stack
                .get_mut(..sink.depth)
                .and_then(<[_]>::last_mut)
            {
                for &slot in &branch.preceding {
                    if parent.preceding.len() <= slot {
                        parent.preceding.resize(slot + 1, 0);
                    }
                    *parent.preceding.get_mut(slot).ok_or(WalkError::Library)? += 1;
                }
            }
            let dynamic = if is_leaf {
                sink.arena.enabled.active == sink.arena.enabled.generation
            } else {
                sink.arena
                    .stack
                    .get(sink.depth)
                    .ok_or(WalkError::Library)?
                    .dynamic
            };
            self.locals(
                &mut closing,
                if dynamic {
                    &branch.local
                } else {
                    &branch.standalone
                },
            )?;
            if branch.lengths & (1 << (bytes.len() % 64)) != 0
                && let Some(exact) = branch.spelling.get(bytes)
            {
                self.locals(&mut closing, exact)?;
            }
        }
        if is_leaf {
            if !closing.path.arena.relations.is_empty() {
                let mut relations = std::mem::take(&mut closing.path.arena.relations);
                for active in relations.drain(..) {
                    self.accept(&mut closing, active.state, Some(active))?;
                }
                closing.path.arena.relations = relations;
            }
            return Ok(());
        }
        self.finish_scope(&mut closing)
    }
    /// Bind a worker recorder.
    pub(super) fn new(instruments: I, guards: G, transitions: T) -> Self {
        Self {
            instruments,
            guards,
            pool: RefCell::default(),
            transitions,
        }
    }
    /// Settle the owner after its direct witnesses have been delivered.
    fn finish_scope(&self, closing: &mut AnchorClosing<'_, '_>) -> Result<(), WalkError> {
        let depth = closing.path.depth;
        let current = closing
            .path
            .arena
            .stack
            .get_mut(depth)
            .ok_or(WalkError::Library)?;
        if !current.live.is_empty() || !current.witnessed.is_empty() {
            let mut live = std::mem::take(&mut current.live);
            let mut witnessed = std::mem::take(&mut current.witnessed);
            for active in live.drain(..).chain(witnessed.drain(..)) {
                self.accept(closing, active.state, Some(active))?;
            }
            let owner = closing
                .path
                .arena
                .stack
                .get_mut(depth)
                .ok_or(WalkError::Library)?;
            owner.live = live;
            owner.witnessed = witnessed;
        }

        let sink = &mut *closing.path;
        let (ancestors, remaining) = sink.arena.stack.split_at_mut(depth);
        let frame = remaining.first_mut().ok_or(WalkError::Library)?;
        if frame.pending.is_empty() {
            return Ok(());
        }
        self.guards.resolve(AnchorSettlement {
            source: sink.source.into(),
            file: sink.file,
            ordered: &mut sink.arena.ordered,
            admitted: &sink.arena.admitted,
            out: &mut sink.emitted,
            program: sink.program,
            ancestors,
            frame,
            product: &mut sink.arena.product,
            reductions: &mut sink.arena.reductions,
        })
    }
    /// Select local arms without allocating a per-event list.
    #[inline]
    fn locals(
        &self,
        closing: &mut AnchorClosing<'_, '_>,
        list: &[ContinuationId],
    ) -> Result<(), WalkError> {
        for &state in list {
            let sink = &*closing.path;
            let enabled = &sink.arena.enabled;
            let (generation, words) = if closing.event.leaf {
                (enabled.generation, &enabled.words)
            } else {
                let frame = sink.arena.stack.get(sink.depth).ok_or(WalkError::Library)?;
                (frame.generation, &frame.words)
            };
            let slot = state.0 / 64;
            let mask = 1 << (state.0 % 64);
            let &(stamp, bits) = words.get(slot).ok_or(WalkError::Library)?;
            let active = if stamp == generation {
                bits
            } else {
                *sink
                    .program
                    .independent
                    .0
                    .get(slot)
                    .ok_or(WalkError::Library)?
            };
            if active & mask & enabled.relevant.get(slot).ok_or(WalkError::Library)? != 0 {
                self.accept(closing, state, None)?;
            }
        }
        Ok(())
    }
    /// Project one complete arm and deliver directly to subscribed ancestors.
    #[inline]
    fn accept(
        &self,
        closing: &mut AnchorClosing<'_, '_>,
        state: ContinuationId,
        mut reduction: Option<LiveMatch>,
    ) -> Result<(), WalkError> {
        let sink = &mut *closing.path;
        let Completed {
            node,
            line,
            end,
            bytes,
            leaf,
        } = closing.event;

        let source = <&[u8]>::from(sink.source);
        let (ancestors, remaining) = sink.arena.stack.split_at_mut(sink.depth);
        let pending = if leaf {
            &mut [][..]
        } else {
            remaining
                .first_mut()
                .ok_or(WalkError::Library)?
                .pending
                .as_mut_slice()
        };
        let index = usize::try_from(node.kind).map_err(|_e| WalkError::Library)?;
        let descendants = sink
            .arena
            .subscriptions
            .descendants
            .get(index)
            .map_or(&[][..], Vec::as_slice);
        let code = sink.program.code.get(state.0).ok_or(WalkError::Library)?;
        if let Some(active) = &mut reduction {
            count_descendants(code, active, &sink.arena.nested)?;
        }
        if !self.guards.project(AnchorProjection {
            code,
            reduction: reduction.as_ref(),
            closed: ancestors.is_empty(),
            product: &mut sink.arena.product,
            node,
            source,
            bytes,
            line,
            end,
            rows: &mut sink.arena.bindings,
        })? {
            if let Some(active) = reduction {
                recycle(active, &mut sink.arena.reductions);
            }
            return Ok(());
        }
        if let Some(active) = reduction {
            if code.delayed
                && let Some(parent) = ancestors.last_mut()
            {
                delay(parent, code, active, node, sink.depth, &sink.arena.bindings);
                return Ok(());
            }
            recycle(active, &mut sink.arena.reductions);
        }
        if !code.emit.is_empty() {
            self.guards.emit(AnchorEmission {
                program: sink.program,
                code,
                bindings: &sink.arena.bindings,
                source,
                file: sink.file,
                ordered: &mut sink.arena.ordered,
                admitted: &sink.arena.admitted,
                out: &mut sink.emitted,
            })?;
        }
        self.transitions.deliver(WitnessDelivery {
            program: sink.program,
            ancestors,
            relevant: &sink.arena.enabled.relevant,
            descendants,
            pending,
            reductions: &mut sink.arena.reductions,
            state,
            node,
            bindings: &sink.arena.bindings,
        })?;
        Ok(())
    }
}
impl<I: Instruments, T: TransitionsServicePort, G: GuardsServicePort> AnchorSinkServicePort
    for AnchorSinkWriter<'_, AnchorMatchService<I, T, G>, I>
{
    fn file_token_demand(&self) -> TokenDemand {
        let sink = &self.traversal;
        if sink
            .program
            .lexical
            .0
            .iter()
            .zip(&sink.arena.enabled.relevant)
            .any(|(lexical, active)| lexical & active != 0)
        {
            TokenDemand::WithTokens
        } else {
            TokenDemand::NodesOnly
        }
    }
    fn finish(mut self) -> Result<Vec<AnchorHit>, WalkError> {
        self.traversal.status?;
        if !matches!(self.phase, RequestPhase::Requested)
            || self.traversal.depth != 0
            || self.traversal.ignored_depth != 0
        {
            return Err(WalkError::Library);
        }
        *self.worker.pool.borrow_mut() = std::mem::take(&mut self.traversal.arena);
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

impl<I: Instruments, T: TransitionsServicePort, G: GuardsServicePort> AnchorMatchServicePort
    for AnchorMatchService<I, T, G>
{
    fn matches_guard(&self, test: GuardTest<'_>) -> bool {
        self.guards.accepts(test)
    }
    type Sink<'a>
        = AnchorSinkWriter<'a, Self, I>
    where
        Self: 'a;
    fn open<'a>(
        &'a self,
        program: &'a AnchorProgram,
        source: ByteSlice<'a>,
        file: &'a FileCoordinates<'a>,
    ) -> Self::Sink<'a> {
        let mut arena = self.pool.replace(Arena::default());
        let status = self.guards.prepare(
            program,
            file,
            source,
            AnchorPreparation { arena: &mut arena },
        );
        Self::Sink::with(
            self,
            &self.instruments,
            AnchorTraversal {
                file,
                status,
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
        )
    }
}
impl<'a, W, I: Instruments> AnchorSinkWriter<'a, W, I> {
    /// Bind the worker and measurement to a single file.
    pub(super) fn with(worker: &'a W, instruments: &'a I, traversal: AnchorTraversal<'a>) -> Self {
        Self {
            phase: RequestPhase::Visiting,
            worker,
            instruments,
            traversal,
            started: Some(instruments.enter(module_path!().into())),
        }
    }
}

/// Retire only buckets opened by this scope.
#[inline]
fn close(
    program: &AnchorProgram,
    subscriptions: &mut Subscriptions,
    frame: &AnchorFrame,
) -> Result<(), WalkError> {
    while subscriptions.registered.len() > frame.mark {
        let kind = subscriptions.registered.pop().ok_or(WalkError::Library)?;
        *subscriptions
            .demand
            .get_mut(kind)
            .ok_or(WalkError::Library)? -= 1;
        subscriptions.tokens -=
            usize::from(program.enter.0.get(kind).ok_or(WalkError::Library)?.token);
        let _closed = subscriptions
            .descendants
            .get_mut(kind)
            .and_then(Vec::pop)
            .ok_or(WalkError::Library)?;
    }
    let index = usize::try_from(frame.node.kind).map_err(|_err| WalkError::Library)?;
    if let Some(starts) = subscriptions.scopes.get(index) {
        for &(target, _) in starts.iter().rev() {
            *subscriptions
                .demand
                .get_mut(target)
                .ok_or(WalkError::Library)? -= 1;
            subscriptions.tokens -=
                usize::from(program.enter.0.get(target).ok_or(WalkError::Library)?.token);
            let _retired = subscriptions
                .scoped
                .get_mut(target)
                .and_then(Vec::pop)
                .ok_or(WalkError::Library)?;
        }
    }
    Ok(())
}
impl<'file> AnchorTraversal<'file> {
    /// Entry decisions indexed by the provider kind.
    fn branch(&self, kind: KindBits) -> Option<&TagSwitch> {
        self.program.enter.0.get(usize::from(u16::from(kind)))
    }
    /// A gap separates the event from the nearest retained frame.
    fn parent(&self) -> Option<&AnchorFrame> {
        if self.ignored_depth != 0 {
            return None;
        }
        self.arena.stack.get(self.depth.checked_sub(1)?)
    }
    /// Validate bounds for every delivery, even an unwitnessed production.
    fn completed(
        &self,
        node: SyntaxNode,
        line: Count,
        end: Boundary,
        leaf: LeafEvent,
    ) -> Result<Completed<'file>, WalkError> {
        let source = <&[u8]>::from(self.source);
        let start = usize::try_from(node.start).map_err(|_e| WalkError::Library)?;
        let finish = usize::try_from(end).map_err(|_e| WalkError::Library)?;
        let bytes = source.get(start..finish).ok_or(WalkError::Library)?;
        Ok(Completed {
            node,
            end,
            bytes,
            line,
            leaf,
        })
    }
    /// Advance preorder counts and materialize a missing sibling owner.
    #[inline]
    fn observe(&mut self, node: SyntaxNode) -> Result<(), WalkError> {
        if self.program.lines {
            let source = <&[u8]>::from(self.source);
            let (Ok(lo), Ok(hi)) = (usize::try_from(self.scanned), usize::try_from(node.start))
            else {
                return Err(WalkError::Library);
            };
            let Some(segment) = source.get(lo..hi) else {
                return Err(WalkError::Library);
            };
            self.line.0 += segment.split(|byte| *byte == b'\n').count() - 1;
            self.scanned = node.start;
        }
        // An otherwise unobserved parent becomes a sibling scope only
        // when a reachable child arrives. Its kind cannot be an ancestor target.
        if self.ignored_depth > 0 {
            let gap = self.ignored_depth - 1;
            self.ignored_depth = 0;
            self.push(
                SyntaxNode {
                    kind: u32::MAX,
                    ..node
                },
                gap,
            )?;
        }

        if let Some(branch) = self
            .program
            .enter
            .0
            .get(usize::try_from(node.kind).map_err(|_err| WalkError::Library)?)
        {
            for &slot in &branch.nested {
                *self.arena.nested.get_mut(slot).ok_or(WalkError::Library)? += 1;
            }
        }
        Ok(())
    }

    /// Any independent, direct or dynamically subscribed transition.
    #[inline]
    fn reachable(&self, index: StackDepth) -> Reachable {
        self.arena
            .subscriptions
            .demand
            .get(index)
            .is_some_and(|count| *count != 0)
            || (self.parent().is_some_and(|frame| {
                frame.children & (1_u64 << (index % 64)) != 0
                    && (!frame.pending.is_empty()
                        || !frame.inherited.is_empty()
                        || usize::try_from(frame.node.kind).is_ok_and(|parent| {
                            self.program
                                .enter
                                .0
                                .get(parent)
                                .and_then(|branch| branch.triggered.get(index))
                                .is_some_and(|&group| group != 0)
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
                preceding: Vec::new(),
                dynamic: false,
                generation: 0,
                positions: Vec::new(),

                words: vec![(0, 0); self.program.independent.0.len()],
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
        frame.preceding.clear();
        frame.words.resize(self.program.independent.0.len(), (0, 0));
        frame.generation = 0;
        frame.inherited.clear();

        Ok(())
    }
}
