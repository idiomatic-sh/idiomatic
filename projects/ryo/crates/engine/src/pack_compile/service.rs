//! Specialize the pattern matrix by kind, tag and spelling. Equal residual
//! subproblems share a continuation with multi-output terminals.
use super::interface::PackCompileServicePort;
use super::schema::{
    AnchorProgram, Continuation, ContinuationId, Edge, RuleBitset, ScheduleError, TagSwitch,
};
use instrumentation::Instruments;
use rustc_hash::FxHashMap;
use ryo_plan::pattern_plan::types::{
    CaptureMode, EdgePath, EmissionPolicy, MatchElement, MatchPlan, Navigation, StructuralMatch,
    StructuralTest,
};

/// Compiler measurements.
pub(super) struct PackCompileService<I> {
    /// Caller-selected profiler.
    instruments: I,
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
    let mut edges = Vec::with_capacity(shape.edges.len());
    for edge in &shape.edges {
        if edge.navigation == Navigation::Nearest
            && (!edge.target.edges.is_empty()
                || edge.target.capture == CaptureMode::Project
                || edge
                    .target
                    .tests
                    .iter()
                    .any(|test| !matches!(test, StructuralTest::Tag(_))))
        {
            return Err(ScheduleError::OpenAncestor);
        }
        let through = match edge.through {
            EdgePath::Direct => None,
            EdgePath::Through(step) => Some(step),
        };
        if through.is_some() && !matches!(edge.navigation, Navigation::Field(_) | Navigation::Child)
        {
            return Err(ScheduleError::InvalidPath);
        }
        let target = intern(&edge.target, program, seen)?;
        if edge.navigation == Navigation::After {
            program.siblings.push(target);
        }
        let child = program
            .code
            .get_mut(target.0)
            .ok_or(ScheduleError::InvalidPath)?;
        child.used = true;
        child.deep |= edge.navigation == Navigation::Descendant || through.is_some();
        let output = child.output;
        if edge.navigation == Navigation::After && output == CaptureMode::Project {
            return Err(ScheduleError::InvalidPath);
        }
        edges.push(Edge {
            target,
            output,
            axis: edge.navigation,
            through,
            seal: edge.seal,
        });
    }
    let state = ContinuationId(program.code.len());
    let mut tag = None;
    let mut bytes = None;
    let mut line = None;
    for test in &shape.tests {
        match test {
            StructuralTest::Tag(kind) if tag.is_none() => tag = Some(u16::from(*kind)),
            StructuralTest::Source(word) if bytes.is_none() => {
                bytes = Some(word.as_ref().as_bytes());
            }
            StructuralTest::Line(number) if line.is_none() => line = Some(*number),
            StructuralTest::Tag(_) | StructuralTest::Source(_) | StructuralTest::Line(_) => {
                return Err(ScheduleError::ConflictingTests);
            }
        }
    }
    for kind in &shape.kinds {
        let index = usize::from(u16::from(*kind));
        let arms = &mut program.enter.0;
        if index >= arms.len() {
            arms.resize_with(index + 1, TagSwitch::default);
        }
        let choices = arms.get_mut(index).ok_or(ScheduleError::InvalidPath)?;
        let branch = match tag {
            Some(value) => choices.exact.entry(value).or_default(),
            None => &mut choices.any,
        };
        match bytes {
            Some(text) if edges.is_empty() => {
                branch.exact.entry(text.to_vec()).or_default().push(state);
            }
            Some(_) | None => branch.any.push(state),
        }
    }
    program.leaves |= shape.element == MatchElement::Token;
    program.lines |= line.is_some();
    let output = if edges.iter().any(|edge| edge.output == CaptureMode::Project) {
        CaptureMode::Project
    } else {
        shape.capture
    };
    program.code.push(Continuation {
        source: bytes.filter(|_| !edges.is_empty()).map(<[u8]>::to_vec),
        deep: false,
        used: false,
        output,
        edges,
        bind: shape.capture,
        line,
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
        for (index, plan) in plans.iter().enumerate() {
            let root = intern(&plan.root, &mut program, &mut seen)?;
            let terminal = program
                .code
                .get_mut(root.0)
                .ok_or(ScheduleError::InvalidPath)?;
            let word = index / 64;
            terminal.emit.0.resize(word + 1, 0);
            let bits = terminal
                .emit
                .0
                .get_mut(word)
                .ok_or(ScheduleError::InvalidPath)?;
            *bits |= 1_u64 << (index % 64);
            program.flows.push(match &plan.suppression {
                EmissionPolicy::Unconditional => None,
                EmissionPolicy::Suppress(request) => Some(request.clone()),
            });
        }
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
