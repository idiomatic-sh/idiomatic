//! Specialize the pattern matrix by kind, tag and spelling. Equal residual
//! subproblems share a continuation with multi-output terminals.
use super::interface::PackCompileServicePort;
use super::schema::{
    AnchorProgram, CandidateFlow, CatalogRead, Continuation, ContinuationId, DispatchWord, Edge,
    Guard, ReductionStart, Retention, RuleBitset, ScheduleError, TagSwitch,
};
use instrumentation::Instruments;
use regex::bytes::Regex;
use rustc_hash::FxHashMap;
use ryo_language::{KindBits, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgePath, EmissionPolicy, MatchElement, MatchPlan, MatchProperty,
    MatchValue, Navigation, Seal, Series, StructuralMatch, StructuralTest,
};

/// Index a compiled state in the dense switch.
fn insert(bits: &mut RuleBitset, state: ContinuationId) -> Result<(), ScheduleError> {
    let index = state.0 / 64;
    bits.0.resize(bits.0.len().max(index + 1), 0);
    *bits.0.get_mut(index).ok_or(ScheduleError::InvalidPath)? |= 1_u64 << (state.0 % 64);
    Ok(())
}

/// States are interned in ascending order. Retain only nonzero words.
fn dispatch(branch: &mut Vec<DispatchWord>, state: ContinuationId) {
    let index = state.0 / 64;
    let bits = 1_u64 << (state.0 % 64);
    if let Some(last) = branch.last_mut()
        && last.index == index
    {
        last.bits |= bits;
    } else {
        branch.push(DispatchWord { index, bits });
    }
}

/// Compiler measurements.
pub(super) struct PackCompileService<I> {
    /// Caller-selected profiler.
    instruments: I,
}

/// Schedule the nested dependencies before assigning the parent state.
fn dependencies<'a>(
    shape: &'a StructuralMatch,
    program: &mut AnchorProgram,
    seen: &mut FxHashMap<&'a StructuralMatch, ContinuationId>,
) -> Result<Vec<Edge>, ScheduleError> {
    let mut edges = Vec::with_capacity(shape.edges.len());
    for edge in &shape.edges {
        let mut stops = Vec::new();
        let through = match &edge.through {
            EdgePath::Outside(kinds) => {
                if edge.navigation != Navigation::Descendant {
                    return Err(ScheduleError::InvalidPath);
                }
                stops.extend(kinds.iter().map(|kind| u32::from(u16::from(*kind))));
                None
            }
            EdgePath::Direct => None,
            EdgePath::Through(step) => Some(*step),
        };
        if through.is_some() && !matches!(edge.navigation, Navigation::Field(_) | Navigation::Child)
        {
            return Err(ScheduleError::InvalidPath);
        }
        let target = intern(&edge.target, program, seen)?;
        let child = program
            .code
            .get_mut(target.0)
            .ok_or(ScheduleError::InvalidPath)?;
        match edge.navigation {
            Navigation::Ancestor | Navigation::Parent | Navigation::Nearest => {
                child.independent = true;
            }
            Navigation::After | Navigation::Prev | Navigation::Prior | Navigation::Leading => {
                child.retention = Retention::Siblings;
            }
            Navigation::Before
            | Navigation::Next
            | Navigation::Field(_)
            | Navigation::Child
            | Navigation::Descendant => {
                if child.retention == Retention::Terminal {
                    child.retention = Retention::Scope;
                }
            }
        }
        let width = child.width;
        if child.delayed {
            return Err(ScheduleError::OpenAncestor);
        }
        let mut kinds = child
            .kinds
            .iter()
            .fold(0_u64, |mask, kind| mask | (1_u64 << (kind % 64)));
        if let Some(step) = through {
            kinds |= 1_u64 << (u16::from(step.kind) % 64);
        }
        edges.push(Edge {
            stops,
            kinds,
            target,
            width,
            axis: edge.navigation,
            through,
            seal: edge.seal,
        });
    }
    Ok(edges)
}

/// Number of completed siblings in the current scope.
type HistoryLength = usize;
/// Kind masks paired with the states that consume those kinds.
type PeerChain = Vec<(u64, ContinuationId)>;

/// A single prior match can satisfy several edges. Each individual count
/// must still fit in the retained history before this state can start.
fn minimum_history(edges: &[Edge]) -> HistoryLength {
    edges
        .iter()
        .filter(|edge| {
            matches!(
                edge.axis,
                Navigation::After | Navigation::Prev | Navigation::Prior | Navigation::Leading
            )
        })
        .map(|edge| match edge.seal {
            Seal::Exists | Seal::First | Seal::Last => 1,
            Seal::MoreThan(bound) => usize::from(bound).saturating_add(1),
            Seal::Count(bound) => usize::from(bound),
            Seal::Absent => 0,
        })
        .fold(0, HistoryLength::max)
}

/// Intern a pattern after all child dependencies. State identity is structural.
fn intern<'a>(
    shape: &'a StructuralMatch,
    program: &mut AnchorProgram,
    seen: &mut FxHashMap<&'a StructuralMatch, ContinuationId>,
) -> Result<ContinuationId, ScheduleError> {
    if let Some(state) = seen.get(shape) {
        return Ok(*state);
    }
    let edges = dependencies(shape, program, seen)?;
    let state = ContinuationId(program.code.len());
    let mut tag = None;
    let mut bytes = None;
    let mut line = None;
    let mut line_head = false;
    let mut required = Vec::new();
    let mut forbidden = Vec::new();
    let mut projection = None;
    let expression = |word| Regex::new(word).map_err(|_error| ScheduleError::InvalidExpression);
    for test in &shape.tests {
        match test {
            StructuralTest::Matches(word) => required.push(expression(word.as_ref())?),
            StructuralTest::Excludes(word) => forbidden.push(expression(word.as_ref())?),
            StructuralTest::Capture(word) => {
                let pattern = expression(word.as_ref())?;
                if pattern.captures_len() != 2
                    || pattern.static_captures_len() != Some(2)
                    || projection.is_some()
                {
                    return Err(ScheduleError::InvalidExpression);
                }
                projection = Some(pattern);
            }
            StructuralTest::Tag(kinds) if tag.is_none() => tag = Some(kinds),
            StructuralTest::Source(word) if bytes.is_none() => {
                bytes = Some(word.as_ref().as_bytes());
            }
            StructuralTest::LineHead => line_head = true,
            StructuralTest::Line(number) if line.is_none() => line = Some(*number),
            StructuralTest::Tag(_) | StructuralTest::Source(_) | StructuralTest::Line(_) => {
                return Err(ScheduleError::ConflictingTests);
            }
        }
    }
    install(program, shape, state, tag.map(Vec::as_slice))?;
    program.leaves |= shape.element != MatchElement::Node;
    program.lines |= line.is_some();
    let width = edges.iter().map(|edge| edge.width).sum::<usize>()
        + usize::from(shape.capture != CaptureMode::Local);
    program.reduction_width = program.reduction_width.max(edges.len());
    program.code.push(Continuation {
        kinds: shape
            .kinds
            .iter()
            .map(|kind| u32::from(u16::from(*kind)))
            .collect(),
        required_kinds: mandatory_kinds(&edges),
        reduction: if requires_child(&edges) {
            ReductionStart::Child
        } else {
            ReductionStart::Entry
        },
        minimum_history: minimum_history(&edges),
        delayed: edges.iter().any(|edge| {
            matches!(
                edge.axis,
                Navigation::Parent
                    | Navigation::Nearest
                    | Navigation::Ancestor
                    | Navigation::Before
                    | Navigation::Next
            )
        }),
        required,
        forbidden,
        projection,
        source: bytes.map(<[u8]>::to_vec),
        independent: false,
        retention: Retention::Terminal,
        width,
        children: edges
            .iter()
            .filter(|edge| matches!(edge.axis, Navigation::Child | Navigation::Field(_)))
            .fold(0, |mask, edge| mask | edge.kinds),
        descendant_slots: edges
            .iter()
            .enumerate()
            .filter_map(|(slot, edge)| (edge.axis == Navigation::Descendant).then_some(slot))
            .collect(),
        edges,
        bind: shape.capture,
        line,
        line_head,
        peers: Vec::new(),
        emit: RuleBitset::default(),
    });
    let _previous = seen.insert(shape, state);
    Ok(state)
}

impl<I: Instruments> PackCompileServicePort for PackCompileService<I> {
    fn compile(&self, plans: &[MatchPlan]) -> Result<AnchorProgram, ScheduleError> {
        let _span = self.instruments.span(module_path!().into());
        let mut seen = FxHashMap::default();
        let mut program = AnchorProgram::default();
        for (rule, plan) in plans.iter().enumerate().flat_map(|(rule, plan)| {
            std::iter::once(&plan.first)
                .chain(&plan.alternatives)
                .map(move |branch| (rule, branch))
        }) {
            let index = program.flows.len();
            let root = intern(&plan.root, &mut program, &mut seen)?;
            let terminal = program
                .code
                .get_mut(root.0)
                .ok_or(ScheduleError::InvalidPath)?;
            terminal.independent = true;
            let word = index / 64;
            terminal.emit.0.resize(word + 1, 0);
            let bits = terminal
                .emit
                .0
                .get_mut(word)
                .ok_or(ScheduleError::InvalidPath)?;
            *bits |= 1_u64 << (index % 64);
            let mut conditions = Vec::new();
            for condition in &plan.conditions {
                let pattern = if matches!(
                    condition.comparison,
                    Comparison::Matches | Comparison::Excludes
                ) {
                    let MatchValue::Bytes(pattern_text) = &condition.right else {
                        return Err(ScheduleError::InvalidExpression);
                    };
                    Some(
                        Regex::new(pattern_text.as_ref())
                            .map_err(|_error| ScheduleError::InvalidExpression)?,
                    )
                } else {
                    None
                };
                let mut reads = Vec::new();
                demands(&condition.left, &mut reads);
                demands(&condition.right, &mut reads);
                conditions.push(Guard {
                    reads,
                    condition: condition.clone(),
                    pattern,
                });
            }
            let expands = |guard: &Guard| {
                guard
                    .reads
                    .iter()
                    .any(|read| read.property == SyntaxProperty::DecorationItem)
            };
            let collection = conditions.iter().any(expands);
            let aggregate = conditions.iter().any(|guard| {
                matches!(
                    guard.condition.left,
                    MatchValue::Maximum(_) | MatchValue::SameSet(..)
                )
            });
            conditions.sort_by_key(|guard| !expands(guard));
            let (early, conditions) = conditions.into_iter().partition(|guard| {
                !collection
                    && guard.reads.is_empty()
                    && !matches!(
                        guard.condition.left,
                        MatchValue::Maximum(_) | MatchValue::SameSet(..)
                    )
            });
            program.flows.push(CandidateFlow {
                early,
                collection,
                aggregate,
                rule,
                extent: plan.extent,
                conditions,
                suppression: match &plan.suppression {
                    EmissionPolicy::Unconditional => None,
                    EmissionPolicy::Suppress(request) => Some(request.clone()),
                },
            });
        }
        schedule(&mut program)?;
        Ok(program)
    }
}
impl<I> PackCompileService<I>
where
    I: Instruments,
{
    /// Bind the compilation recorder.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

/// A positive parent edge starts only on direct children of a live owner.
fn required_parent(state: &Continuation) -> Option<ContinuationId> {
    state
        .edges
        .iter()
        .find(|edge| {
            edge.axis == Navigation::Parent
                && matches!(
                    edge.seal,
                    Seal::Exists | Seal::First | Seal::Last | Seal::MoreThan(_)
                )
        })
        .map(|edge| edge.target)
}

/// Install direct root and preceding-sibling demand in the parent switch.
fn schedule_parents(
    code: &mut [Continuation],
    previous: &[PeerChain],
) -> Result<(), ScheduleError> {
    for (index, chain) in previous.iter().enumerate() {
        let state = code.get(index).ok_or(ScheduleError::InvalidPath)?;
        if state.independent
            && let Some(parent) = required_parent(state)
        {
            let mask = state
                .kinds
                .iter()
                .fold(0_u64, |bits, kind| bits | (1_u64 << (kind % 64)));
            let owner = code.get_mut(parent.0).ok_or(ScheduleError::InvalidPath)?;
            for peer in chain.iter().copied().chain([(mask, ContinuationId(index))]) {
                if !owner.peers.contains(&peer) {
                    owner.children |= peer.0;
                    owner.peers.push(peer);
                }
            }
        }
    }
    Ok(())
}

/// Backward demand propagates along sibling chains. Place it on the
/// consuming parent for direct edges, or in the enclosing descendant scope.
fn schedule_siblings(program: &mut AnchorProgram) -> Result<(), ScheduleError> {
    let mut previous: Vec<PeerChain> = Vec::new();
    for state in &mut program.code {
        let mut needed = Vec::new();
        for edge in &state.edges {
            let chain = previous
                .get(edge.target.0)
                .ok_or(ScheduleError::InvalidPath)?;
            match edge.axis {
                Navigation::After | Navigation::Prev | Navigation::Prior | Navigation::Leading => {
                    needed.push((edge.kinds, edge.target));
                    needed.extend_from_slice(chain);
                }
                Navigation::Before | Navigation::Next => {
                    // A following sibling's own preceding dependencies can
                    // precede this node. Only the target waits for its opener.
                    needed.extend_from_slice(chain);
                }
                Navigation::Field(_)
                | Navigation::Child
                | Navigation::Descendant
                | Navigation::Nearest
                | Navigation::Parent
                | Navigation::Ancestor => {}
            }
            if matches!(edge.axis, Navigation::Child | Navigation::Field(_))
                && edge.through.is_none()
            {
                for &peer in chain {
                    if !state.peers.contains(&peer) {
                        state.peers.push(peer);
                        state.children |= peer.0;
                    }
                }
            }
        }
        previous.push(needed);
    }
    schedule_parents(&mut program.code, &previous)?;
    for (index, state) in program.code.iter().enumerate() {
        let mut schedule = |id: ContinuationId,
                            scope: Option<&Continuation>,
                            root: Option<ContinuationId>|
         -> Result<(), ScheduleError> {
            let siblings = previous.get(id.0).ok_or(ScheduleError::InvalidPath)?;
            for target in siblings.iter().map(|pair| pair.1).chain(root) {
                let kinds = &program
                    .code
                    .get(target.0)
                    .ok_or(ScheduleError::InvalidPath)?
                    .kinds;
                if let Some(outer) = scope {
                    for &parent in &outer.kinds {
                        let owner =
                            usize::try_from(parent).map_err(|_err| ScheduleError::InvalidPath)?;
                        let starts = program
                            .scopes
                            .get_mut(owner)
                            .ok_or(ScheduleError::InvalidPath)?;
                        for &kind in kinds {
                            starts.push((
                                usize::try_from(kind).map_err(|_err| ScheduleError::InvalidPath)?,
                                target,
                            ));
                        }
                    }
                } else {
                    insert(&mut program.independent, target)?;
                    for &kind in kinds {
                        let child =
                            usize::try_from(kind).map_err(|_err| ScheduleError::InvalidPath)?;
                        *program
                            .starts
                            .get_mut(child)
                            .ok_or(ScheduleError::InvalidPath)? = 1;
                    }
                }
            }
            Ok(())
        };
        if state.independent && required_parent(state).is_none() {
            let outer = state
                .edges
                .iter()
                .find(|edge| {
                    matches!(
                        edge.axis,
                        Navigation::Ancestor | Navigation::Parent | Navigation::Nearest
                    ) && matches!(
                        edge.seal,
                        Seal::Exists | Seal::First | Seal::Last | Seal::MoreThan(_)
                    )
                })
                .and_then(|edge| program.code.get(edge.target.0));
            schedule(ContinuationId(index), outer, Some(ContinuationId(index)))?;
        }
        for edge in &state.edges {
            if edge.axis == Navigation::Descendant || edge.through.is_some() {
                schedule(edge.target, Some(state), None)?;
            }
        }
    }
    Ok(())
}

/// Schedule provider reads at the first comparison that needs them.
fn demands(value: &MatchValue, reads: &mut Vec<CatalogRead>) {
    match value {
        MatchValue::Read(slot, MatchProperty::Fact(property)) => {
            let read = CatalogRead {
                slot: *slot,
                property: *property,
            };
            if !reads.contains(&read) {
                reads.push(read);
            }
        }
        MatchValue::BitLength(left, right)
        | MatchValue::Add(left, right)
        | MatchValue::Subtract(left, right) => {
            demands(left, reads);
            demands(right, reads);
        }
        MatchValue::StripSuffix(value, _) | MatchValue::StripPrefix(value, _) => {
            demands(value, reads);
        }
        MatchValue::Maximum(series) => column_demands(series, reads),
        MatchValue::SameSet(..)
        | MatchValue::Between(..)
        | MatchValue::Read(..)
        | MatchValue::Bytes(_)
        | MatchValue::Number(_) => {}
    }
}

/// Aggregate and scalar reads share the immutable owner of an expanded item.
fn column_demands(input: &Series, reads: &mut Vec<CatalogRead>) {
    match input {
        Series::Column(slot, field) => {
            demands(&MatchValue::Read(*slot, MatchProperty::Fact(*field)), reads);
        }
        Series::Difference(left, right) | Series::PriorMax(left, right) => {
            column_demands(left, reads);
            column_demands(right, reads);
        }
        Series::Start(_) => {}
    }
}

/// Schedule independent roots and sibling demand after all interning.
fn schedule(program: &mut AnchorProgram) -> Result<(), ScheduleError> {
    program
        .independent
        .0
        .resize(program.code.len().div_ceil(64), 0);
    for wrapper in program
        .code
        .iter()
        .flat_map(|state| &state.edges)
        .filter_map(|edge| edge.through)
    {
        let index = usize::from(u16::from(wrapper.kind));
        if index >= program.enter.0.len() {
            program.enter.0.resize_with(index + 1, TagSwitch::default);
        }
    }
    program.starts.resize(program.enter.0.len(), 0);
    program.scopes.resize_with(program.enter.0.len(), Vec::new);
    schedule_siblings(program)?;
    schedule_children(program)?;
    for branch in &mut program.enter.0 {
        branch.any.retain(|word| word.bits != 0);
        for word in &branch.any {
            let bits = word.bits
                & program
                    .independent
                    .0
                    .get(word.index)
                    .ok_or(ScheduleError::InvalidPath)?;
            if bits != 0 {
                branch.roots.push(DispatchWord {
                    index: word.index,
                    bits,
                });
            }
        }
    }

    for targets in &mut program.scopes {
        targets.sort_unstable_by_key(|(kind, state)| (*kind, state.0));
        targets.dedup();
    }
    for state in &program.code {
        for stop in state.edges.iter().flat_map(|edge| &edge.stops) {
            let index = usize::try_from(*stop).map_err(|_e| ScheduleError::InvalidPath)?;
            if index >= program.starts.len() {
                program.starts.resize(index + 1, 0);
            }
            *program
                .starts
                .get_mut(index)
                .ok_or(ScheduleError::InvalidPath)? = 1;
        }
    }
    Ok(())
}

/// Index direct child requirements and the fields needed by their parents.
fn schedule_children(program: &mut AnchorProgram) -> Result<(), ScheduleError> {
    let size = program.enter.0.len();
    program.fields.resize(size, false);
    program.lookahead.resize(size, false);
    program.children.resize_with(size, || vec![false; size]);
    for branch in &mut program.enter.0 {
        branch.minimum_history = usize::MAX;
    }
    for (id, state) in program.code.iter().enumerate() {
        let triggered = deferrable(program, state, id);
        for &parent in &state.kinds {
            let index = usize::try_from(parent).map_err(|_e| ScheduleError::InvalidPath)?;
            let branch = program
                .enter
                .0
                .get_mut(index)
                .ok_or(ScheduleError::InvalidPath)?;
            branch.minimum_history = branch.minimum_history.min(state.minimum_history);
            let lazy = triggered && defer(branch, ContinuationId(id), state);
            if state.required_kinds != 0 {
                *program
                    .lookahead
                    .get_mut(index)
                    .ok_or(ScheduleError::InvalidPath)? = true;
            }
            if lazy && branch.triggered.is_empty() {
                branch.triggered.resize_with(size, Vec::new);
            }
            let mut observe = |child: ProgramIndex, axis, target| -> Result<(), ScheduleError> {
                if lazy {
                    let group = branch
                        .triggered
                        .get_mut(child)
                        .ok_or(ScheduleError::InvalidPath)?;
                    if !group.contains(&(axis, target)) {
                        group.push((axis, target));
                    }
                }
                Ok(())
            };
            let row = program
                .children
                .get_mut(index)
                .ok_or(ScheduleError::InvalidPath)?;
            for (slot, edge) in state.edges.iter().enumerate() {
                if matches!(edge.axis, Navigation::Field(_)) {
                    *program
                        .fields
                        .get_mut(index)
                        .ok_or(ScheduleError::InvalidPath)? = true;
                }
                if matches!(edge.axis, Navigation::Child | Navigation::Field(_)) {
                    if lazy {
                        branch
                            .receivers
                            .entry(edge.target.0)
                            .or_default()
                            .push((ContinuationId(id), slot));
                    }
                    let target = program
                        .code
                        .get(edge.target.0)
                        .ok_or(ScheduleError::InvalidPath)?;
                    for &kind in &target.kinds {
                        let child =
                            usize::try_from(kind).map_err(|_e| ScheduleError::InvalidPath)?;
                        *row.get_mut(child).ok_or(ScheduleError::InvalidPath)? = true;
                        observe(child, edge.axis, edge.target)?;
                    }
                }
                if let Some(wrapper) = edge.through {
                    *program
                        .fields
                        .get_mut(usize::from(u16::from(wrapper.kind)))
                        .ok_or(ScheduleError::InvalidPath)? = true;
                    *row.get_mut(usize::from(u16::from(wrapper.kind)))
                        .ok_or(ScheduleError::InvalidPath)? = true;
                }
            }
            for &(_, peer) in &state.peers {
                for &kind in &program
                    .code
                    .get(peer.0)
                    .ok_or(ScheduleError::InvalidPath)?
                    .kinds
                {
                    let child = usize::try_from(kind).map_err(|_e| ScheduleError::InvalidPath)?;
                    *row.get_mut(child).ok_or(ScheduleError::InvalidPath)? = true;
                    observe(child, Navigation::Child, peer)?;
                }
            }
        }
    }
    Ok(())
}

/// Direct-child interest.
type ChildMask = u64;
/// The arm moved out of the root switch.
type Deferred = bool;

/// Index of a kind or state in the compiled program.
type ProgramIndex = usize;

/// Delay only reductions guaranteed to need a direct witness.
fn deferrable(program: &AnchorProgram, state: &Continuation, id: ProgramIndex) -> Deferred {
    // A required direct edge cannot succeed on an empty child stream.
    // Sibling and descendant listeners must already exist at entry.
    program
        .independent
        .0
        .get(id / 64)
        .is_some_and(|word| word & (1 << (id % 64)) != 0)
        && state.retention == Retention::Terminal
        && state.reduction == ReductionStart::Child
}

/// A multi-kind edge can imply a single bit only when all choices share it.
fn mandatory_kinds(edges: &[Edge]) -> ChildMask {
    edges
        .iter()
        .filter(|edge| {
            edge.kinds.is_power_of_two()
                && matches!(edge.axis, Navigation::Child | Navigation::Field(_))
                && matches!(
                    edge.seal,
                    Seal::Exists | Seal::First | Seal::Last | Seal::MoreThan(_)
                )
        })
        .fold(0, |bits, edge| bits | edge.kinds)
}

/// All relevant evidence can be acquired starting at the first matching child.
fn requires_child(edges: &[Edge]) -> Deferred {
    edges.iter().all(|edge| {
        edge.through.is_none()
            && matches!(
                edge.axis,
                Navigation::Child
                    | Navigation::Field(_)
                    | Navigation::Parent
                    | Navigation::Ancestor
                    | Navigation::Nearest
            )
    }) && edges.iter().any(|edge| {
        matches!(edge.axis, Navigation::Child | Navigation::Field(_))
            && matches!(
                edge.seal,
                Seal::Exists | Seal::First | Seal::Last | Seal::MoreThan(_)
            )
    })
}
/// Only untagged arms may enter at their first direct child.
fn defer(branch: &mut TagSwitch, id: ContinuationId, state: &Continuation) -> Deferred {
    let bit = 1_u64 << (id.0 % 64);
    let Some(word) = branch
        .any
        .iter_mut()
        .find(|word| word.index == id.0 / 64 && word.bits & bit != 0)
    else {
        return false;
    };
    word.bits &= !bit;
    if let Some((_, mask)) = branch
        .demands
        .iter_mut()
        .find(|(required, _)| *required == state.required_kinds)
    {
        *mask |= state.children;
    } else {
        branch.demands.push((state.required_kinds, state.children));
    }
    branch.triggers |= state.children;
    true
}

/// Install one state in each selected kind and operator bucket.
fn install(
    program: &mut AnchorProgram,
    shape: &StructuralMatch,
    state: ContinuationId,
    tag: Option<&[KindBits]>,
) -> Result<(), ScheduleError> {
    for kind in &shape.kinds {
        let index = usize::from(u16::from(*kind));
        let arms = &mut program.enter.0;
        if index >= arms.len() {
            arms.resize_with(index + 1, TagSwitch::default);
        }
        let choices = arms.get_mut(index).ok_or(ScheduleError::InvalidPath)?;
        if let Some(kinds) = tag {
            for operator in kinds {
                dispatch(
                    choices.exact.entry(u16::from(*operator)).or_default(),
                    state,
                );
            }
        } else {
            dispatch(&mut choices.any, state);
        }
    }
    Ok(())
}
