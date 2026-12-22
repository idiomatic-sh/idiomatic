//! A nested-word transducer. The stack retains only active decisions,
//! scoped reductions and projected captures.
use super::interface::{AnchorMatchServicePort, AnchorSinkServicePort};
use super::schema::{AnchorFrame, AnchorTraversal, Arena, LiveMatch, WaitingMatch, Witnesses};
use super::schema::{MatchedSibling, Subscription, accepts, direct, witness};
use crate::pack_compile::schema::{AnchorHit, AnchorProgram, Capture, Continuation, RuleBitset};
use crate::pack_compile::schema::{ContinuationId, Retention};
use instrumentation::Instruments;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_visit::interface::SyntaxVisitServicePort;
use ryo_language::walk::concepts::syntax_visit::schema::SyntaxNode;
use ryo_language::{KindBits, TokenDemand};
use ryo_plan::pattern_plan::types::{CaptureMode, Navigation, Seal};
use ryo_table::table::types::Count;
use std::cell::RefCell;

/// Matcher bound to a single file.
pub(super) struct AnchorSinkWriter<'a, I> {
    /// Worker storage returned after a balanced visit.
    pool: &'a RefCell<Arena>,
    /// Current file and nested continuations.
    traversal: AnchorTraversal<'a>,
    /// Selected measurements.
    instruments: I,
}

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

/// Return a complete set of reduction slots to its width class.
fn recycle(active: LiveMatch, pool: &mut [Vec<Vec<Witnesses>>]) {
    if !active.edges.is_empty()
        && let Some(free) = pool.get_mut(active.edges.len())
    {
        free.push(active.edges);
    }
}

/// Evaluate source tests after the local child reductions succeed.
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

impl<I: Instruments> SyntaxVisitServicePort for AnchorSinkWriter<'_, I> {
    fn token_demand(&self, kind: KindBits) -> TokenDemand {
        let sink = &self.traversal;
        let index = usize::from(u16::from(kind));
        if sink
            .program
            .enter
            .0
            .get(index)
            .is_some_and(|branch| !branch.any.0.is_empty() || !branch.exact.is_empty())
            && sink.reachable(index)
        {
            TokenDemand::WithTokens
        } else {
            TokenDemand::NodesOnly
        }
    }
    fn enter(&mut self, node: SyntaxNode) {
        let sink = &mut self.traversal;
        let Ok(index) = usize::try_from(node.kind) else {
            sink.status = Err(WalkError::Library);
            return;
        };
        if !sink.reachable(index) {
            sink.ignored_depth += 1;
            return;
        }
        let _span = self.instruments.span(module_path!().into());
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
                sink.enter(index)?;
                Ok(())
            })();
        }
    }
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

                for active in frame.live.drain(..) {
                    let state = active.state;
                    let Some(code) = sink.program.code.get(state.0) else {
                        return Err(WalkError::Library);
                    };
                    if !accepts_local(code, &active, bytes, frame.line, ancestors) {
                        recycle(active, &mut sink.arena.reductions);
                        continue;
                    }
                    if code.line_head
                        && source
                            .get(..start)
                            .ok_or(WalkError::Library)?
                            .iter()
                            .rev()
                            .take_while(|&&byte| byte != b'\n')
                            .any(|byte| !byte.is_ascii_whitespace())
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
                    enclosing(
                        sink.program,
                        &mut frame.pending,
                        state,
                        node,
                        &sink.arena.bindings,
                    )?;
                    propagate(
                        sink.program,
                        ancestors,
                        descendants,
                        state,
                        node,
                        &sink.arena.bindings,
                    )?;
                    recycle(active, &mut sink.arena.reductions);
                }
                seal_scope(
                    sink.program,
                    ancestors,
                    &mut sink.arena.product,
                    &mut sink.emitted,
                    frame,
                )?;

                Ok(())
            })();
        }
    }
}
impl<I: Instruments> AnchorSinkServicePort for AnchorSinkWriter<'_, I> {
    fn finish(self) -> Result<Vec<AnchorHit>, WalkError> {
        self.traversal.status?;
        if self.traversal.depth != 0 || self.traversal.ignored_depth != 0 {
            return Err(WalkError::Library);
        }
        *self.pool.borrow_mut() = self.traversal.arena;
        Ok(self.traversal.emitted)
    }
}

/// Select the observer once for all files of a worker.
pub(super) struct AnchorMatchService<I> {
    /// Storage available to the next file.
    pool: RefCell<Arena>,
    /// Shared recorder.
    instruments: I,
}

impl<I: Instruments> AnchorMatchService<I> {
    /// Bind a worker recorder.
    pub(super) fn new(instruments: I) -> Self {
        Self {
            instruments,
            pool: RefCell::default(),
        }
    }
}
impl<I: Instruments> AnchorMatchServicePort for AnchorMatchService<I> {
    type Sink<'a>
        = AnchorSinkWriter<'a, I>
    where
        Self: 'a;
    fn open<'a>(&'a self, program: &'a AnchorProgram, source: ByteSlice<'a>) -> Self::Sink<'a> {
        Self::Sink::new(&self.pool, program, source, self.instruments.clone())
    }
}
impl<'a, I: Instruments> AnchorSinkWriter<'a, I> {
    /// Start the file in the worker storage, which is returned at finish.
    pub(super) fn new(
        pool: &'a RefCell<Arena>,
        program: &'a AnchorProgram,
        source: ByteSlice<'a>,
        instruments: I,
    ) -> Self {
        let mut arena = pool.replace(Arena::default());
        arena.subscriptions.scoped.resize(program.enter.0.len(), 0);
        arena
            .subscriptions
            .descendants
            .resize_with(program.enter.0.len(), Vec::new);
        let width = program.reduction_width;
        arena.reductions.resize_with(width + 1, Vec::new);
        Self {
            pool,
            instruments,
            traversal: AnchorTraversal {
                status: Ok(()),
                program,
                source,
                arena,
                enabled: RuleBitset::default(),
                emitted: Vec::new(),
                scanned: 0,
                line: Count(1),
                depth: 0,
                ignored_depth: 0,
            },
        }
    }
}
/// Only demanded edge witnesses propagate to open scopes.
fn propagate(
    program: &AnchorProgram,
    stack: &mut [AnchorFrame],
    descendants: &[Subscription],
    state: ContinuationId,
    node: SyntaxNode,
    bindings: &[Capture],
) -> Result<(), WalkError> {
    let matched = program.code.get(state.0).ok_or(WalkError::Library)?;
    if matched.retention == Retention::Terminal {
        return Ok(());
    }
    let depth = stack.len();
    let Some((parent, ancestors)) = stack.split_last_mut() else {
        return Ok(());
    };
    for request in parent.inherited.iter().chain(descendants) {
        if request.state != state || !accepts(*request, node) {
            continue;
        }
        if request.wrapper.is_none() && request.depth < ancestors.len() {
            let owner = ancestors
                .get(request.depth)
                .and_then(|frame| frame.live.get(request.active))
                .ok_or(WalkError::Library)?;
            let stops = &program
                .code
                .get(owner.state.0)
                .and_then(|code| code.edges.get(request.edge))
                .ok_or(WalkError::Library)?
                .stops;
            if !stops.is_empty()
                && (stops.contains(&parent.node.kind)
                    || ancestors
                        .iter()
                        .skip(request.depth + 1)
                        .any(|frame| stops.contains(&frame.node.kind)))
            {
                continue;
            }
        }
        let active = if request.depth == ancestors.len() {
            parent.live.get_mut(request.active)
        } else {
            ancestors
                .get_mut(request.depth)
                .and_then(|owner| owner.live.get_mut(request.active))
        }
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
            if edge.target == state && direct(edge, node) {
                witness(edge, hold, node, bindings);
            }
        }
    }
    if matched.retention == Retention::Siblings {
        parent.previous.push(MatchedSibling {
            state,
            node,
            bindings: bindings.to_vec(),
        });
    }
    for pending in &mut parent.pending {
        if pending.parent != depth || pending.node.id >= node.id {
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
