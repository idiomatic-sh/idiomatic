//! A nested-word transducer. The stack retains only active decisions,
//! scoped reductions and projected captures.
use super::concepts::guards::interface::GuardsServicePort;
use super::concepts::transitions::interface::TransitionsServicePort;
use super::interface::{AnchorMatchServicePort, AnchorSinkServicePort};
use super::schema::{
    AnchorClosing, AnchorEntry, AnchorFrame, AnchorTraversal, Arena, Completed, EventKind,
    LeafEntry, Reduction, SelectedWords,
};
use super::schema::{
    AnchorEmission, AnchorPreparation, AnchorProjection, AnchorSettlement, FileCoordinates,
    GuardFailure, GuardTest, GuardVerdict,
};
use super::schema::{AnchorMatchCount, AnchorMatchTotals, Measurement, RequestPhase};
use super::schema::{Subscriptions, WitnessDelivery};
use crate::pack_compile::schema::{
    AnchorHit, AnchorProgram, ContinuationId, GrammarBounds, SpellingBucket, TagSwitch, TokenRoutes,
};
use instrumentation::{Instruments, PointName};
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{CommentDemand, FactRequest};
use ryo_language::walk::concepts::syntax_visit::interface::SyntaxVisitServicePort;
use ryo_language::walk::concepts::syntax_visit::schema::SyntaxDemand;
use ryo_language::walk::concepts::syntax_visit::schema::{ChildKinds, SyntaxNode, VisitDecision};
use ryo_language::{KindBits, TokenDemand};
use ryo_table::table::types::Count;
use std::cell::RefCell;

/// File measurement owned by this operation.
enum AnchorMatchPoint {
    /// One invocation including rejected inputs.
    Match,
}
impl From<AnchorMatchPoint> for PointName {
    fn from(point: AnchorMatchPoint) -> Self {
        match point {
            AnchorMatchPoint::Match => module_path!().into(),
        }
    }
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
    started: Measurement<I::Start>,
}

impl<I: Instruments, W> Drop for AnchorSinkWriter<'_, W, I> {
    fn drop(&mut self) {
        if let Measurement::Active(started) =
            std::mem::replace(&mut self.started, Measurement::Closed)
        {
            let totals = &self.traversal.totals;
            self.instruments.leave(
                started,
                &[
                    AnchorMatchCount::RulesAdmitted(totals.rules_admitted).into(),
                    AnchorMatchCount::SubtreesSkipped(totals.subtrees_skipped).into(),
                    AnchorMatchCount::NodesEntered(totals.nodes_entered).into(),
                    AnchorMatchCount::LeavesVisited(totals.leaves_visited).into(),
                    AnchorMatchCount::MatchesOpened(totals.matches_opened).into(),
                    AnchorMatchCount::RoutesChecked(totals.routes_checked).into(),
                    AnchorMatchCount::Accepts(totals.accepts).into(),
                    AnchorMatchCount::HitsEmitted(totals.hits_emitted).into(),
                ],
            );
        }
    }
}

/// Number of open scopes.
type StackDepth = usize;

/// Absolute original byte offset.
type Boundary = u32;

impl<I: Instruments, T: TransitionsServicePort, G: GuardsServicePort> SyntaxVisitServicePort
    for AnchorSinkWriter<'_, AnchorMatchService<I, T, G>, I>
{
    #[inline]
    fn wants_fields(&self, parent: KindBits) -> SyntaxDemand {
        self.traversal
            .branch(parent)
            .map_or(SyntaxDemand::Skip, |branch| branch.fields)
    }

    #[inline]
    fn wants_tag(&self, kind: KindBits) -> SyntaxDemand {
        let branch = self.traversal.branch(kind);
        if branch.is_ok_and(|branch| !branch.exact.is_empty()) {
            SyntaxDemand::Resolve
        } else {
            SyntaxDemand::Skip
        }
    }

    #[inline]
    fn token_kinds(&self) -> ChildKinds {
        let sink = &self.traversal;
        let direct = sink.parent().map_or(0, |parent| {
            if parent.pending.is_empty() && parent.inherited.is_empty() {
                parent.tokens.kinds
            } else {
                parent.children & sink.program.tokens
            }
        });
        ChildKinds(sink.arena.subscriptions.lexical | direct)
    }

    #[inline]
    fn token_demand(&self, kind: KindBits, start: Boundary, end: Boundary) -> TokenDemand {
        let sink = &self.traversal;
        let index = usize::from(u16::from(kind));
        let Ok(branch) = sink.branch(kind) else {
            return TokenDemand::NodesOnly;
        };
        let parent = sink.parent();
        if branch.minimum_history > parent.map_or(0, |frame| frame.previous.len()) {
            return TokenDemand::NodesOnly;
        }
        let demand = &sink.arena.subscriptions.demand;
        if demand.get(index).is_some_and(|n| *n != 0) {
            return TokenDemand::WithTokens;
        }
        let Ok(frame) = parent else {
            return TokenDemand::NodesOnly;
        };
        if frame.children & (1 << (index % 64)) == 0 {
            return TokenDemand::NodesOnly;
        }
        if !frame.pending.is_empty() || !frame.inherited.is_empty() {
            return TokenDemand::WithTokens;
        }
        let Ok(owner) = usize::try_from(frame.node.kind) else {
            return TokenDemand::NodesOnly;
        };
        let branches = &sink.program.enter.0;
        let mask = branches
            .get(owner)
            .and_then(|owner| owner.spellings.get(*owner.triggered.get(index)?))
            .copied()
            .unwrap_or(0)
            & frame.tokens.spellings;
        if mask == u64::MAX {
            return TokenDemand::WithTokens;
        }
        if mask != 0
            && let (Ok(lo), Ok(hi)) = (usize::try_from(start), usize::try_from(end))
            && <&[u8]>::from(sink.source)
                .get(lo..hi)
                .is_some_and(|bytes| mask & SpellingBucket::from(bytes).0 != 0)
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
        let sink = &self.traversal;
        let demand = self
            .worker
            .guards
            .requests(sink.program, &sink.emitted, output)?;
        output.sort_unstable_by_key(|read| (read.span, read.property));
        output.dedup_by_key(|read| (read.span, read.property));
        self.phase = RequestPhase::Requested;
        Ok(demand)
    }

    #[inline]
    fn wants_children(&self, kind: KindBits) -> SyntaxDemand {
        self.traversal
            .branch(kind)
            .map_or(SyntaxDemand::Skip, |branch| branch.lookahead)
    }

    #[inline]
    fn begin_node(&mut self, kind: KindBits, children: ChildKinds) -> VisitDecision {
        let sink = &mut self.traversal;
        let index = usize::from(u16::from(kind));
        if sink.reachable(index) == SyntaxDemand::Resolve {
            sink.available = match sink.program.subtrees.get(index) {
                Some(GrammarBounds::Known(row)) => children.0 & row.children,
                Some(GrammarBounds::Unrestricted) | None => children.0,
            };
            return VisitDecision::Enter;
        }
        let subscriptions = &sink.arena.subscriptions;
        if subscriptions
            .descend
            .get(index)
            .copied()
            .unwrap_or(subscriptions.active)
            == SyntaxDemand::Skip
        {
            if I::COUNTS {
                sink.totals.subtrees_skipped += 1;
            }
            return VisitDecision::SkipSubtree;
        }
        sink.ignored_depth += 1;
        VisitDecision::Descend
    }

    #[inline]
    fn enter(&mut self, node: SyntaxNode) {
        if I::COUNTS {
            self.traversal.totals.nodes_entered += 1;
        }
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
                    totals: &mut sink.totals,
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
        if I::COUNTS {
            self.traversal.totals.leaves_visited += 1;
        }
        let sink = &mut self.traversal;
        if !matches!(self.phase, RequestPhase::Visiting) {
            sink.status = Err(WalkError::Library);
            return;
        }
        if sink.status.is_ok()
            && usize::try_from(node.kind)
                .is_ok_and(|kind| sink.reachable(kind) == SyntaxDemand::Resolve)
        {
            sink.status = (|| {
                sink.observe(node)?;
                let event =
                    Completed::try_from((sink.source, node, sink.line, end, EventKind::Leaf))?;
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
                close(&mut sink.arena.subscriptions, frame)?;
                let event = Completed::try_from((
                    sink.source,
                    frame.node,
                    frame.line,
                    end,
                    EventKind::Branch,
                ))?;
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
            self.locals(&mut closing, &branch.standalone)?;
            if !branch.local.0.is_empty() {
                let mut head = SelectedWords::try_from(&closing)?.head;
                while let Some(slot) = head.checked_sub(1) {
                    let &(_, bits, next) = SelectedWords::try_from(&closing)?
                        .words
                        .get(slot)
                        .ok_or(WalkError::Library)?;
                    head = next;
                    let mut selected = bits & branch.local.0.get(slot).copied().unwrap_or(0);
                    while selected != 0 {
                        let bit = usize::try_from(selected.trailing_zeros())
                            .map_err(|_e| WalkError::Library)?;
                        selected &= selected - 1;
                        self.accept(
                            &mut closing,
                            ContinuationId(slot * 64 + bit),
                            Reduction::Local,
                        )?;
                    }
                }
            }
            if branch.lengths & (1 << (bytes.len() % 64)) != 0
                && let Some(exact) = branch.spelling.get(bytes)
            {
                self.locals(&mut closing, exact)?;
            }
        }
        if is_leaf == EventKind::Leaf {
            if !closing.path.arena.relations.is_empty() {
                let mut relations = std::mem::take(&mut closing.path.arena.relations);
                for active in relations.drain(..) {
                    self.accept(&mut closing, active.state, Reduction::Active(active))?;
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
                self.accept(closing, active.state, Reduction::Active(active))?;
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
            let SelectedWords {
                generation, words, ..
            } = SelectedWords::try_from(&*closing)?;
            let slot = state.0 / 64;
            let mask = 1 << (state.0 % 64);
            let &(stamp, bits, _) = words.get(slot).ok_or(WalkError::Library)?;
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
                self.accept(closing, state, Reduction::Local)?;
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
        reduction: Reduction,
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
        let pending = if leaf == EventKind::Leaf {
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
        if I::COUNTS {
            sink.totals.accepts += 1;
        }
        if self.guards.project(AnchorProjection {
            code,
            reduction,
            nested: &sink.arena.nested,
            ancestors,
            reductions: &mut sink.arena.reductions,
            product: &mut sink.arena.product,
            node,
            source,
            bytes,
            line,
            end,
            rows: &mut sink.arena.bindings,
        })? == GuardVerdict::Reject
        {
            return Ok(());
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
            totals: &mut sink.totals,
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
        self.traversal.totals.hits_emitted =
            u64::try_from(self.traversal.emitted.len()).map_err(|_error| WalkError::Library)?;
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
    fn matches_guard(&self, test: GuardTest<'_>) -> Result<(), GuardFailure> {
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
                totals: if I::COUNTS && status.is_ok() {
                    AnchorMatchTotals::from(arena.admitted.as_slice())
                } else {
                    AnchorMatchTotals::default()
                },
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
            started: Measurement::Active(instruments.enter(AnchorMatchPoint::Match.into())),
        }
    }
}

/// Retire only buckets opened by this scope.
#[inline]
fn close(subscriptions: &mut Subscriptions, frame: &AnchorFrame) -> Result<(), WalkError> {
    let demand = &mut subscriptions.demand;
    subscriptions.lexical = frame.lexical;
    while subscriptions.registered.len() > frame.mark {
        let kind = subscriptions.registered.pop().ok_or(WalkError::Library)?;
        let bucket = subscriptions
            .descendants
            .get_mut(kind)
            .ok_or(WalkError::Library)?;
        let _closed = bucket.pop().ok_or(WalkError::Library)?;
        *demand.get_mut(kind).ok_or(WalkError::Library)? -= 1;
    }
    let index = usize::try_from(frame.node.kind).map_err(|_err| WalkError::Library)?;
    if let Some(starts) = subscriptions.scopes.get(index) {
        for &(target, _) in starts.iter().rev() {
            let bucket = subscriptions
                .scoped
                .get_mut(target)
                .ok_or(WalkError::Library)?;
            let _retired = bucket.pop().ok_or(WalkError::Library)?;
            *demand.get_mut(target).ok_or(WalkError::Library)? -= 1;
        }
    }
    Ok(())
}

impl AnchorTraversal<'_> {
    /// Entry decisions indexed by the provider kind.
    fn branch(&self, kind: KindBits) -> Result<&TagSwitch, KindBits> {
        let index = usize::from(u16::from(kind));
        self.program.enter.0.get(index).ok_or(kind)
    }

    /// A gap separates the event from the nearest retained frame.
    fn parent(&self) -> Result<&AnchorFrame, StackDepth> {
        if self.ignored_depth != 0 {
            return Err(self.depth);
        }
        let last = self.depth.checked_sub(1).ok_or(self.depth)?;
        self.arena.stack.get(last).ok_or(last)
    }

    /// Advance preorder counts and materialize a missing sibling owner.
    #[inline]
    fn observe(&mut self, node: SyntaxNode) -> Result<(), WalkError> {
        if self.program.lines == SyntaxDemand::Resolve {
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
    fn reachable(&self, index: StackDepth) -> SyntaxDemand {
        if self
            .arena
            .subscriptions
            .demand
            .get(index)
            .is_some_and(|count| *count != 0)
            || (self.parent().is_ok_and(|frame| {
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
        {
            SyntaxDemand::Resolve
        } else {
            SyntaxDemand::Skip
        }
    }

    /// Reuse the next frame of the worker stack.
    #[inline]
    fn push(&mut self, node: SyntaxNode, gap: StackDepth) -> Result<(), WalkError> {
        let stack = &mut self.arena.stack;
        if stack.len() == self.depth {
            stack.push(AnchorFrame::from(node));
        }
        let frame = stack.get_mut(self.depth).ok_or(WalkError::Library)?;
        self.depth += 1;
        frame.node = node;
        frame.available = self.available;
        frame.line = self.line;
        frame.lexical = self.arena.subscriptions.lexical;
        frame.mark = self.arena.subscriptions.registered.len();
        frame.gap = gap;
        frame.children = 0;
        frame.tokens = TokenRoutes::default();
        frame.previous.clear();
        frame.history.clear();
        frame.preceding.clear();
        frame
            .words
            .resize(self.program.independent.0.len(), (0, 0, 0));
        frame.generation = 0;
        frame.inherited.clear();
        Ok(())
    }
}
