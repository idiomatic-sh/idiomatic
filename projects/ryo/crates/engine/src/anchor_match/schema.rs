//! State scoped to currently open grammar nodes.
use crate::pack_compile::schema::Edge;
use crate::pack_compile::schema::{AnchorHit, AnchorProgram, Capture, ContinuationId, RuleBitset};
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_visit::schema::SyntaxNode;
use ryo_plan::pattern_plan::types::{Navigation, Seal, Wrapper};
use ryo_table::table::types::Count;
/// Scope depth or index.
type StackDepth = usize;
/// Whether a state accepts a transition.
type Reachable = bool;

/// A reduction scoped to one edge of a continuation.
#[derive(Default)]
pub(super) struct Witnesses {
    /// Matched elements, including witnesses without projected slots.
    pub(super) count: usize,
    /// Candidate slots carried through this edge.
    pub(super) slots: Vec<Capture>,
    /// The nearest enclosing production has closed.
    pub(super) closed: bool,
    /// Earliest matched preorder id.
    pub(super) first: Option<u32>,
    /// Latest matched preorder id.
    pub(super) last: Option<u32>,
}

/// Active continuation and its local counters.
pub(super) struct LiveMatch {
    /// Compiled program counter.
    pub(super) state: ContinuationId,
    /// One reduction per nested pattern.
    pub(super) edges: Vec<Witnesses>,
}

/// Stack frame for an open production.
pub(super) struct AnchorFrame {
    /// Source position, field and grammar decisions.
    pub(super) node: SyntaxNode,
    /// Line at entry.
    pub(super) line: Count,
    /// First descendant subscription installed by this scope.
    pub(super) mark: usize,
    /// Depth of unobserved scopes immediately above this frame.
    pub(super) gap: usize,
    /// Direct child transitions can start here.
    pub(super) children: u64,
    /// Inherited transitions through consecutive wrappers only.
    pub(super) inherited: Vec<Subscription>,

    /// Viable continuations.
    pub(super) live: Vec<LiveMatch>,
    /// Only preceding siblings requested by an after edge.
    pub(super) previous: Vec<MatchedSibling>,
    /// Descendant terminals awaiting this closing event.
    pub(super) pending: Vec<WaitingMatch>,
}

/// Only siblings selected by an explicit backward edge.
pub(super) struct MatchedSibling {
    /// Matching continuation.
    pub(super) state: ContinuationId,
    /// Source position.
    pub(super) node: SyntaxNode,
    /// Projected ranges.
    pub(super) bindings: Vec<Capture>,
}

/// A locally successful terminal whose enclosing scope has yet to close.
pub(super) struct WaitingMatch {
    /// Original element.
    pub(super) node: SyntaxNode,
    /// Immediate parent identity for following-sibling evidence.
    pub(super) parent: usize,
    /// Deferred edge counters.
    pub(super) active: LiveMatch,
    /// Local captures.
    pub(super) bindings: Vec<Capture>,
}

/// Address of a reduction on the open stack. Live entries stay ordered until leave.
#[derive(Clone, Copy)]
pub(super) struct Subscription {
    /// Depth of the owning frame.
    pub(super) depth: usize,
    /// Owner's active state slot.
    pub(super) active: usize,
    /// Reduction slot.
    pub(super) edge: usize,
    /// Target kind mask including wrappers.
    pub(super) kinds: u64,
    /// Requested target.
    pub(super) state: ContinuationId,
    /// Repeated wrapper, absent for descendants.
    pub(super) wrapper: Option<Wrapper>,
}

/// Mutable state of one traversal.
pub(super) struct AnchorTraversal<'a> {
    /// Immutable machine.
    pub(super) program: &'a AnchorProgram,
    /// Source bytes retained by the caller.
    pub(super) source: ByteSlice<'a>,
    /// Depth of consecutive events with no active transition.
    pub(super) ignored_depth: usize,
    /// Reusable state owned by this visit.
    pub(super) arena: Arena,
    /// Reachable states for one event, indexed by compiled program counter.
    pub(super) enabled: RuleBitset,
    /// Emitted node slots.
    pub(super) emitted: Vec<AnchorHit>,
    /// Number of live frames in the reusable stack.
    pub(super) depth: usize,
    /// Last byte counted for line tests.
    pub(super) scanned: u32,
    /// Running one-based line.
    pub(super) line: Count,
    /// First protocol error. No output can escape a failed visit.
    pub(super) status: Result<(), WalkError>,
}

/// All allocations surviving a completed visit. Only open scopes occupy slots.
#[derive(Default)]
pub(super) struct Subscriptions {
    /// Active scope count per sibling target kind.
    pub(super) scoped: Vec<usize>,
    /// Stack of bucket changes for constant time per unsubscription.
    pub(super) registered: Vec<usize>,
    /// Descendant subscriptions indexed by the incoming grammar kind.
    pub(super) descendants: Vec<Vec<Subscription>>,
}
/// Stack and reduction storage retained by the worker.
#[derive(Default)]
pub(super) struct Arena {
    /// Live kind subscriptions.
    pub(super) subscriptions: Subscriptions,
    /// Recycled reduction vectors by edge count.
    pub(super) reductions: Vec<Vec<Vec<Witnesses>>>,
    /// Live ancestor stack.
    pub(super) stack: Vec<AnchorFrame>,
    /// Reusable intermediate ranges for the current reduction.
    pub(super) bindings: Vec<Capture>,
    /// Product of correlated child choices.
    pub(super) product: Vec<Capture>,
}
impl Subscriptions {
    /// Retire only buckets opened by this scope.
    pub(super) fn close(
        &mut self,
        program: &AnchorProgram,
        frame: &AnchorFrame,
    ) -> Result<&[Subscription], WalkError> {
        for kind in self.registered.drain(frame.mark..) {
            let _closed = self
                .descendants
                .get_mut(kind)
                .and_then(Vec::pop)
                .ok_or(WalkError::Library)?;
        }
        let index = usize::try_from(frame.node.kind).map_err(|_err| WalkError::Library)?;
        if let Some(starts) = program.scopes.get(index) {
            for &target in starts {
                *self.scoped.get_mut(target).ok_or(WalkError::Library)? -= 1;
            }
        }
        Ok(self.descendants.get(index).map_or(&[], Vec::as_slice))
    }
}
impl AnchorTraversal<'_> {
    /// Any independent, direct or dynamically subscribed transition.
    pub(super) fn reachable(&self, index: StackDepth) -> Reachable {
        self.program.starts.get(index) == Some(&true)
            || self
                .arena
                .subscriptions
                .scoped
                .get(index)
                .is_some_and(|count| *count != 0)
            || self
                .arena
                .subscriptions
                .descendants
                .get(index)
                .is_some_and(|bucket| !bucket.is_empty())
            || (self.ignored_depth == 0
                && self.depth > 0
                && self
                    .arena
                    .stack
                    .get(self.depth - 1)
                    .is_some_and(|frame| frame.children & (1_u64 << (index % 64)) != 0))
    }
    /// Reuse the next frame of the worker stack.
    pub(super) fn push(&mut self, node: SyntaxNode, gap: StackDepth) -> Result<(), WalkError> {
        let stack = &mut self.arena.stack;
        if stack.len() == self.depth {
            stack.push(AnchorFrame {
                node,
                line: self.line,
                inherited: Vec::new(),
                children: 0,
                gap,
                mark: 0,
                live: Vec::new(),

                previous: Vec::new(),
                pending: Vec::new(),
            });
        }
        let frame = stack.get_mut(self.depth).ok_or(WalkError::Library)?;
        self.depth += 1;
        frame.node = node;
        frame.line = self.line;
        frame.mark = self.arena.subscriptions.registered.len();
        frame.gap = gap;
        frame.children = 0;
        frame.previous.clear();
        frame.inherited.clear();

        Ok(())
    }
    /// Activate subscriptions for a reachable element.
    pub(super) fn enter(&mut self, index: StackDepth) -> Result<(), WalkError> {
        let node = self
            .arena
            .stack
            .get(self.depth - 1)
            .ok_or(WalkError::Library)?
            .node;
        let depth = self.depth - 1;
        let arena = &mut self.arena;
        let (ancestors, remaining) = arena.stack.split_at_mut(depth);
        let frame = remaining.first_mut().ok_or(WalkError::Library)?;
        let descendants = arena
            .subscriptions
            .descendants
            .get(index)
            .map_or(&[][..], Vec::as_slice);
        inherit(
            self.program,
            ancestors,
            frame,
            descendants,
            &mut self.enabled,
        )?;
        frame.children = frame.inherited.iter().fold(0, |mask, sub| mask | sub.kinds);
        if let Some(branch) = self.program.enter.0.get(index) {
            for selected in std::iter::once(&branch.any).chain(branch.exact.get(&node.tag)) {
                activate(
                    self.program,
                    ancestors,
                    frame,
                    selected,
                    &self.enabled,
                    &mut arena.reductions,
                )?;
            }
        }
        if let Some(starts) = self.program.scopes.get(index) {
            for &target in starts {
                *arena
                    .subscriptions
                    .scoped
                    .get_mut(target)
                    .ok_or(WalkError::Library)? += 1;
            }
        }
        subscribe(
            self.program,
            frame,
            depth,
            &mut arena.subscriptions.descendants,
            &mut arena.subscriptions.registered,
        )?;
        Ok(())
    }
}
/// Install only transitions reachable from a live parent or an unbroken path.
fn inherit(
    program: &AnchorProgram,
    stack: &[AnchorFrame],
    frame: &mut AnchorFrame,
    descendants: &[Subscription],
    enabled: &mut RuleBitset,
) -> Result<(), WalkError> {
    enabled.0.clear();
    let mut enable = |state: ContinuationId| -> Result<(), WalkError> {
        if enabled.0.is_empty() {
            enabled.0.extend_from_slice(&program.independent.0);
        }
        *enabled.0.get_mut(state.0 / 64).ok_or(WalkError::Library)? |= 1_u64 << (state.0 % 64);
        Ok(())
    };
    for request in descendants {
        enable(request.state)?;
    }
    frame.inherited.clear();
    let Some(parent) = stack.last() else {
        return Ok(());
    };
    let node = frame.node;
    let kind = 1_u64 << (node.kind % 64);
    if parent.children & kind == 0 {
        return Ok(());
    }
    let forwards = |request: Subscription| {
        request
            .wrapper
            .is_none_or(|step| u32::from(u16::from(step.kind)) == node.kind)
    };
    for &path in &parent.inherited {
        if path.kinds & kind != 0 && accepts(path, node) {
            enable(path.state)?;
            if forwards(path) {
                frame.inherited.push(path);
            }
        }
    }
    for (active, live) in parent.live.iter().enumerate() {
        let code = program.code.get(live.state.0).ok_or(WalkError::Library)?;
        for &(mask, peer) in &code.peers {
            if mask & kind != 0 {
                enable(peer)?;
            }
        }
        for (edge, path) in code.edges.iter().enumerate() {
            if path.kinds & kind == 0 || !direct(path, node) {
                continue;
            }
            enable(path.target)?;
            if path.through.is_none() {
                continue;
            }
            let subscription = Subscription {
                depth: stack.len() - 1,
                active,
                edge,
                kinds: path.kinds,
                state: path.target,
                wrapper: path.through,
            };
            if forwards(subscription) {
                frame.inherited.push(subscription);
            }
        }
    }
    Ok(())
}

/// Preceding siblings are complete when the new node opens.
fn open(
    program: &AnchorProgram,
    stack: &[AnchorFrame],
    state: ContinuationId,
    node: SyntaxNode,
    reductions: &mut [Vec<Vec<Witnesses>>],
) -> Result<LiveMatch, WalkError> {
    let code = program.code.get(state.0).ok_or(WalkError::Library)?;
    let mut edges = reductions
        .get_mut(code.edges.len())
        .and_then(Vec::pop)
        .unwrap_or_else(Vec::new);
    edges.resize_with(code.edges.len(), Witnesses::default);
    for (edge, hold) in code.edges.iter().zip(&mut edges) {
        hold.slots.clear();
        hold.count = 0;
        hold.closed = false;
        hold.first = None;
        hold.last = None;
        if matches!(
            edge.axis,
            Navigation::After | Navigation::Prev | Navigation::Prior | Navigation::Leading
        ) && let Some(parent) = stack.last()
        {
            for previous in parent.previous.iter().rev() {
                if (edge.axis == Navigation::Prev
                    && previous.node.ordinal.saturating_add(1) < node.ordinal)
                    || (edge.axis == Navigation::Prior
                        && previous.node.significant.saturating_add(1) < node.significant)
                    || (edge.axis == Navigation::Leading
                        && previous.node.significant < node.significant)
                {
                    break;
                }
                if previous.state == edge.target
                    && (edge.axis == Navigation::After
                        || (edge.axis == Navigation::Leading
                            && previous.node.significant == node.significant)
                        || (edge.axis == Navigation::Prev
                            && previous.node.ordinal.checked_add(1) == Some(node.ordinal))
                        || (edge.axis == Navigation::Prior
                            && previous.node.significant.checked_add(1) == Some(node.significant)))
                {
                    witness(edge, hold, previous.node, &previous.bindings);
                }
            }
        }
    }
    Ok(LiveMatch { state, edges })
}

/// Intersect the active subscriptions with the kind and operator switch.
fn activate(
    program: &AnchorProgram,
    stack: &[AnchorFrame],
    frame: &mut AnchorFrame,
    branch: &RuleBitset,
    enabled: &RuleBitset,
    reductions: &mut [Vec<Vec<Witnesses>>],
) -> Result<(), WalkError> {
    let wanted_states = if enabled.0.is_empty() {
        &program.independent
    } else {
        enabled
    };
    for (word, (available, wanted)) in branch.0.iter().zip(&wanted_states.0).enumerate() {
        let mut pending = available & wanted;
        while pending != 0 {
            let Ok(bit) = usize::try_from(pending.trailing_zeros()) else {
                return Err(WalkError::Library);
            };
            let state = ContinuationId(word * 64 + bit);
            let active = open(program, stack, state, frame.node, reductions)?;
            frame.children |= program
                .code
                .get(state.0)
                .ok_or(WalkError::Library)?
                .children;
            frame.live.push(active);
            pending &= pending - 1;
        }
    }
    Ok(())
}

/// Install descendant subscriptions once, then remove them in reverse scope order.
fn subscribe(
    program: &AnchorProgram,
    frame: &AnchorFrame,
    depth: StackDepth,
    buckets: &mut [Vec<Subscription>],
    registered: &mut Vec<StackDepth>,
) -> Result<(), WalkError> {
    for (active, live) in frame.live.iter().enumerate() {
        let code = program.code.get(live.state.0).ok_or(WalkError::Library)?;
        for (edge, path) in code.edges.iter().enumerate() {
            if path.axis != Navigation::Descendant {
                continue;
            }
            let target = program.code.get(path.target.0).ok_or(WalkError::Library)?;
            for &kind in &target.kinds {
                let index = usize::try_from(kind).map_err(|_err| WalkError::Library)?;
                registered.push(index);
                buckets
                    .get_mut(index)
                    .ok_or(WalkError::Library)?
                    .push(Subscription {
                        depth,
                        active,
                        edge,
                        kinds: path.kinds,
                        state: path.target,
                        wrapper: None,
                    });
            }
        }
    }
    Ok(())
}
/// Deliver a matched child's capture without storing the child.
pub(super) fn witness(edge: &Edge, hold: &mut Witnesses, node: SyntaxNode, bindings: &[Capture]) {
    hold.count += 1;
    if edge.width == 0 {
        return;
    }
    match edge.seal {
        Seal::First if hold.first.is_some_and(|first| first <= node.id) => return,
        Seal::Last if hold.last.is_some_and(|last| last >= node.id) => return,
        Seal::First | Seal::Last => hold.slots.clear(),
        Seal::Count(_) | Seal::MoreThan(_) | Seal::Absent | Seal::Exists => {}
    }
    hold.first = Some(node.id);
    hold.last = Some(node.id);
    hold.slots.extend_from_slice(bindings);
}

/// A forwarded subscription requires the wrapper's exact outgoing role.
pub(super) fn accepts(request: Subscription, node: SyntaxNode) -> Reachable {
    request
        .wrapper
        .is_none_or(|step| u32::from(u16::from(step.field)) == node.field)
}

/// One step from the requesting state.
pub(super) fn direct(edge: &Edge, node: SyntaxNode) -> Reachable {
    edge.axis == Navigation::Child
        || matches!(edge.axis, Navigation::Field(role) if node.field == u32::from(u16::from(role)))
}
