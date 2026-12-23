//! Indexed transitions between open scopes.
use super::interface::TransitionsServicePort;
use crate::anchor_match::schema::{
    AnchorEntry, AnchorFrame, AnchorOpening, DispatchBits, Enabled, HistoryDecision, LeafEntry,
    LiveMatch, MatchedSibling, ScopePhase, Subscription, SubscriptionPath, Subscriptions,
    WaitingMatch, WitnessDelivery, WitnessPosition, Witnesses,
};
use crate::anchor_match::schema::{GuardVerdict, SubscriptionTarget};
use crate::pack_compile::schema::{
    AnchorProgram, Capture, Continuation, ContinuationId, DispatchWord, Edge, EdgeCounter,
    Forwarding, ReductionStart, Retention, RouteOwner, SourceFilter,
};
use instrumentation::Instruments;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_visit::schema::SiblingSignificance;
use ryo_language::walk::concepts::syntax_visit::schema::SyntaxDemand;
use ryo_language::walk::concepts::syntax_visit::schema::SyntaxNode;
use ryo_plan::pattern_plan::types::{Navigation, Seal};
/// Active stack position.
type StackDepth = usize;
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
            totals,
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
                for &(target, slot, receiver) in
                    branch.receivers.get(bucket).ok_or(WalkError::Library)?
                {
                    let code = program.code.get(target.0).ok_or(WalkError::Library)?;
                    let position = parent.position(code.register);
                    if receiver == RouteOwner::Child
                        && relevant.get(target.0 / 64).ok_or(WalkError::Library)?
                            & (1 << (target.0 % 64))
                            == 0
                    {
                        continue;
                    }
                    if receiver != RouteOwner::Child && position.is_err() {
                        continue;
                    }
                    let edge = code.edges.get(slot).ok_or(WalkError::Library)?;
                    if parent.available & code.required_kinds != code.required_kinds
                        || edge.axis != Navigation::Child
                            && !matches!(edge.axis, Navigation::Field(role) if node.field == u32::from(u16::from(role)))
                    {
                        continue;
                    }
                    let active = if code.reduction == ReductionStart::Child {
                        let index = match position {
                            Ok(index) if index != usize::MAX => index,
                            _ => {
                                let index = parent.witnessed.len();
                                parent.record(code.register, index)?;
                                totals.matches_opened += 1;
                                let active = open(code, &[], target, parent.node, reductions, &[])?;
                                parent.witnessed.push(active);
                                index
                            }
                        };
                        parent.witnessed.get_mut(index)
                    } else {
                        parent
                            .live
                            .get_mut(position.map_err(|_register| WalkError::Library)?)
                    }
                    .ok_or(WalkError::Library)?;
                    let hold = active.edges.get_mut(slot).ok_or(WalkError::Library)?;
                    witness(edge, hold, node, bindings)?;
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
        select(
            program,
            stack,
            node,
            SubscriptionTarget::Leaf,
            &arena.subscriptions,
            enabled,
            &mut sink.totals.routes_checked,
        )?;
        let index = usize::try_from(node.kind).map_err(|_e| WalkError::Library)?;
        let Some(branch) = program.enter.0.get(index) else {
            return Ok(());
        };
        let plain = if enabled.head != 0 {
            &branch.any
        } else {
            &branch.roots
        };
        for list in [
            plain.as_slice(),
            branch.exact.get(&node.tag).map_or(&[][..], Vec::as_slice),
        ] {
            for word in list {
                let mut bits = DispatchBits::try_from((&*enabled, program, word))?.0;
                while bits != 0 {
                    let bit =
                        usize::try_from(bits.trailing_zeros()).map_err(|_e| WalkError::Library)?;
                    bits &= bits - 1;
                    let state = ContinuationId(word.index * 64 + bit);
                    let code = program.code.get(state.0).ok_or(WalkError::Library)?;
                    if code.reduction == ReductionStart::Child
                        || code.required_kinds != 0
                        || HistoryDecision::from((stack, &code.history)) == HistoryDecision::Reject
                        || matches!(&code.source, SourceFilter::Exact(expected) if expected != bytes)
                    {
                        continue;
                    }
                    sink.totals.matches_opened += 1;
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
    fn enter(&self, mut entry: AnchorEntry<'_>) -> Result<(), WalkError> {
        if entry.path.len() == 1 {
            self.instruments
                .measure_leaf(module_path!().into(), || enter_node(&mut entry))
        } else {
            enter_node(&mut entry)
        }
    }
}

/// Dispatch a node, timing only the root when the recorder opts in.
#[inline]
fn enter_node(entry: &mut AnchorEntry<'_>) -> Result<(), WalkError> {
    let (frame, ancestors) = entry.path.split_last_mut().ok_or(WalkError::Library)?;
    let node = frame.node;
    let depth = ancestors.len();
    let index = usize::try_from(node.kind).map_err(|_err| WalkError::Library)?;
    select(
        entry.program,
        ancestors,
        node,
        SubscriptionTarget::Children(&mut frame.inherited),
        entry.subscriptions,
        entry.enabled,
        &mut entry.totals.routes_checked,
    )?;
    frame.generation = entry.enabled.generation;
    frame.head = entry.enabled.head;
    frame.children = frame.inherited.iter().fold(0, |mask, sub| mask | sub.kinds);
    let mut registers = false;
    if let Some(branch) = entry.program.enter.0.get(index) {
        for &(required, mask, tokens) in entry
            .enabled
            .demands
            .get(index)
            .map_or(&[][..], Vec::as_slice)
        {
            if frame.available & required == required {
                frame.children |= mask;
                frame.tokens |= tokens;
            }
        }
        let plain = if entry.enabled.head != 0 {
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
                    totals: entry.totals,
                    nested: entry.nested,
                    suffix: entry.suffix,
                },
            )? == SyntaxDemand::Resolve;
        }
    }
    std::mem::swap(&mut frame.words, &mut entry.enabled.words);
    if let Some(starts) = entry.subscriptions.scopes.get(index) {
        for &(target, state) in starts {
            if entry
                .program
                .enter
                .0
                .get(target)
                .ok_or(WalkError::Library)?
                .token
                == SyntaxDemand::Resolve
            {
                entry.subscriptions.lexical |= 1 << (target % 64);
            }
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
        subscribe(entry.program, frame, depth, entry.subscriptions)?;
    }
    Ok(())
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
    let (generation, word, next) = enabled.words.get_mut(index).ok_or(WalkError::Library)?;
    if *generation != enabled.generation {
        *generation = enabled.generation;
        *word = *program.independent.0.get(index).ok_or(WalkError::Library)?;
        *next = std::mem::replace(&mut enabled.head, index + 1);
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
    mut inherited: SubscriptionTarget<'_>,
    subscriptions: &Subscriptions,
    enabled: &mut Enabled,
    routes_checked: &mut Selection,
) -> Result<(), WalkError> {
    enabled.head = 0;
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
            *routes_checked += 1;
            if path.axis != Navigation::Child
                && !matches!(path.axis,Navigation::Field(field) if u32::from(u16::from(field))==node.field)
            {
                continue;
            }
            let position = match path.owner {
                RouteOwner::Child => None,
                RouteOwner::Register(id) => {
                    let Ok(position) = parent.position(id) else {
                        continue;
                    };
                    Some(position)
                }
            };
            enable(program, enabled, path.target)?;
            if let SubscriptionTarget::Children(output) = &mut inherited
                && let Forwarding::Repeat(edge, step) = path.wrapper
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
                    wrapper: SubscriptionPath::Wrapped(step),
                });
            }
        }
    }
    if !parent.pending.is_empty() {
        following(program, parent, stack.len(), node, enabled)?;
    }
    let forwards = |request: Subscription| match request.wrapper {
        SubscriptionPath::Descendant => true,
        SubscriptionPath::Wrapped(step) => u32::from(u16::from(step.kind)) == node.kind,
    };
    for &path in &parent.inherited {
        if path.kinds & kind != 0 && accepts(path, node) == GuardVerdict::Admit {
            enable(program, enabled, path.state)?;
            if let SubscriptionTarget::Children(output) = &mut inherited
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
        hold.phase = ScopePhase::Local;
        hold.selected = WitnessPosition::Empty;
        if let EdgeCounter::Slot(slot) = edge.counter {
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
                            && previous.node.significance == SiblingSignificance::Significant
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
    AnchorOpening {
        nested,
        suffix,
        totals,
    }: AnchorOpening<'_>,
) -> Result<SyntaxDemand, WalkError> {
    let mut registers = false;
    for word in branch {
        let mut pending = DispatchBits::try_from((enabled, program, word))?.0;
        while pending != 0 {
            let Ok(bit) = usize::try_from(pending.trailing_zeros()) else {
                return Err(WalkError::Library);
            };
            let state = ContinuationId(word.index * 64 + bit);
            let code = program.code.get(state.0).ok_or(WalkError::Library)?;
            pending &= pending - 1;
            if matches!(&code.source, SourceFilter::Exact(expected) if !suffix.starts_with(expected))
                || frame.available & code.required_kinds != code.required_kinds
                || HistoryDecision::from((stack, &code.history)) == HistoryDecision::Reject
            {
                continue;
            }
            frame.tokens |= code.tokens;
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
            totals.matches_opened += 1;
        }
    }
    Ok(if registers {
        SyntaxDemand::Resolve
    } else {
        SyntaxDemand::Skip
    })
}

/// Install descendant subscriptions once, then remove them in reverse scope order.
fn subscribe(
    program: &AnchorProgram,
    frame: &AnchorFrame,
    depth: StackDepth,
    subscriptions: &mut Subscriptions,
) -> Result<(), WalkError> {
    let Subscriptions {
        lexical,
        demand,
        descendants,
        registered,
        ..
    } = subscriptions;
    for (active, live) in frame.live.iter().enumerate() {
        let code = program.code.get(live.state.0).ok_or(WalkError::Library)?;
        for &edge in &code.descendant_slots {
            let path = code.edges.get(edge).ok_or(WalkError::Library)?;
            let target = program.code.get(path.target.0).ok_or(WalkError::Library)?;
            for &kind in &target.kinds {
                let index = usize::try_from(kind).map_err(|_err| WalkError::Library)?;
                *demand.get_mut(index).ok_or(WalkError::Library)? += 1;
                if program.enter.0.get(index).ok_or(WalkError::Library)?.token
                    == SyntaxDemand::Resolve
                {
                    *lexical |= 1 << (index % 64);
                }
                registered.push(index);
                descendants
                    .get_mut(index)
                    .ok_or(WalkError::Library)?
                    .push(Subscription {
                        depth,
                        active,
                        edge,
                        kinds: path.kinds,
                        state: path.target,
                        wrapper: SubscriptionPath::Descendant,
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
        Seal::First if matches!(hold.selected, WitnessPosition::Selected(id) if id <= node.id) => {
            return Ok(());
        }
        Seal::Last if matches!(hold.selected, WitnessPosition::Selected(id) if id >= node.id) => {
            return Ok(());
        }
        Seal::First | Seal::Last => hold.slots.clear(),
        Seal::Count(_) | Seal::MoreThan(_) | Seal::Absent | Seal::Exists => {}
    }
    hold.selected = WitnessPosition::Selected(node.id);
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
fn accepts(request: Subscription, node: SyntaxNode) -> GuardVerdict {
    match request.wrapper {
        SubscriptionPath::Wrapped(step) if u32::from(u16::from(step.field)) != node.field => {
            GuardVerdict::Reject
        }
        SubscriptionPath::Descendant | SubscriptionPath::Wrapped(_) => GuardVerdict::Admit,
    }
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
        if request.state != state || accepts(*request, node) == GuardVerdict::Reject {
            continue;
        }
        if matches!(request.wrapper, SubscriptionPath::Descendant)
            && request.depth < ancestors.len()
        {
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
            if hold.phase == ScopePhase::Local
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

/// One selection word.
type Selection = u64;

impl AnchorFrame {
    /// Only entries stamped by this opening event can receive a witness.
    #[inline]
    fn position(&self, register: StackDepth) -> Result<StackDepth, StackDepth> {
        let &(generation, index) = self.positions.get(register).ok_or(register)?;
        (generation == self.generation && generation != 0)
            .then_some(index)
            .ok_or(register)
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
