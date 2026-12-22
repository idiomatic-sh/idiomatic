//! Indexed transitions between open scopes.
use super::interface::TransitionsServicePort;
use crate::anchor_match::schema::{
    AnchorEntry, AnchorFrame, LiveMatch, MatchedSibling, Subscription, WaitingMatch,
    WitnessDelivery, Witnesses,
};
use crate::pack_compile::schema::{
    AnchorProgram, Capture, Continuation, ContinuationId, DispatchWord, Edge, Retention, RuleBitset,
};
use instrumentation::Instruments;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_visit::schema::SyntaxNode;
use ryo_plan::pattern_plan::types::{Navigation, Seal};
/// Active stack position.
type StackDepth = usize;
/// Whether this transition is selected.
type Reachable = bool;
/// Compiled transition dispatch for one worker.
pub(super) struct TransitionsService<I> {
    /// Worker measurements.
    instruments: I,
}
impl<I: Instruments> TransitionsService<I> {
    /// Bind the recorder.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}
impl<I: Instruments> TransitionsServicePort for TransitionsService<I> {
    fn deliver(&self, result: WitnessDelivery<'_>) -> Result<(), WalkError> {
        let WitnessDelivery {
            program,
            ancestors,
            descendants,
            pending,
            state,
            node,
            bindings,
        } = result;
        if !pending.is_empty() {
            enclosing(program, pending, state, node, bindings)?;
        }
        propagate(program, ancestors, descendants, state, node, bindings)
    }
    fn enter(&self, entry: AnchorEntry<'_>) -> Result<(), WalkError> {
        let _span = self.instruments.span(module_path!().into());
        let (frame, ancestors) = entry.path.split_last_mut().ok_or(WalkError::Library)?;
        let node = frame.node;
        let depth = ancestors.len();
        let index = usize::try_from(node.kind).map_err(|_err| WalkError::Library)?;
        let descendants = entry
            .subscriptions
            .descendants
            .get(index)
            .map_or(&[][..], Vec::as_slice);
        let scoped = entry
            .subscriptions
            .scoped
            .get(index)
            .map_or(&[][..], Vec::as_slice);
        entry.enabled.0.clear();
        if !descendants.is_empty()
            || !scoped.is_empty()
            || ancestors
                .last()
                .is_some_and(|parent| parent.children & (1_u64 << (node.kind % 64)) != 0)
        {
            inherit(
                entry.program,
                ancestors,
                frame,
                descendants,
                scoped,
                entry.enabled,
            )?;
        }
        frame.children = frame.inherited.iter().fold(0, |mask, sub| mask | sub.kinds);
        let mut registers = false;
        if let Some(branch) = entry.program.enter.0.get(index) {
            for selected in std::iter::once(&branch.any).chain(branch.exact.get(&node.tag)) {
                registers |= activate(
                    entry.program,
                    ancestors,
                    frame,
                    selected,
                    entry.enabled,
                    entry.reductions,
                )?;
            }
        }
        if let Some(starts) = entry.program.scopes.get(index) {
            for &(target, state) in starts {
                entry
                    .subscriptions
                    .scoped
                    .get_mut(target)
                    .ok_or(WalkError::Library)?
                    .push(state);
            }
        }
        if registers {
            subscribe(
                entry.program,
                frame,
                depth,
                &mut entry.subscriptions.descendants,
                &mut entry.subscriptions.registered,
            )?;
        }
        Ok(())
    }
}
/// Install only transitions reachable from a live parent or an unbroken path.
fn inherit(
    program: &AnchorProgram,
    stack: &[AnchorFrame],
    frame: &mut AnchorFrame,
    descendants: &[Subscription],
    scoped: &[ContinuationId],
    enabled: &mut RuleBitset,
) -> Result<(), WalkError> {
    let mut enable = |state: ContinuationId| -> Result<(), WalkError> {
        if enabled.0.is_empty() {
            enabled.0.extend_from_slice(&program.independent.0);
        }
        *enabled.0.get_mut(state.0 / 64).ok_or(WalkError::Library)? |= 1_u64 << (state.0 % 64);
        Ok(())
    };
    for &state in scoped {
        enable(state)?;
    }
    for request in descendants {
        enable(request.state)?;
    }
    let Some(parent) = stack.last() else {
        return Ok(());
    };
    let node = frame.node;
    let kind = 1_u64 << (node.kind % 64);
    if parent.children & kind == 0 {
        return Ok(());
    }
    for waiting in &parent.pending {
        if waiting.parent != stack.len() {
            continue;
        }
        let terminal = program
            .code
            .get(waiting.active.state.0)
            .ok_or(WalkError::Library)?;
        for edge in &terminal.edges {
            if edge.kinds & kind != 0
                && (edge.axis == Navigation::Before
                    || (edge.axis == Navigation::Next
                        && waiting.node.ordinal.checked_add(1) == Some(node.ordinal)))
            {
                enable(edge.target)?;
            }
        }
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
        if code.children & kind == 0 {
            continue;
        }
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
    code: &Continuation,
    stack: &[AnchorFrame],
    state: ContinuationId,
    node: SyntaxNode,
    reductions: &mut [Vec<Vec<Witnesses>>],
) -> Result<LiveMatch, WalkError> {
    if code.edges.is_empty() {
        return Ok(LiveMatch {
            state,
            edges: Vec::new(),
        });
    }
    let mut edges = reductions
        .get_mut(code.edges.len())
        .ok_or(WalkError::Library)?
        .pop()
        .unwrap_or_else(|| Vec::with_capacity(code.edges.len()));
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
#[inline]
fn activate(
    program: &AnchorProgram,
    stack: &[AnchorFrame],
    frame: &mut AnchorFrame,
    branch: &[DispatchWord],
    enabled: &RuleBitset,
    reductions: &mut [Vec<Vec<Witnesses>>],
) -> Result<Reachable, WalkError> {
    let mut registers = false;
    let wanted_states = if enabled.0.is_empty() {
        &program.independent
    } else {
        enabled
    };
    for word in branch {
        let mut pending = word.bits & wanted_states.0.get(word.index).ok_or(WalkError::Library)?;
        while pending != 0 {
            let Ok(bit) = usize::try_from(pending.trailing_zeros()) else {
                return Err(WalkError::Library);
            };
            let state = ContinuationId(word.index * 64 + bit);
            let code = program.code.get(state.0).ok_or(WalkError::Library)?;
            pending &= pending - 1;
            if code.minimum_history > stack.last().map_or(0, |parent| parent.previous.len()) {
                continue;
            }
            let active = open(code, stack, state, frame.node, reductions)?;
            registers |= !code.descendant_slots.is_empty();
            frame.children |= code.children;
            frame.live.push(active);
        }
    }
    Ok(registers)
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
        for &edge in &code.descendant_slots {
            let path = code.edges.get(edge).ok_or(WalkError::Library)?;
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

/// A forwarded subscription requires the wrapper's exact outgoing role.
fn accepts(request: Subscription, node: SyntaxNode) -> Reachable {
    request
        .wrapper
        .is_none_or(|step| u32::from(u16::from(step.field)) == node.field)
}

/// One step from the requesting state.
fn direct(edge: &Edge, node: SyntaxNode) -> Reachable {
    edge.axis == Navigation::Child
        || matches!(edge.axis, Navigation::Field(role) if node.field == u32::from(u16::from(role)))
}
/// Only demanded edge witnesses propagate to open scopes.
#[inline]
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
        if code.children & (1_u64 << (node.kind % 64)) == 0 {
            continue;
        }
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
