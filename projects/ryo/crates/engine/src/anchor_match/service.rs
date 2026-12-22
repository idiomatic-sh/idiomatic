//! A nested-word transducer. The stack retains only active decisions,
//! scoped reductions and projected captures.
use super::interface::{AnchorMatchServicePort, AnchorSinkServicePort};
use super::schema::{AnchorFrame, LiveMatch, Witnesses};
use crate::pack_compile::schema::{
    AnchorProgram, BoundCandidate, ByteSwitch, ContinuationId, Edge, RuleBitset,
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
    emitted: Vec<BoundCandidate>,
    /// Last byte counted for line tests.
    scanned: Boundary,
    /// Running one-based line.
    line: Count,
    /// First protocol error. No output can escape a failed visit.
    status: Result<(), WalkError>,
}

/// Absolute original byte offset.
type Boundary = u32;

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
fn witness(edge: &Edge, hold: &mut Witnesses, node: SyntaxNode, bindings: &[BoundCandidate]) {
    hold.count += 1;
    if edge.output == CaptureMode::Local {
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

/// Only demanded edge witnesses propagate to open scopes.
fn propagate(
    program: &AnchorProgram,
    stack: &mut [AnchorFrame],
    state: ContinuationId,
    node: SyntaxNode,
    bindings: &[BoundCandidate],
) -> Result<(), WalkError> {
    let mut via = node;
    let Some(child) = program.code.get(state.0) else {
        return Err(WalkError::Library);
    };
    if !child.used {
        return Ok(());
    }
    let mut wrapper = None;
    let mut uniform = true;
    for parent in stack.iter_mut().rev() {
        for active in &mut parent.live {
            let Some(code) = program.code.get(active.state.0) else {
                return Err(WalkError::Library);
            };
            for (edge, hold) in code.edges.iter().zip(&mut active.edges) {
                if edge.target != state {
                    continue;
                }
                let hit = match edge.axis {
                    Navigation::Child => true,
                    Navigation::Field(role) => via.field == u32::from(u16::from(role)),
                    Navigation::Descendant => {
                        witness(edge, hold, node, bindings);
                        continue;
                    }
                    Navigation::After | Navigation::Nearest => false,
                };
                if hit
                    && uniform
                    && wrapper.is_none_or(|(kind, field)| {
                        edge.through.is_some_and(|step| {
                            u32::from(u16::from(step.kind)) == kind
                                && u32::from(u16::from(step.field)) == field
                        })
                    })
                {
                    witness(edge, hold, node, bindings);
                }
            }
        }
        if wrapper.is_none() && program.siblings.contains(&state) {
            if let Some((_, count)) = parent.previous.iter_mut().find(|(id, _)| *id == state) {
                *count += 1;
            } else {
                parent.previous.push((state, 1));
            }
        }
        if !child.deep {
            break;
        }
        let step = (parent.node.kind, via.field);
        uniform &= wrapper.is_none_or(|earlier| earlier == step);
        wrapper = Some(step);
        via = parent.node;
    }
    Ok(())
}

/// Open one scoped continuation. Prior sibling and ancestor tests are known at entry.
fn open(
    program: &AnchorProgram,
    stack: &[AnchorFrame],
    state: ContinuationId,
) -> Result<LiveMatch, WalkError> {
    let Some(code) = program.code.get(state.0) else {
        return Err(WalkError::Library);
    };
    let edges =
        code.edges
            .iter()
            .map(|edge| {
                let count = match edge.axis {
                    Navigation::Nearest => usize::from(stack.iter().rev().any(|parent| {
                        parent.live.iter().any(|active| active.state == edge.target)
                    })),
                    Navigation::After => stack
                        .last()
                        .and_then(|parent| {
                            parent.previous.iter().find(|(id, _)| *id == edge.target)
                        })
                        .map_or(0, |(_, count)| *count),
                    Navigation::Child | Navigation::Field(_) | Navigation::Descendant => 0,
                };
                Witnesses {
                    count,
                    ..Witnesses::default()
                }
            })
            .collect();
    Ok(LiveMatch { state, edges })
}

/// Deliver the selected node span to all subscribed destinations.
fn emit(
    bits: &RuleBitset,
    bindings: &[BoundCandidate],
    out: &mut Vec<BoundCandidate>,
) -> Result<(), WalkError> {
    for (index, word) in bits.0.iter().enumerate() {
        let mut pending = *word;
        while pending != 0 {
            let bit = pending.trailing_zeros();
            let Ok(offset) = usize::try_from(bit) else {
                return Err(WalkError::Library);
            };
            let rule = index * 64 + offset;
            out.extend(bindings.iter().map(|slot| BoundCandidate { rule, ..*slot }));
            pending &= pending - 1;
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
        frame.live.push(open(program, stack, *state)?);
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
                let mut frame = AnchorFrame {
                    node,
                    line: sink.line,
                    live: Vec::new(),
                    previous: Vec::new(),
                };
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
                let index = usize::try_from(node.kind).map_err(|_err| WalkError::Library)?;
                let Some(branch) = sink.program.enter.0.get(index) else {
                    return Ok(());
                };
                for arm in std::iter::once(&branch.any).chain(branch.exact.get(&node.tag)) {
                    if let Some(states) = arm.exact.get(bytes) {
                        frame.live.extend(states.iter().map(|state| LiveMatch {
                            state: *state,
                            edges: Vec::new(),
                        }));
                    }
                }
                for active in frame.live {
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
                    if !code
                        .edges
                        .iter()
                        .zip(&active.edges)
                        .all(|(edge, hold)| accepted(edge.seal, hold).is_some())
                    {
                        continue;
                    }
                    if !code.required.iter().all(|test| test.is_match(bytes))
                        || code.forbidden.iter().any(|test| test.is_match(bytes))
                    {
                        continue;
                    }
                    let mut projected = Vec::new();
                    let own = [BoundCandidate {
                        rule: 0,
                        id: node.id,
                        start: node.start,
                        end,
                    }];
                    let bindings = if let Some(pattern) = &code.projection {
                        for found in pattern.captures_iter(bytes) {
                            let span = found.get(1).ok_or(WalkError::Library)?;
                            projected.push(BoundCandidate {
                                rule: 0,
                                id: node.id,
                                start: node.start
                                    + u32::try_from(span.start())
                                        .map_err(|_err| WalkError::Library)?,
                                end: node.start
                                    + u32::try_from(span.end())
                                        .map_err(|_err| WalkError::Library)?,
                            });
                        }
                        if projected.is_empty() {
                            continue;
                        }
                        projected.as_slice()
                    } else if code.bind == CaptureMode::Project {
                        own.as_slice()
                    } else {
                        active
                            .edges
                            .iter()
                            .find(|hold| !hold.slots.is_empty())
                            .map_or(&[][..], |hold| hold.slots.as_slice())
                    };
                    emit(&code.emit, bindings, &mut sink.emitted)?;
                    propagate(sink.program, &mut sink.stack, state, node, bindings)?;
                }
                Ok(())
            })();
        }
    }
}
impl<I: Instruments> AnchorSinkServicePort for AnchorSinkWriter<'_, I> {
    fn finish(self) -> Result<Vec<BoundCandidate>, WalkError> {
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
            },
            instruments,
        }
    }
}
