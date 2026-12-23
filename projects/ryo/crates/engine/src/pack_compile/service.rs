//! Specialize the pattern matrix by kind, tag and spelling. Equal residual
//! subproblems share a continuation with multi-output terminals.
use super::concepts::flow_compile::interface::FlowCompileServicePort;
use super::interface::PackCompileServicePort;
use super::schema::{
    AnchorProgram, Continuation, ContinuationId, DispatchWord, Edge, ReductionStart, Retention,
    RuleBitset, ScheduleError, SiblingHistory, SpellingBucket, Subtree, TagSwitch, TokenRoutes,
};
use aho_corasick::dfa::DFA;
use instrumentation::Instruments;
use regex::bytes::Regex;
use rustc_hash::FxHashMap;
use ryo_language::GrammarClosure;
use ryo_language::{KindBits, TokenDemand};
use ryo_plan::pattern_plan::types::{
    CaptureMode, EdgePath, MatchElement, MatchPlan, Navigation, Seal, StructuralMatch,
    StructuralTest,
};

use std::ops::BitOrAssign;

impl BitOrAssign for TokenRoutes {
    fn bitor_assign(&mut self, rhs: Self) {
        self.kinds |= rhs.kinds;
        self.spellings |= rhs.spellings;
    }
}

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
pub(super) struct PackCompileService<F, I> {
    /// Candidate operations for the selected grammar.
    flows: F,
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
        let counter = (matches!(edge.navigation, Navigation::After | Navigation::Descendant)
            && stops.is_empty()
            && edge.target.tests.is_empty()
            && child.edges.is_empty()
            && child.width == 0)
            .then(|| {
                let key = (edge.navigation, target);
                if let Some(slot) = program.counters.iter().position(|used| *used == key) {
                    slot
                } else {
                    program.counters.push(key);
                    program.counters.len() - 1
                }
            });
        match edge.navigation {
            Navigation::After | Navigation::Descendant if counter.is_some() => {}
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
            counter,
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

/// Kind masks paired with the states that consume those kinds.
type PeerChain = Vec<(u64, ContinuationId)>;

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
    if edges.iter().any(|edge| edge.target.0 >= program.code.len()) {
        return Err(ScheduleError::InvalidPath);
    }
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
        lexical: token_demand(shape, &edges),
        register: 0,
        required_kinds: mandatory_kinds(&edges),
        reduction: if requires_child(&edges) {
            ReductionStart::Child
        } else {
            ReductionStart::Entry
        },
        history: SiblingHistory::from(edges.as_slice()),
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
        tokens: TokenRoutes::default(),
        children: edges
            .iter()
            .filter(|edge| matches!(edge.axis, Navigation::Child | Navigation::Field(_)))
            .fold(0, |mask, edge| mask | edge.kinds),
        descendant_slots: edges
            .iter()
            .enumerate()
            .filter_map(|(slot, edge)| {
                (edge.axis == Navigation::Descendant && edge.counter.is_none()).then_some(slot)
            })
            .collect(),
        edges,
        bind: shape.capture,
        line,
        line_head,
        peers: Vec::new(),
        emit: Vec::new(),
    });
    let _previous = seen.insert(shape, state);
    Ok(state)
}

impl<F: FlowCompileServicePort, I: Instruments> PackCompileServicePort
    for PackCompileService<F, I>
{
    fn compile(
        &self,
        grammar: &[GrammarClosure],
        plans: &[MatchPlan],
    ) -> Result<AnchorProgram, ScheduleError> {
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
            dispatch(&mut terminal.emit, ContinuationId(index));
            self.flows.compile_flow(&mut program, rule, plan)?;
        }
        if !program.literals.is_empty() {
            program.search = Some(
                DFA::new(std::mem::take(&mut program.literals))
                    .map_err(|_error| ScheduleError::InvalidExpression)?,
            );
        }
        for (id, code) in program.code.iter().enumerate() {
            if code.lexical == TokenDemand::WithTokens {
                insert(&mut program.lexical, ContinuationId(id))?;
            }
        }
        schedule(&mut program)?;
        fold_grammar(&mut program, grammar)?;
        program.dependencies = dependencies_by_flow(&program)?;
        self.flows.schedule(&mut program)?;
        Ok(program)
    }
}
impl<F: FlowCompileServicePort, I> PackCompileService<F, I>
where
    I: Instruments,
{
    /// Bind the compilation recorder.
    pub(super) const fn new(flows: F, instruments: I) -> Self {
        Self { flows, instruments }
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
            if edge.counter.is_some() && edge.axis == Navigation::Descendant {
                continue;
            }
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
    schedule_scopes(program, &previous)
}

/// Index independent and dynamically scoped roots by incoming kind.
fn schedule_scopes(
    program: &mut AnchorProgram,
    previous: &[PeerChain],
) -> Result<(), ScheduleError> {
    for (index, state) in program.code.iter().enumerate() {
        let mut schedule = |id: ContinuationId,
                            scope: Option<&Continuation>,
                            root: Option<ContinuationId>|
         -> Result<(), ScheduleError> {
            let siblings = previous.get(id.0).ok_or(ScheduleError::InvalidPath)?;
            for target in siblings.iter().map(|pair| pair.1).chain(root) {
                let incoming = program
                    .code
                    .get(target.0)
                    .ok_or(ScheduleError::InvalidPath)?;
                let kinds = &incoming.kinds;
                if let Some(outer) = scope {
                    for &parent in &outer.kinds {
                        let owner =
                            usize::try_from(parent).map_err(|_err| ScheduleError::InvalidPath)?;
                        let starts = program
                            .enter
                            .0
                            .get_mut(owner)
                            .ok_or(ScheduleError::InvalidPath)?;
                        program.scope_limit = program.scope_limit.max(owner + 1);
                        for &kind in kinds {
                            program.scoped_limit = program.scoped_limit.max(
                                usize::try_from(kind).map_err(|_e| ScheduleError::InvalidPath)? + 1,
                            );
                            starts.scopes.push((
                                usize::try_from(kind).map_err(|_err| ScheduleError::InvalidPath)?,
                                target,
                            ));
                        }
                    }
                } else {
                    // A counter observes the kind at close without running the
                    // continuation shared with unrelated direct-child queries.
                    if root == Some(target) || incoming.retention == Retention::Siblings {
                        insert(&mut program.independent, target)?;
                    }
                    for &kind in kinds {
                        let child =
                            usize::try_from(kind).map_err(|_err| ScheduleError::InvalidPath)?;
                        program
                            .enter
                            .0
                            .get_mut(child)
                            .ok_or(ScheduleError::InvalidPath)?
                            .starts
                            .push(target);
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
        let branch = program
            .enter
            .0
            .get_mut(index)
            .ok_or(ScheduleError::InvalidPath)?;
        branch.fields = true;
        branch.lookahead = true;
    }
    for edge in program
        .code
        .iter()
        .flat_map(|state| &state.edges)
        .filter(|edge| edge.axis == Navigation::Descendant && edge.counter.is_none())
    {
        for &kind in &program
            .code
            .get(edge.target.0)
            .ok_or(ScheduleError::InvalidPath)?
            .kinds
        {
            program.descendant_limit = program
                .descendant_limit
                .max(usize::try_from(kind).map_err(|_e| ScheduleError::InvalidPath)? + 1);
        }
    }
    for (slot, &(axis, target)) in program.counters.iter().enumerate() {
        for &kind in &program
            .code
            .get(target.0)
            .ok_or(ScheduleError::InvalidPath)?
            .kinds
        {
            let index = usize::try_from(kind).map_err(|_err| ScheduleError::InvalidPath)?;
            let branch = program
                .enter
                .0
                .get_mut(index)
                .ok_or(ScheduleError::InvalidPath)?;
            if axis == Navigation::After {
                branch.preceding.push(slot);
            } else {
                branch.starts.push(target);
                branch.nested.push(slot);
            }
        }
    }
    schedule_siblings(program)?;
    schedule_tokens(program)?;
    for branch in &mut program.enter.0 {
        let targets = &mut branch.scopes;
        targets.sort_unstable_by_key(|(kind, state)| (*kind, state.0));
        targets.dedup();
    }
    for (id, state) in program.code.iter().enumerate() {
        let target = ContinuationId(id);
        for stop in state.edges.iter().flat_map(|edge| &edge.stops) {
            let index = usize::try_from(*stop).map_err(|_e| ScheduleError::InvalidPath)?;
            if index >= program.enter.0.len() {
                program.enter.0.resize_with(index + 1, TagSwitch::default);
            }
            program
                .enter
                .0
                .get_mut(index)
                .ok_or(ScheduleError::InvalidPath)?
                .starts
                .push(target);
        }
    }
    Ok(())
}

/// Direct-child interest.
type ChildMask = u64;
/// Kind index in a compiled continuation.
type KindIndex = u32;
/// At least one witness must arrive before reduction.
type Deferred = bool;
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
        choices.token |= shape.element != MatchElement::Node;
        if choices.token {
            program.tokens |= 1 << (index % 64);
        }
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

/// Sibling adjacency depends on lexical ordinals even when neither end
/// of the relation consumes a token.
fn token_demand(shape: &StructuralMatch, edges: &[Edge]) -> TokenDemand {
    if shape.element != MatchElement::Node
        || edges.iter().any(|edge| {
            matches!(
                edge.axis,
                Navigation::Prev | Navigation::Prior | Navigation::Next | Navigation::Leading
            )
        })
    {
        TokenDemand::WithTokens
    } else {
        TokenDemand::NodesOnly
    }
}

/// Transitive dependency words in topological order. File admission is a union
/// of already compiled words and never walks the continuation graph.
fn dependencies_by_flow(program: &AnchorProgram) -> Result<Vec<Vec<DispatchWord>>, ScheduleError> {
    let mut closures: Vec<RuleBitset> = Vec::with_capacity(program.code.len());
    let mut flows = vec![Vec::new(); program.flows.len()];
    for (id, code) in program.code.iter().enumerate() {
        let mut closure = RuleBitset::default();
        insert(&mut closure, ContinuationId(id))?;
        for edge in &code.edges {
            let required = closures
                .get(edge.target.0)
                .ok_or(ScheduleError::InvalidPath)?;
            for (word, bits) in closure.0.iter_mut().zip(&required.0) {
                *word |= bits;
            }
        }
        for word in &code.emit {
            let mut pending = word.bits;
            while pending != 0 {
                let bit = usize::try_from(pending.trailing_zeros())
                    .map_err(|_e| ScheduleError::InvalidPath)?;
                let flow = flows
                    .get_mut(word.index * 64 + bit)
                    .ok_or(ScheduleError::InvalidPath)?;
                for (index, &bits) in closure.0.iter().enumerate() {
                    if bits != 0 {
                        flow.push(DispatchWord { index, bits });
                    }
                }
                pending &= pending - 1;
            }
        }
        closures.push(closure);
    }
    Ok(flows)
}

/// Compile exact descendant reachability into the same state space as admission.
/// A direct-only transition cannot fire below an ignored parent. Include scoped
/// and descendant targets even before their owning subscriptions open.
fn fold_grammar(
    program: &mut AnchorProgram,
    grammar: &[GrammarClosure],
) -> Result<(), ScheduleError> {
    for row in grammar {
        let root = usize::from(row.root);
        if root >= program.subtrees.len() {
            program.subtrees.resize_with(root + 1, || None);
        }
        let slot = program
            .subtrees
            .get_mut(root)
            .ok_or(ScheduleError::InvalidPath)?;
        if slot.is_some()
            || row
                .children
                .iter()
                .any(|kind| !row.descendants.contains(kind))
        {
            return Err(ScheduleError::InvalidPath);
        }
        let children = row
            .children
            .iter()
            .fold(0, |mask, kind| mask | (1 << (kind % 64)));
        let mut states = Vec::new();
        let contains =
            |kind: &KindIndex| u16::try_from(*kind).is_ok_and(|id| row.descendants.contains(&id));
        for (index, code) in program.code.iter().enumerate() {
            if code.kinds.iter().any(contains)
                || code
                    .edges
                    .iter()
                    .any(|edge| edge.stops.iter().any(contains))
            {
                dispatch(&mut states, ContinuationId(index));
            }
        }
        *slot = Some(Subtree { children, states });
    }
    Ok(())
}

/// Compute lexical demand after sibling dependencies have been propagated.
fn schedule_tokens(program: &mut AnchorProgram) -> Result<(), ScheduleError> {
    // Wildcard node kinds can fill an entire child word. Keep the lexical
    // domain separate so they cannot awaken unrelated token transitions.
    let lexical = program
        .code
        .iter()
        .map(|code| {
            let kinds = code.kinds.iter().try_fold(0_u64, |mask, &kind| {
                let index = usize::try_from(kind).map_err(|_error| ScheduleError::InvalidPath)?;
                let branch = program
                    .enter
                    .0
                    .get(index)
                    .ok_or(ScheduleError::InvalidPath)?;
                Ok::<_, ScheduleError>(mask | (u64::from(branch.token) << (kind % 64)))
            })?;
            let spellings = if kinds == 0 {
                0
            } else {
                SpellingBucket::try_from(code)?.0
            };
            Ok(TokenRoutes { kinds, spellings })
        })
        .collect::<Result<Vec<_>, ScheduleError>>()?;
    for state in &mut program.code {
        let direct = state
            .edges
            .iter()
            .filter(|edge| matches!(edge.axis, Navigation::Child | Navigation::Field(_)))
            .map(|edge| edge.target);
        for target in direct.chain(state.peers.iter().map(|&(_, peer)| peer)) {
            state.tokens |= *lexical.get(target.0).ok_or(ScheduleError::InvalidPath)?;
        }
    }
    Ok(())
}
