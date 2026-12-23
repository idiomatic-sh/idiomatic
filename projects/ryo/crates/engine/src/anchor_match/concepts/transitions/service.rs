//! Indexed transitions between open scopes.
use super::interface::TransitionsServicePort;
use crate::anchor_match::schema::{
    AnchorEntry, AnchorFrame, AnchorOpening, Enabled, LeafEntry, LiveMatch, MatchedSibling,
    Subscription, Subscriptions, WaitingMatch, WitnessDelivery, Witnesses,
};
use crate::pack_compile::schema::{
    AnchorProgram, Capture, Continuation, ContinuationId, DispatchWord, Edge, ReductionStart,
    Retention,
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
    #[inline]
    fn deliver(&self, result: WitnessDelivery<'_>) -> Result<(), WalkError> {
        let WitnessDelivery {
            program,
            ancestors,
            descendants,
            pending,
            relevant,
            reductions,
            state,
            node,
            bindings,
        } = result;
        if !pending.is_empty() {
            enclosing(program, pending, state, node, bindings)?;
        }
        if let Some(parent) = ancestors.last_mut() {
            let kind = 1_u64 << (node.kind % 64);
            if let Ok(owner) = usize::try_from(parent.node.kind)
                && let Some(branch) = program.enter.0.get(owner)
                && branch.triggers & kind != 0
                && let Some(&group) = branch.groups.get(state.0)
                && group != 0
            {
                let bucket = usize::try_from(group - 1).map_err(|_err| WalkError::Library)?;
                for &(target, slot, lazy) in
                    branch.receivers.get(bucket).ok_or(WalkError::Library)?
                {
                    let code = program.code.get(target.0).ok_or(WalkError::Library)?;
                    let position = parent.position(code.register);
                    if lazy
                        && relevant.get(target.0 / 64).ok_or(WalkError::Library)?
                            & (1 << (target.0 % 64))
                            == 0
                    {
                        continue;
                    }
                    if !lazy && position.is_none() {
                        continue;
                    }
                    let edge = code.edges.get(slot).ok_or(WalkError::Library)?;
                    if parent.available & code.required_kinds != code.required_kinds
                        || !direct(edge, node)
                    {
                        continue;
                    }
                    if code.reduction == ReductionStart::Child {
                        let index =
                            if let Some(index) = position.filter(|&index| index != usize::MAX) {
                                index
                            } else {
                                let index = parent.witnessed.len();
                                parent.record(code.register, index)?;
                                parent.witnessed.push(open(
                                    code,
                                    &[],
                                    target,
                                    parent.node,
                                    reductions,
                                    &[],
                                )?);
                                index
                            };
                        let active = parent.witnessed.get_mut(index).ok_or(WalkError::Library)?;
                        witness(
                            edge,
                            active.edges.get_mut(slot).ok_or(WalkError::Library)?,
                            node,
                            bindings,
                        )?;
                    } else {
                        let active = parent
                            .live
                            .get_mut(position.ok_or(WalkError::Library)?)
                            .ok_or(WalkError::Library)?;
                        witness(
                            edge,
                            active.edges.get_mut(slot).ok_or(WalkError::Library)?,
                            node,
                            bindings,
                        )?;
                    }
                }
            }
        }
        propagate(program, ancestors, descendants, state, node, bindings)
    }
    #[inline]
    fn leaf(&self, entry: LeafEntry<'_, '_>) -> Result<(), WalkError> {
        let LeafEntry {
            traversal: sink,
            node,
            bytes,
        } = entry;
        let arena = &mut sink.arena;
        let stack = arena.stack.get(..sink.depth).ok_or(WalkError::Library)?;
        let program = sink.program;
        let enabled = &mut arena.enabled;
        select(program, stack, node, None, &arena.subscriptions, enabled)?;
        let index = usize::try_from(node.kind).map_err(|_e| WalkError::Library)?;
        let Some(branch) = program.enter.0.get(index) else {
            return Ok(());
        };
        let plain = if enabled.active == enabled.generation {
            &branch.any
        } else {
            &branch.roots
        };
        for list in [
            plain.as_slice(),
            branch.exact.get(&node.tag).map_or(&[][..], Vec::as_slice),
        ] {
            for word in list {
                let mut bits = enabled.selected(program, word)?;
                while bits != 0 {
                    let bit =
                        usize::try_from(bits.trailing_zeros()).map_err(|_e| WalkError::Library)?;
                    bits &= bits - 1;
                    let state = ContinuationId(word.index * 64 + bit);
                    let code = program.code.get(state.0).ok_or(WalkError::Library)?;
                    if code.reduction == ReductionStart::Child
                        || code.required_kinds != 0
                        || code.minimum_history
                            > stack.last().map_or(0, |parent| parent.previous.len())
                        || code
                            .source
                            .as_ref()
                            .is_some_and(|expected| expected != bytes)
                    {
                        continue;
                    }
                    arena.relations.push(open(
                        code,
                        stack,
                        state,
                        node,
                        &mut arena.reductions,
                        &arena.nested,
                    )?);
                }
            }
        }
        Ok(())
    }
    #[inline]
    fn enter(&self, entry: AnchorEntry<'_>) -> Result<(), WalkError> {
        let _span = (entry.path.len() == 1).then(|| self.instruments.span(module_path!().into()));
        let (frame, ancestors) = entry.path.split_last_mut().ok_or(WalkError::Library)?;
        let node = frame.node;
        let depth = ancestors.len();
        let index = usize::try_from(node.kind).map_err(|_err| WalkError::Library)?;
        select(
            entry.program,
            ancestors,
            node,
            Some(&mut frame.inherited),
            entry.subscriptions,
            entry.enabled,
        )?;
        frame.generation = entry.enabled.generation;
        frame.dynamic = entry.enabled.active == frame.generation;
        frame.children = frame.inherited.iter().fold(0, |mask, sub| mask | sub.kinds);
        let mut registers = false;
        if let Some(branch) = entry.program.enter.0.get(index) {
            for &(required, mask) in entry
                .enabled
                .demands
                .get(index)
                .map_or(&[][..], Vec::as_slice)
            {
                if frame.available & required == required {
                    frame.children |= mask;
                }
            }
            let plain = if entry.enabled.active == entry.enabled.generation {
                &branch.any
            } else {
                &branch.roots
            };
            for selected in std::iter::once(plain).chain(branch.exact.get(&node.tag)) {
                registers |= activate(
                    entry.program,
                    ancestors,
                    frame,
                    selected,
                    entry.enabled,
                    entry.reductions,
                    AnchorOpening {
                        nested: entry.nested,
                        suffix: entry.suffix,
                    },
                )?;
            }
        }
        std::mem::swap(&mut frame.words, &mut entry.enabled.words);
        if let Some(starts) = entry.subscriptions.scopes.get(index) {
            for &(target, state) in starts {
                entry.subscriptions.tokens += usize::from(
                    entry
                        .program
                        .enter
                        .0
                        .get(target)
                        .ok_or(WalkError::Library)?
                        .token,
                );
                *entry
                    .subscriptions
                    .demand
                    .get_mut(target)
                    .ok_or(WalkError::Library)? += 1;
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
                &mut entry.subscriptions.tokens,
                &mut entry.subscriptions.demand,
                &mut entry.subscriptions.descendants,
                &mut entry.subscriptions.registered,
            )?;
        }
        Ok(())
    }
}
impl AnchorFrame {
    /// Only entries stamped by this opening event can receive a witness.
    #[inline]
    fn position(&self, register: StackDepth) -> Option<StackDepth> {
        let &(generation, index) = self.positions.get(register)?;
        (generation == self.generation && generation != 0).then_some(index)
    }
    /// Record a live or child-dependent owner without clearing the directory per event.
    #[inline]
    fn record(&mut self, register: StackDepth, index: StackDepth) -> Result<(), WalkError> {
        if self.positions.len() <= register {
            self.positions.resize(register + 1, (0, 0));
        }
        *self.positions.get_mut(register).ok_or(WalkError::Library)? = (self.generation, index);
        Ok(())
    }
}
/// Start each touched word from its independent roots exactly once.
#[inline]
fn enable(
    program: &AnchorProgram,
    enabled: &mut Enabled,
    state: ContinuationId,
) -> Result<(), WalkError> {
    let index = state.0 / 64;
    if enabled.relevant.get(index).ok_or(WalkError::Library)? & (1 << (state.0 % 64)) == 0 {
        return Ok(());
    }
    let (generation, word) = enabled.words.get_mut(index).ok_or(WalkError::Library)?;
    if *generation != enabled.generation {
        *generation = enabled.generation;
        *word = *program.independent.0.get(index).ok_or(WalkError::Library)?;
        enabled.active = enabled.generation;
    }
    *word |= 1_u64 << (state.0 % 64);
    Ok(())
}

/// Activate following siblings only within their original parent.
fn following(
    program: &AnchorProgram,
    parent: &AnchorFrame,
    depth: StackDepth,
    node: SyntaxNode,
    enabled: &mut Enabled,
) -> Result<(), WalkError> {
    let kind = 1_u64 << (node.kind % 64);
    for waiting in &parent.pending {
        if waiting.parent != depth {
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
                enable(program, enabled, edge.target)?;
            }
        }
    }
    Ok(())
}

/// Install only transitions reachable from a live parent or an unbroken path.
#[inline]
fn select(
    program: &AnchorProgram,
    stack: &[AnchorFrame],
    node: SyntaxNode,
    mut inherited: Option<&mut Vec<Subscription>>,
    subscriptions: &Subscriptions,
    enabled: &mut Enabled,
) -> Result<(), WalkError> {
    enabled.generation = enabled
        .generation
        .checked_add(1)
        .ok_or(WalkError::Library)?;
    let index = usize::try_from(node.kind).map_err(|_e| WalkError::Library)?;
    let scoped = subscriptions
        .scoped
        .get(index)
        .map_or(&[][..], Vec::as_slice);
    let descendants = subscriptions
        .descendants
        .get(index)
        .map_or(&[][..], Vec::as_slice);
    for &state in scoped {
        enable(program, enabled, state)?;
    }
    for request in descendants {
        enable(program, enabled, request.state)?;
    }
    let Some(parent) = stack.last() else {
        return Ok(());
    };
    let kind = 1_u64 << (node.kind % 64);
    if parent.children & kind == 0 {
        return Ok(());
    }
    if let Ok(owner) = usize::try_from(parent.node.kind)
        && let Some(branch) = program.enter.0.get(owner)
        && branch.triggers & kind != 0
        && let Some(&group) = branch
            .triggered
            .get(usize::try_from(node.kind).map_err(|_err| WalkError::Library)?)
    {
        let range = branch.ranges.get(group).ok_or(WalkError::Library)?;
        for path in branch.routes.get(range.clone()).ok_or(WalkError::Library)? {
            if path.axis != Navigation::Child
                && !matches!(path.axis,Navigation::Field(field) if u32::from(u16::from(field))==node.field)
            {
                continue;
            }
            let position = path.owner.and_then(|id| parent.position(id));
            if path.owner.is_some() && position.is_none() {
                continue;
            }
            enable(program, enabled, path.target)?;
            if let Some(output) = inherited.as_deref_mut()
                && let Some((edge, step)) = path.wrapper
                && u32::from(u16::from(step.kind)) == node.kind
            {
                let active = position.ok_or(WalkError::Library)?;
                let kinds = program
                    .code
                    .get(parent.live.get(active).ok_or(WalkError::Library)?.state.0)
                    .and_then(|code| code.edges.get(edge))
                    .ok_or(WalkError::Library)?
                    .kinds;
                output.push(Subscription {
                    depth: stack.len() - 1,
                    active,
                    edge,
                    kinds,
                    state: path.target,
                    wrapper: Some(step),
                });
            }
        }
    }
    if !parent.pending.is_empty() {
        following(program, parent, stack.len(), node, enabled)?;
    }
    let forwards = |request: Subscription| {
        request
            .wrapper
            .is_none_or(|step| u32::from(u16::from(step.kind)) == node.kind)
    };
    for &path in &parent.inherited {
        if path.kinds & kind != 0 && accepts(path, node) {
            enable(program, enabled, path.state)?;
            if let Some(output) = inherited.as_deref_mut()
                && forwards(path)
            {
                output.push(path);
            }
        }
    }
    Ok(())
}

/// Preceding siblings are complete when the new node opens.
#[inline]
fn open(
    code: &Continuation,
    stack: &[AnchorFrame],
    state: ContinuationId,
    node: SyntaxNode,
    reductions: &mut [Vec<Vec<Witnesses>>],
    nested: &[StackDepth],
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
        if let Some(slot) = edge.counter {
            hold.count = if edge.axis == Navigation::After {
                stack
                    .last()
                    .and_then(|parent| parent.preceding.get(slot))
                    .copied()
                    .unwrap_or(0)
            } else {
                *nested.get(slot).ok_or(WalkError::Library)?
            };
            continue;
        }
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
                            && !previous.node.trivia
                            && previous.node.significant.checked_add(1) == Some(node.significant)))
                {
                    witness(
                        edge,
                        hold,
                        previous.node,
                        parent
                            .history
                            .get(previous.bindings.clone())
                            .ok_or(WalkError::Library)?,
                    )?;
                    if edge.seal == Seal::Last
                        || (edge.width == 0
                            && matches!(edge.seal, Seal::Absent | Seal::Exists | Seal::First))
                    {
                        break;
                    }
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
    enabled: &Enabled,
    reductions: &mut [Vec<Vec<Witnesses>>],
    AnchorOpening { nested, suffix }: AnchorOpening<'_>,
) -> Result<Reachable, WalkError> {
    let mut registers = false;
    for word in branch {
        let mut pending = enabled.selected(program, word)?;
        while pending != 0 {
            let Ok(bit) = usize::try_from(pending.trailing_zeros()) else {
                return Err(WalkError::Library);
            };
            let state = ContinuationId(word.index * 64 + bit);
            let code = program.code.get(state.0).ok_or(WalkError::Library)?;
            pending &= pending - 1;
            if code
                .source
                .as_ref()
                .is_some_and(|expected| !suffix.starts_with(expected))
                || frame.available & code.required_kinds != code.required_kinds
                || code.minimum_history > stack.last().map_or(0, |parent| parent.previous.len())
            {
                continue;
            }
            if code.reduction == ReductionStart::Child {
                frame.record(code.register, usize::MAX)?;
                frame.children |= code.children;
                continue;
            }
            let active = open(code, stack, state, frame.node, reductions, nested)?;
            registers |= !code.descendant_slots.is_empty();
            frame.children |= code.children;
            if code.children != 0 {
                frame.record(code.register, frame.live.len())?;
            }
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
    tokens: &mut StackDepth,
    demand: &mut [StackDepth],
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
                *demand.get_mut(index).ok_or(WalkError::Library)? += 1;
                *tokens += usize::from(program.enter.0.get(index).ok_or(WalkError::Library)?.token);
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
#[inline]
fn witness(
    edge: &Edge,
    hold: &mut Witnesses,
    node: SyntaxNode,
    bindings: &[Capture],
) -> Result<(), WalkError> {
    hold.count += 1;
    if edge.width == 0 {
        return Ok(());
    }
    match edge.seal {
        Seal::First if hold.first.is_some_and(|first| first <= node.id) => return Ok(()),
        Seal::Last if hold.last.is_some_and(|last| last >= node.id) => return Ok(()),
        Seal::First | Seal::Last => hold.slots.clear(),
        Seal::Count(_) | Seal::MoreThan(_) | Seal::Absent | Seal::Exists => {}
    }
    hold.first = Some(node.id);
    hold.last = Some(node.id);
    if matches!(edge.axis, Navigation::Field(_)) {
        let index = u32::try_from(hold.count - 1)
            .map_err(|_err| WalkError::Library)?
            .into();
        hold.slots
            .extend(bindings.iter().copied().map(|mut binding| {
                if binding.id == node.id {
                    binding.field_index = index;
                }
                binding
            }));
    } else {
        hold.slots.extend_from_slice(bindings);
    }
    Ok(())
}

/// A forwarded subscription requires the wrapper's exact outgoing role.
#[inline]
fn accepts(request: Subscription, node: SyntaxNode) -> Reachable {
    request
        .wrapper
        .is_none_or(|step| u32::from(u16::from(step.field)) == node.field)
}

/// One step from the requesting state.
#[inline]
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
        witness(edge, hold, node, bindings)?;
    }
    if matched.retention == Retention::Siblings {
        let start = parent.history.len();
        parent.history.extend_from_slice(bindings);
        parent.previous.push(MatchedSibling {
            state,
            node,
            bindings: start..parent.history.len(),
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
                witness(edge, hold, node, bindings)?;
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
                witness(edge, hold, node, bindings)?;
            }
        }
    }
    Ok(())
}

impl Enabled {
    /// Intersect the generation of incoming requests with file admission.
    #[inline]
    fn selected(
        &self,
        program: &AnchorProgram,
        word: &DispatchWord,
    ) -> Result<Selection, WalkError> {
        let &(generation, bits) = self.words.get(word.index).ok_or(WalkError::Library)?;
        Ok(word.bits
            & self.relevant.get(word.index).ok_or(WalkError::Library)?
            & if generation == self.generation {
                bits
            } else {
                *program
                    .independent
                    .0
                    .get(word.index)
                    .ok_or(WalkError::Library)?
            })
    }
}
/// One selection word.
type Selection = u64;
