//! Specialize the pattern matrix by kind, tag and spelling. Equal residual
//! subproblems share a continuation with multi-output terminals.
use super::interface::PackCompileServicePort;
use super::schema::{
    AnchorProgram, CandidateFlow, CatalogRead, Continuation, ContinuationId, Edge, Guard,
    RuleBitset, ScheduleError, TagSwitch,
};
use instrumentation::Instruments;
use regex::bytes::Regex;
use rustc_hash::FxHashMap;
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgePath, EmissionPolicy, MatchElement, MatchPlan, MatchProperty,
    MatchValue, Navigation, StructuralMatch, StructuralTest,
};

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
        let through = match edge.through {
            EdgePath::Direct => None,
            EdgePath::Through(step) => Some(step),
        };
        if through.is_some() && !matches!(edge.navigation, Navigation::Field(_) | Navigation::Child)
        {
            return Err(ScheduleError::InvalidPath);
        }
        let target = intern(&edge.target, program, seen)?;
        if matches!(edge.navigation, Navigation::After | Navigation::Prev) {
            program.siblings.push(target);
        }
        let child = program
            .code
            .get_mut(target.0)
            .ok_or(ScheduleError::InvalidPath)?;
        child.used = true;
        child.independent |= !matches!(
            edge.navigation,
            Navigation::Child | Navigation::Field(_) | Navigation::Descendant
        );
        let width = child.width;
        if child.delayed {
            return Err(ScheduleError::OpenAncestor);
        }
        edges.push(Edge {
            target,
            width,
            axis: edge.navigation,
            through,
            seal: edge.seal,
        });
    }
    Ok(edges)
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
    let width = edges.iter().map(|edge| edge.width).sum::<usize>()
        + usize::from(shape.capture != CaptureMode::Local);
    program.code.push(Continuation {
        kinds: shape
            .kinds
            .iter()
            .map(|kind| u32::from(u16::from(*kind)))
            .collect(),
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
        source: bytes.filter(|_| !edges.is_empty()).map(<[u8]>::to_vec),
        independent: false,
        used: false,
        width,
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
            program.flows.push(CandidateFlow {
                rule,
                extent: plan.extent,
                conditions,
                suppression: match &plan.suppression {
                    EmissionPolicy::Unconditional => None,
                    EmissionPolicy::Suppress(request) => Some(request.clone()),
                },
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
        MatchValue::Maximum(_)
        | MatchValue::Between(..)
        | MatchValue::Read(..)
        | MatchValue::Bytes(_)
        | MatchValue::Number(_) => {}
    }
}
