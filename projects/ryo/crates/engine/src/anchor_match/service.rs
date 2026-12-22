//! A nested-word transducer. The stack retains only active decisions,
//! scoped reductions and projected captures.
use super::interface::{AnchorMatchServicePort, AnchorSinkServicePort};
use super::schema::{
    AnchorFrame, LiveMatch, MatchedSibling, Subscription, WaitingMatch, Witnesses,
};
use crate::pack_compile::schema::{
    AnchorHit, AnchorProgram, ByteSwitch, Capture, Continuation, ContinuationId, Edge, RuleBitset,
};
use instrumentation::Instruments;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_visit::interface::SyntaxVisitServicePort;
use ryo_language::walk::concepts::syntax_visit::schema::SyntaxNode;
use ryo_language::{KindBits, TokenDemand};
use ryo_plan::pattern_plan::types::{CaptureMode, Navigation, Seal};
use ryo_table::table::types::Count;

/// Matcher bound to a single file.
pub(super) struct AnchorSinkWriter<'a, I> {
    /// Current file and nested continuations.
    traversal: Traversal<'a>,
    /// Selected measurements.
    instruments: I,
}

/// Mutable state of one traversal.
struct Traversal<'a> {
    /// Immutable machine.
    program: &'a AnchorProgram,
    /// Source bytes retained by the caller.
    source: ByteSlice<'a>,
    /// Live ancestor stack.
    stack: Vec<AnchorFrame>,
    /// Emitted node slots.
    emitted: Vec<AnchorHit>,
    /// Reusable intermediate ranges for the current reduction.
    bindings: Vec<Capture>,
    /// Product of correlated child choices.
    product: Vec<Capture>,
    /// Reusable frame storage by depth.
    frames: Vec<AnchorFrame>,
    /// Last byte counted for line tests.
    scanned: Boundary,
    /// Running one-based line.
    line: Count,
    /// First protocol error. No output can escape a failed visit.
    status: Result<(), WalkError>,
}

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

/// Deliver a matched child's capture without storing the child.
fn witness(edge: &Edge, hold: &mut Witnesses, node: SyntaxNode, bindings: &[Capture]) {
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

/// Whether an edge is active at the incoming event.
type Reachable = bool;

/// A forwarded subscription requires the wrapper's exact outgoing role.
fn accepts(request: Subscription, node: SyntaxNode) -> Reachable {
    request
        .wrapper
        .is_none_or(|step| u32::from(u16::from(step.field)) == node.field)
}

/// Install only transitions reachable from a live parent or an unbroken path.
fn inherit(
    program: &AnchorProgram,
    stack: &[AnchorFrame],
    frame: &mut AnchorFrame,
) -> Result<(), WalkError> {
    frame.inherited.clear();
    let Some(parent) = stack.last() else {
        return Ok(());
    };
    let node = frame.node;
    let forwards = |request: Subscription| {
        request
            .wrapper
            .is_none_or(|step| u32::from(u16::from(step.kind)) == node.kind)
    };
    frame.inherited.extend(
        parent
            .inherited
            .iter()
            .copied()
            .filter(|request| accepts(*request, node) && forwards(*request)),
    );
    for (active, live) in parent.live.iter().enumerate() {
        let code = program.code.get(live.state.0).ok_or(WalkError::Library)?;
        for (edge, path) in code.edges.iter().enumerate() {
            if path.axis != Navigation::Descendant
                && (path.through.is_none() || !direct(path, node))
            {
                continue;
            }
            let request = Subscription {
                depth: stack.len() - 1,
                active,
                edge,
                state: path.target,
                wrapper: path.through,
            };
            if forwards(request) {
                frame.inherited.push(request);
            }
        }
    }
    Ok(())
}

/// One step from the requesting state.
fn direct(edge: &Edge, node: SyntaxNode) -> Reachable {
    edge.axis == Navigation::Child
        || matches!(edge.axis, Navigation::Field(role) if node.field == u32::from(u16::from(role)))
}

/// A nested state starts only below an active subscriber.
fn requested(
    program: &AnchorProgram,
    stack: &[AnchorFrame],
    state: ContinuationId,
    node: SyntaxNode,
) -> Result<Reachable, WalkError> {
    if program
        .code
        .get(state.0)
        .ok_or(WalkError::Library)?
        .independent
    {
        return Ok(true);
    }
    let Some(parent) = stack.last() else {
        return Ok(false);
    };
    if parent
        .inherited
        .iter()
        .any(|request| request.state == state && accepts(*request, node))
    {
        return Ok(true);
    }
    for live in &parent.live {
        let code = program.code.get(live.state.0).ok_or(WalkError::Library)?;
        if code.edges.iter().any(|edge| {
            edge.target == state && (direct(edge, node) || edge.axis == Navigation::Descendant)
        }) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Only demanded edge witnesses propagate to open scopes.
fn propagate(
    program: &AnchorProgram,
    stack: &mut [AnchorFrame],
    state: ContinuationId,
    node: SyntaxNode,
    bindings: &[Capture],
) -> Result<(), WalkError> {
    if !program.code.get(state.0).ok_or(WalkError::Library)?.used {
        return Ok(());
    }
    let Some((parent, ancestors)) = stack.split_last_mut() else {
        return Ok(());
    };
    for request in &parent.inherited {
        if request.state != state || !accepts(*request, node) {
            continue;
        }
        let active = ancestors
            .get_mut(request.depth)
            .and_then(|owner| owner.live.get_mut(request.active))
            .ok_or(WalkError::Library)?;
        let edge = program
            .code
            .get(active.state.0)
            .and_then(|code| code.edges.get(request.edge))
            .ok_or(WalkError::Library)?;
        let hold = active
            .edges
            .get_mut(request.edge)
            .ok_or(WalkError::Library)?;
        witness(edge, hold, node, bindings);
    }
    for active in &mut parent.live {
        let code = program.code.get(active.state.0).ok_or(WalkError::Library)?;
        for (edge, hold) in code.edges.iter().zip(&mut active.edges) {
            if edge.target == state && (direct(edge, node) || edge.axis == Navigation::Descendant) {
                witness(edge, hold, node, bindings);
            }
        }
    }
    if program.siblings.contains(&state) {
        parent.previous.push(MatchedSibling {
            state,
            node,
            bindings: bindings.to_vec(),
        });
    }
    for pending in &mut parent.pending {
        if pending.parent != parent.node.id || pending.node.id >= node.id {
            continue;
        }
        let terminal = program
            .code
            .get(pending.active.state.0)
            .ok_or(WalkError::Library)?;
        for (edge, hold) in terminal.edges.iter().zip(&mut pending.active.edges) {
            if edge.target == state
                && (edge.axis == Navigation::Before
                    || (edge.axis == Navigation::Next
                        && pending.node.ordinal.checked_add(1) == Some(node.ordinal)))
            {
                witness(edge, hold, node, bindings);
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
) -> Result<LiveMatch, WalkError> {
    let code = program.code.get(state.0).ok_or(WalkError::Library)?;
    let mut edges = Vec::with_capacity(code.edges.len());
    for edge in &code.edges {
        let mut hold = Witnesses::default();
        if matches!(edge.axis, Navigation::After | Navigation::Prev)
            && let Some(parent) = stack.last()
        {
            for previous in &parent.previous {
                if previous.state == edge.target
                    && (edge.axis == Navigation::After
                        || previous.node.ordinal.checked_add(1) == Some(node.ordinal))
                {
                    witness(edge, &mut hold, previous.node, &previous.bindings);
                }
            }
        }
        edges.push(hold);
    }
    Ok(LiveMatch { state, edges })
}

/// Record completed ancestor predicates before sealing the enclosing scope.
fn enclosing(
    program: &AnchorProgram,
    pending: &mut [WaitingMatch],
    state: ContinuationId,
    node: SyntaxNode,
    bindings: &[Capture],
) -> Result<(), WalkError> {
    for waiting in pending {
        let terminal = program
            .code
            .get(waiting.active.state.0)
            .ok_or(WalkError::Library)?;
        for (edge, hold) in terminal.edges.iter().zip(&mut waiting.active.edges) {
            if !hold.closed
                && edge.target == state
                && matches!(
                    edge.axis,
                    Navigation::Ancestor | Navigation::Parent | Navigation::Nearest
                )
            {
                witness(edge, hold, node, bindings);
            }
        }
    }
    Ok(())
}

/// A nearest test always stops at the first enclosing kind, including a failed predicate.
fn seal_scope(
    program: &AnchorProgram,
    stack: &mut [AnchorFrame],
    product: &mut Vec<Capture>,
    emitted: &mut Vec<AnchorHit>,
    frame: &mut AnchorFrame,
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
                slot,
                id: node.id,
                start: node.start
                    + u32::try_from(span.start()).map_err(|_error| WalkError::Library)?,
                end: node.start + u32::try_from(span.end()).map_err(|_error| WalkError::Library)?,
            });
        }
    } else {
        rows.push(Capture {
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

/// Exact spellings have no outgoing edges and can open directly at leave.
fn exact(
    program: &AnchorProgram,
    stack: &[AnchorFrame],
    frame: &mut AnchorFrame,
    bytes: &SourceBytes,
) -> Result<(), WalkError> {
    let node = frame.node;
    let index = usize::try_from(node.kind).map_err(|_err| WalkError::Library)?;
    if let Some(branch) = program.enter.0.get(index) {
        for arm in std::iter::once(&branch.any).chain(branch.exact.get(&node.tag)) {
            if let Some(states) = arm.exact.get(bytes) {
                for state in states {
                    if requested(program, stack, *state, node)? {
                        frame.live.push(LiveMatch {
                            state: *state,
                            edges: Vec::new(),
                        });
                    }
                }
            }
        }
    }
    Ok(())
}

/// A byte arm can carry child requirements, so its counters open with its tag.
fn activate(
    program: &AnchorProgram,
    stack: &[AnchorFrame],
    frame: &mut AnchorFrame,
    branch: &ByteSwitch,
) -> Result<(), WalkError> {
    for state in &branch.any {
        if requested(program, stack, *state, frame.node)? {
            frame.live.push(open(program, stack, *state, frame.node)?);
        }
    }
    Ok(())
}

impl<I: Instruments> SyntaxVisitServicePort for AnchorSinkWriter<'_, I> {
    fn token_demand(&self, kind: KindBits) -> TokenDemand {
        if self
            .traversal
            .program
            .enter
            .0
            .get(usize::from(u16::from(kind)))
            .is_some_and(|branch| {
                !branch.any.any.is_empty()
                    || !branch.any.exact.is_empty()
                    || !branch.exact.is_empty()
            })
        {
            TokenDemand::WithTokens
        } else {
            TokenDemand::NodesOnly
        }
    }
    fn enter(&mut self, node: SyntaxNode) {
        let _span = self.instruments.span(module_path!().into());
        if self.traversal.status.is_ok() {
            let sink = &mut self.traversal;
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
                let mut frame = sink.frames.pop().unwrap_or_else(|| AnchorFrame {
                    node,
                    line: sink.line,
                    inherited: Vec::new(),
                    live: Vec::new(),
                    previous: Vec::new(),
                    pending: Vec::new(),
                });
                frame.node = node;
                frame.line = sink.line;
                frame.previous.clear();
                inherit(sink.program, &sink.stack, &mut frame)?;
                if let Ok(index) = usize::try_from(node.kind)
                    && let Some(branch) = sink.program.enter.0.get(index)
                {
                    activate(sink.program, &sink.stack, &mut frame, &branch.any)?;
                    if let Some(selected) = branch.exact.get(&node.tag) {
                        activate(sink.program, &sink.stack, &mut frame, selected)?;
                    }
                }
                sink.stack.push(frame);
                Ok(())
            })();
        }
    }
    fn leave(&mut self, end: Boundary) {
        let _span = self.instruments.span(module_path!().into());
        if self.traversal.status.is_ok() {
            let sink = &mut self.traversal;
            sink.status = (|| {
                let Some(mut frame) = sink.stack.pop() else {
                    return Err(WalkError::Library);
                };
                let node = frame.node;
                let source = <&[u8]>::from(sink.source);
                let (Ok(start), Ok(finish)) = (usize::try_from(node.start), usize::try_from(end))
                else {
                    return Err(WalkError::Library);
                };
                let Some(bytes) = source.get(start..finish) else {
                    return Err(WalkError::Library);
                };
                exact(sink.program, &sink.stack, &mut frame, bytes)?;
                for active in frame.live.drain(..) {
                    let state = active.state;
                    let Some(code) = sink.program.code.get(state.0) else {
                        return Err(WalkError::Library);
                    };
                    if code
                        .source
                        .as_ref()
                        .is_some_and(|expected| expected.as_slice() != bytes)
                    {
                        continue;
                    }
                    if let Some(line) = code.line
                        && line != frame.line
                    {
                        continue;
                    }
                    if satisfied(
                        code,
                        &active,
                        if sink.stack.is_empty() {
                            ScopePhase::Closed
                        } else {
                            ScopePhase::Local
                        },
                    )
                    .is_none()
                    {
                        continue;
                    }
                    if !code.required.iter().all(|test| test.is_match(bytes))
                        || code.forbidden.iter().any(|test| test.is_match(bytes))
                    {
                        continue;
                    }
                    capture(code, node, end, bytes, &mut sink.bindings)?;
                    if code.projection.is_some() && sink.bindings.is_empty() {
                        continue;
                    }
                    if code.delayed
                        && let Some(parent) = sink.stack.last_mut()
                    {
                        parent.pending.push(WaitingMatch {
                            parent: parent.node.id,
                            node,
                            active,
                            bindings: sink.bindings.clone(),
                        });
                        continue;
                    }
                    combine(code, &active, &mut sink.bindings, &mut sink.product);
                    emit(&code.emit, code.width, &sink.bindings, &mut sink.emitted)?;
                    enclosing(
                        sink.program,
                        &mut frame.pending,
                        state,
                        node,
                        &sink.bindings,
                    )?;
                    propagate(sink.program, &mut sink.stack, state, node, &sink.bindings)?;
                }
                seal_scope(
                    sink.program,
                    &mut sink.stack,
                    &mut sink.product,
                    &mut sink.emitted,
                    &mut frame,
                )?;
                sink.frames.push(frame);
                Ok(())
            })();
        }
    }
}
impl<I: Instruments> AnchorSinkServicePort for AnchorSinkWriter<'_, I> {
    fn finish(self) -> Result<Vec<AnchorHit>, WalkError> {
        self.traversal.status?;
        if !self.traversal.stack.is_empty() {
            return Err(WalkError::Library);
        }
        Ok(self.traversal.emitted)
    }
}

/// Select the observer once for all files of a worker.
pub(super) struct AnchorMatchService<I> {
    /// Shared recorder.
    instruments: I,
}

impl<I: Instruments> AnchorMatchService<I> {
    /// Bind a worker recorder.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}
impl<I: Instruments> AnchorMatchServicePort for AnchorMatchService<I> {
    type Sink<'a>
        = AnchorSinkWriter<'a, I>
    where
        Self: 'a;
    fn open<'a>(&'a self, program: &'a AnchorProgram, source: ByteSlice<'a>) -> Self::Sink<'a> {
        Self::Sink::from((self.instruments.clone(), program, source))
    }
}

impl<'a, I: Instruments> From<(I, &'a AnchorProgram, ByteSlice<'a>)> for AnchorSinkWriter<'a, I> {
    fn from((instruments, program, source): (I, &'a AnchorProgram, ByteSlice<'a>)) -> Self {
        Self::new(instruments, program, source)
    }
}

impl<'a, I: Instruments> AnchorSinkWriter<'a, I> {
    /// Start a fresh stack for a single borrowed input.
    pub(super) const fn new(
        instruments: I,
        program: &'a AnchorProgram,
        source: ByteSlice<'a>,
    ) -> Self {
        Self {
            traversal: Traversal {
                status: Ok(()),
                program,
                source,
                scanned: 0,
                line: Count(1),
                stack: Vec::new(),
                emitted: Vec::new(),
                bindings: Vec::new(),
                product: Vec::new(),
                frames: Vec::new(),
            },
            instruments,
        }
    }
}
