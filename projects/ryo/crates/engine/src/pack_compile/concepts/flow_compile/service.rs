//! Schedule candidate predicates before the first file visit.
use super::interface::FlowCompileServicePort;
use crate::pack_compile::constants as words;
use crate::pack_compile::schema::{
    AnchorProgram, BindingPair, CandidateFlow, CatalogRead, CommentGrammar, Continuation,
    ContinuationId, DispatchWord, Guard, ReductionStart, Retention, Route, ScheduleError,
    SpellingBucket, TagSwitch,
};
use instrumentation::Instruments;
use regex::bytes::Regex;
use regex_syntax::{
    ParserBuilder,
    hir::{Hir, HirKind, literal::Extractor},
};
use ryo_language::{Count, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    Comparison, EmissionPolicy, MatchClause, MatchProperty, MatchValue, Navigation, Seal, Series,
    StructuralMatch, StructuralTest, Wrapper,
};

/// Output rule ordinal.
type RuleIndex = usize;
/// Required on every successful path.
type Required = bool;
/// A pack-defined expression.
type Pattern = str;
/// Compile the demand of each emission arm.
pub(super) struct FlowCompileService<I> {
    /// Facts the grammar can answer while it owns the parse.
    contextual: &'static [SyntaxProperty],
    /// Caller measurements.
    instruments: I,
}
impl<I: Instruments> FlowCompileService<I> {
    /// Bind one grammar and recorder.
    pub(super) const fn new(contextual: &'static [SyntaxProperty], instruments: I) -> Self {
        Self {
            contextual,
            instruments,
        }
    }
}
impl<I: Instruments> FlowCompileServicePort for FlowCompileService<I> {
    fn schedule(&self, program: &mut AnchorProgram) -> Result<(), ScheduleError> {
        finish(program)
    }
    fn compile_flow(
        &self,
        program: &mut AnchorProgram,
        rule: RuleIndex,
        plan: &MatchClause,
    ) -> Result<(), ScheduleError> {
        let _span = self.instruments.span(module_path!().into());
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
        let projected: Vec<_> = conditions
            .iter()
            .flat_map(|guard| &guard.reads)
            .filter(|read| expands(read))
            .map(|read| read.slot)
            .collect();
        let collection = !projected.is_empty();
        let aggregate = conditions.iter().any(|guard| {
            matches!(
                guard.condition.left,
                MatchValue::Maximum(_) | MatchValue::DistinctCount(_) | MatchValue::SameSet(..)
            )
        });
        conditions.sort_by_key(|guard| !guard.reads.iter().any(expands));
        let (early, conditions): (Vec<_>, Vec<_>) = conditions.into_iter().partition(|guard| {
            early(&guard.condition.left, &projected) && early(&guard.condition.right, &projected)
        });
        let (file, early) = early.into_iter().partition(|guard| {
            matches!(
                guard.condition.left,
                MatchValue::Read(_, MatchProperty::File)
            ) && matches!(guard.condition.right, MatchValue::Bytes(_))
        });
        let same_binding = binding_pairs(&conditions, &projected);
        let mut contextual = Vec::new();
        for read in conditions.iter().flat_map(|guard| &guard.reads) {
            if (requires_context(read.property) || self.contextual.contains(&read.property))
                && !contextual.contains(read)
            {
                if !self.contextual.contains(&read.property) {
                    return Err(ScheduleError::UnsupportedProperty(read.property));
                }
                contextual.push(*read);
            }
        }
        let comment = if let EmissionPolicy::Comments {
            rule: name,
            directive,
            entry,
        } = &plan.suppression
        {
            install_comments(program, directive.as_ref(), entry.as_ref())?;
            Some(name.as_ref().into())
        } else {
            None
        };
        let clauses = requirements(plan, &mut program.literals)?;
        program.flows.push(CandidateFlow {
            clauses,
            same_binding,
            file,
            contextual,
            comment,
            early,
            collection,
            aggregate,
            rule,
            extent: plan.extent,
            conditions,
            suppression: match &plan.suppression {
                EmissionPolicy::Unconditional | EmissionPolicy::Comments { .. } => None,
                EmissionPolicy::Suppress(request) => Some(request.clone()),
            },
        });
        Ok(())
    }
}

/// A collection replaces its owner with a sequence of projected coordinates.
fn expands(read: &CatalogRead) -> Required {
    matches!(
        read.property,
        SyntaxProperty::FlowPath
            | SyntaxProperty::BindingTarget
            | SyntaxProperty::DecorationItem
            | SyntaxProperty::PatternCharacter
            | SyntaxProperty::PatternReference
            | SyntaxProperty::PatternIssue
            | SyntaxProperty::PatternSequence
            | SyntaxProperty::BindingDeclaration
            | SyntaxProperty::PatternClass
    )
}

/// Expansion rewrites only the participating slots, preserving their field positions.
fn early(value: &MatchValue, collection: &[Count]) -> Required {
    match value {
        MatchValue::Read(_, MatchProperty::File | MatchProperty::FieldIndex)
        | MatchValue::Bytes(_)
        | MatchValue::Number(_) => true,
        MatchValue::Read(_, MatchProperty::Fact(_))
        | MatchValue::Path(_)
        | MatchValue::Maximum(_)
        | MatchValue::DistinctCount(_)
        | MatchValue::SameSet(..) => false,
        MatchValue::Read(slot, _) => !collection.contains(slot),
        MatchValue::Between(left, right) => {
            !collection.contains(left) && !collection.contains(right)
        }
        MatchValue::StripPrefix(input, _) | MatchValue::StripSuffix(input, _) => {
            early(input, collection)
        }
        MatchValue::BitLength(left, right)
        | MatchValue::Add(left, right)
        | MatchValue::Subtract(left, right) => early(left, collection) && early(right, collection),
    }
}

/// Keep the division between spelling and parse-dependent facts exhaustive.
fn requires_context(property: SyntaxProperty) -> Required {
    match property {
        SyntaxProperty::BindingId
        | SyntaxProperty::BindingKind
        | SyntaxProperty::BindingState
        | SyntaxProperty::BindingAccess
        | SyntaxProperty::BindingReads
        | SyntaxProperty::BindingValueReads
        | SyntaxProperty::BindingDepth
        | SyntaxProperty::BindingWrites
        | SyntaxProperty::ScopeId
        | SyntaxProperty::FlowReachable
        | SyntaxProperty::FlowImplicitReturn
        | SyntaxProperty::PatternStatus
        | SyntaxProperty::PatternFlags
        | SyntaxProperty::PatternCharacter
        | SyntaxProperty::BindingTarget
        | SyntaxProperty::PatternReference
        | SyntaxProperty::PatternIssue
        | SyntaxProperty::PatternSequence
        | SyntaxProperty::FlowPath
        | SyntaxProperty::BindingDeclaration
        | SyntaxProperty::PatternClass => true,
        SyntaxProperty::ExpressionKey
        | SyntaxProperty::ExpressionPure
        | SyntaxProperty::NumericRadix
        | SyntaxProperty::NumericValue
        | SyntaxProperty::NumericDigits
        | SyntaxProperty::NumericSuffix
        | SyntaxProperty::NumericFloat
        | SyntaxProperty::NumericWidth
        | SyntaxProperty::RangeStart
        | SyntaxProperty::NumericOrder
        | SyntaxProperty::RangeEnd
        | SyntaxProperty::NumericFractionLength
        | SyntaxProperty::NumericIntegerLength
        | SyntaxProperty::NumericFractionGroup
        | SyntaxProperty::NumericIntegerGroup
        | SyntaxProperty::NumericExact
        | SyntaxProperty::StaticName
        | SyntaxProperty::StringDecoded
        | SyntaxProperty::StringRaw
        | SyntaxProperty::StringEscaped
        | SyntaxProperty::DecorationTarget
        | SyntaxProperty::DecorationArguments
        | SyntaxProperty::DecorationItem => false,
    }
}

/// A concatenation must visit every part. A choice may take any one branch.
fn guarantees(hir: &Hir, names: &[&Pattern]) -> Required {
    match hir.kind() {
        HirKind::Capture(group) => {
            group
                .name
                .as_deref()
                .is_some_and(|name| names.contains(&name))
                || guarantees(&group.sub, names)
        }
        HirKind::Repetition(repeat) => repeat.min > 0 && guarantees(&repeat.sub, names),
        HirKind::Concat(parts) => parts.iter().any(|part| guarantees(part, names)),
        HirKind::Alternation(parts) => parts.iter().all(|part| guarantees(part, names)),
        HirKind::Empty | HirKind::Literal(_) | HirKind::Class(_) | HirKind::Look(_) => false,
    }
}

/// Use the execution grammar for both directive validation and literal extraction.
fn parse_pattern(pattern: &Pattern) -> Result<Hir, ScheduleError> {
    ParserBuilder::new()
        .utf8(false)
        .build()
        .parse(pattern)
        .map_err(|_error| ScheduleError::InvalidExpression)
}

/// Check the same byte mode used to execute the expression.
fn required_capture(pattern: &Pattern, names: &[&Pattern]) -> Result<Regex, ScheduleError> {
    if !guarantees(&parse_pattern(pattern)?, names) {
        return Err(ScheduleError::InvalidExpression);
    }
    Regex::new(pattern).map_err(|_error| ScheduleError::InvalidExpression)
}

/// All rules in the pack share one parsed directive grammar.
fn install_comments(
    program: &mut AnchorProgram,
    directive: &Pattern,
    entry: &Pattern,
) -> Result<(), ScheduleError> {
    if let Some(grammar) = &program.comments {
        if grammar.directive.as_str() != directive || grammar.entry.as_str() != entry {
            return Err(ScheduleError::ConflictingTests);
        }
    } else {
        program.comments = Some(CommentGrammar {
            directive: required_capture(
                directive,
                &[words::SAME, words::NEXT, words::DISABLE, words::ENABLE],
            )?,
            entry: required_capture(entry, &[words::NAME])?,
        });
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
        MatchValue::Maximum(series) | MatchValue::DistinctCount(series) => {
            column_demands(series, reads);
        }
        MatchValue::SameSet(..)
        | MatchValue::Between(..)
        | MatchValue::Read(..)
        | MatchValue::Path(_)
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

/// Intern once across arms so overlapping matches mark every subscriber.
fn literal(words: &mut Vec<Vec<Octet>>, bytes: &[Octet]) -> RuleIndex {
    if let Some(index) = words.iter().position(|word| word == bytes) {
        return index;
    }
    words.push(bytes.to_vec());
    words.len() - 1
}

/// A finite prefix set is one disjunction. Keep the entire set or none.
/// Every concatenated operand and every mandatory repetition must occur,
/// even when an earlier variable-length expression hides the prefix.
fn regex_requirements(hir: &Hir, words: &mut Vec<Vec<Octet>>, clauses: &mut Vec<Vec<RuleIndex>>) {
    if let Some(prefixes) = Extractor::new().limit_class(64).extract(hir).literals()
        && !prefixes.is_empty()
        && prefixes.iter().all(|item| match item.as_bytes() {
            [] => false,
            [byte] => {
                !byte.is_ascii()
                    || (byte.is_ascii_control() && !matches!(*byte, b'\n' | b'\t' | b'\r'))
            }
            _ => true,
        })
    {
        let group = prefixes
            .iter()
            .map(|item| literal(words, item.as_bytes()))
            .collect();
        if !clauses.contains(&group) {
            clauses.push(group);
        }
    }
    match hir.kind() {
        HirKind::Capture(group) => regex_requirements(&group.sub, words, clauses),
        HirKind::Repetition(repeat) if repeat.min > 0 => {
            regex_requirements(&repeat.sub, words, clauses);
        }
        HirKind::Concat(parts) => {
            for part in parts {
                regex_requirements(part, words, clauses);
            }
        }
        HirKind::Empty
        | HirKind::Literal(_)
        | HirKind::Class(_)
        | HirKind::Look(_)
        | HirKind::Alternation(_)
        | HirKind::Repetition(_) => {}
    }
}

/// Every positive edge needs at least one complete witness. A negative or
/// zero-count edge contributes no requirements, including from its subtree.
fn necessary(
    shape: &StructuralMatch,
    local: Required,
    words: &mut Vec<Vec<Octet>>,
    clauses: &mut Vec<Vec<RuleIndex>>,
) -> Result<(), ScheduleError> {
    for test in &shape.tests {
        match test {
            StructuralTest::Source(text) if text.as_ref().len() >= 2 && !local => {
                clauses.push(vec![literal(words, text.as_ref().as_bytes())]);
            }
            StructuralTest::Matches(pattern) | StructuralTest::Capture(pattern) => {
                regex_requirements(&parse_pattern(pattern.as_ref())?, words, clauses);
            }
            StructuralTest::Source(_)
            | StructuralTest::Tag(_)
            | StructuralTest::Line(_)
            | StructuralTest::LineHead
            | StructuralTest::Excludes(_) => {}
        }
    }
    for edge in &shape.edges {
        if !matches!(edge.seal, Seal::Absent | Seal::Count(Count(0))) {
            necessary(&edge.target, false, words, clauses)?;
        }
    }
    Ok(())
}

/// Source byte in an interned pattern.
type Octet = u8;
/// Only direct comparisons with an unmodified text read imply a literal.
fn requirements(
    plan: &MatchClause,
    words: &mut Vec<Vec<Octet>>,
) -> Result<Vec<Vec<RuleIndex>>, ScheduleError> {
    let mut clauses = Vec::new();
    necessary(&plan.root, plan.root.edges.is_empty(), words, &mut clauses)?;
    for test in &plan.conditions {
        if test.comparison == Comparison::Equal
            && let (MatchValue::Read(_, MatchProperty::Text), MatchValue::Bytes(text))
            | (MatchValue::Bytes(text), MatchValue::Read(_, MatchProperty::Text)) =
                (&test.left, &test.right)
            && text.as_ref().len() >= 2
        {
            clauses.push(vec![literal(words, text.as_ref().as_bytes())]);
        }
    }
    Ok(clauses)
}

/// Index direct child requirements and the fields needed by their parents.
fn schedule_children(program: &mut AnchorProgram) -> Result<(), ScheduleError> {
    let size = program.enter.0.len();

    // Disjoint kind domains cannot occupy a frame together. Number only
    // owners with outgoing paths, using the next free register of each kind.
    let mut next = Vec::new();
    for state in program.code.iter_mut().filter(|code| code.children != 0) {
        next.resize(size, 0);
        for &kind in &state.kinds {
            let index = usize::try_from(kind).map_err(|_err| ScheduleError::InvalidPath)?;
            state.register = state
                .register
                .max(*next.get(index).ok_or(ScheduleError::InvalidPath)?);
        }
        for &kind in &state.kinds {
            let index = usize::try_from(kind).map_err(|_err| ScheduleError::InvalidPath)?;
            *next.get_mut(index).ok_or(ScheduleError::InvalidPath)? = state.register + 1;
        }
    }
    for branch in &mut program.enter.0 {
        branch.minimum_history = if branch.preceding.is_empty() && branch.nested.is_empty() {
            usize::MAX
        } else {
            0
        };
    }
    index_children(program)
}

/// Compile routes after allocating disjoint registers.
fn index_children(program: &mut AnchorProgram) -> Result<(), ScheduleError> {
    let size = program.enter.0.len();
    for (id, state) in program.code.iter().enumerate() {
        let triggered = deferrable(program, state, id);
        for &parent in &state.kinds {
            let index = usize::try_from(parent).map_err(|_e| ScheduleError::InvalidPath)?;
            let branch = program
                .enter
                .0
                .get_mut(index)
                .ok_or(ScheduleError::InvalidPath)?;
            branch.minimum_history = branch.minimum_history.min(state.history.retained);
            branch.triggers |= state.children;
            let local = state.edges.is_empty() && state.children == 0;
            let moved = (local || triggered) && remove_entry(branch, ContinuationId(id));
            let lazy = moved && triggered;
            if lazy {
                program.demand_limit = program.demand_limit.max(index + 1);
                branch.demands.push(ContinuationId(id));
            }
            if moved
                && !lazy
                && (state.independent
                    || state.retention != Retention::Terminal
                    || !state.emit.is_empty())
            {
                if let Some(word) = &state.source {
                    branch.lengths |= 1 << (word.len() % 64);
                    branch
                        .spelling
                        .entry(word.clone())
                        .or_default()
                        .push(ContinuationId(id));
                } else if program
                    .independent
                    .0
                    .get(id / 64)
                    .is_some_and(|word| word & (1 << (id % 64)) != 0)
                {
                    branch.standalone.push(ContinuationId(id));
                } else {
                    let words = &mut branch.local.0;
                    words.resize(id / 64 + 1, 0);
                    *words.last_mut().ok_or(ScheduleError::InvalidPath)? |= 1 << (id % 64);
                }
            }
            branch.lookahead |= state.children != 0
                || !state.descendant_slots.is_empty()
                || !branch.scopes.is_empty();
            if state.children != 0 && branch.triggered.is_empty() {
                branch.triggered.resize(size, 0);
                branch.ranges.push(0..0);
            }
            let owner = (!lazy).then_some(state.register);
            for (slot, edge) in state.edges.iter().enumerate() {
                branch.fields |= matches!(edge.axis, Navigation::Field(_));
                if matches!(edge.axis, Navigation::Child | Navigation::Field(_)) {
                    branch.receive(edge.target, ContinuationId(id), slot, lazy)?;
                    let target = program
                        .code
                        .get(edge.target.0)
                        .ok_or(ScheduleError::InvalidPath)?;
                    for &kind in &target.kinds {
                        let child =
                            usize::try_from(kind).map_err(|_e| ScheduleError::InvalidPath)?;

                        branch.observe(
                            owner,
                            child,
                            edge.axis,
                            edge.target,
                            edge.through.map(|step| (slot, step)),
                        )?;
                    }
                }
                if let Some(wrapper) = edge.through {
                    branch.observe(
                        owner,
                        usize::from(u16::from(wrapper.kind)),
                        edge.axis,
                        edge.target,
                        Some((slot, wrapper)),
                    )?;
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

                    branch.observe(owner, child, Navigation::Child, peer, None)?;
                }
            }
        }
    }
    Ok(())
}

impl TagSwitch {
    /// Allocate receiver lists only for states that have direct subscribers.
    fn receive(
        &mut self,
        target: ContinuationId,
        state: ContinuationId,
        slot: ProgramIndex,
        lazy: Deferred,
    ) -> Result<(), ScheduleError> {
        if self.groups.len() <= target.0 {
            self.groups.resize(target.0 + 1, 0);
        }
        let group = self
            .groups
            .get_mut(target.0)
            .ok_or(ScheduleError::InvalidPath)?;
        if *group == 0 {
            self.receivers.push(Vec::new());
            *group =
                u32::try_from(self.receivers.len()).map_err(|_err| ScheduleError::InvalidPath)?;
        }
        self.receivers
            .get_mut(usize::try_from(*group - 1).map_err(|_err| ScheduleError::InvalidPath)?)
            .ok_or(ScheduleError::InvalidPath)?
            .push((state, slot, lazy));
        Ok(())
    }
    /// Share identical child paths for independently activated arms.
    fn observe(
        &mut self,
        owner: Option<ProgramIndex>,
        child: ProgramIndex,
        axis: Navigation,
        target: ContinuationId,
        wrapper: Option<WrapperSlot>,
    ) -> Result<(), ScheduleError> {
        let group = self
            .triggered
            .get_mut(child)
            .ok_or(ScheduleError::InvalidPath)?;
        let route = Route {
            owner,
            axis,
            target,
            wrapper,
        };
        let previous = self
            .ranges
            .get(*group)
            .ok_or(ScheduleError::InvalidPath)?
            .clone();
        let prefix = self
            .routes
            .get(previous.clone())
            .ok_or(ScheduleError::InvalidPath)?;
        if prefix.contains(&route) {
            return Ok(());
        }
        // Intern a transition list once even for a wildcard spanning every kind.
        if let Some(index) = self.ranges.iter().position(|range| {
            range.len() == prefix.len() + 1
                && self
                    .routes
                    .get(range.clone())
                    .and_then(|list| list.split_last())
                    == Some((&route, prefix))
        }) {
            *group = index;
        } else {
            *group = self.ranges.len();
            let start = self.routes.len();
            self.routes.extend_from_within(previous);
            self.routes.push(route);
            self.ranges.push(start..self.routes.len());
        }
        Ok(())
    }
}

/// Edge slot and repeating wrapper.
type WrapperSlot = (ProgramIndex, Wrapper);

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

/// Only untagged arms may enter at their first direct child.
fn remove_entry(branch: &mut TagSwitch, id: ContinuationId) -> Deferred {
    let bit = 1_u64 << (id.0 % 64);
    let Some(word) = branch
        .any
        .iter_mut()
        .find(|word| word.index == id.0 / 64 && word.bits & bit != 0)
    else {
        return false;
    };
    word.bits &= !bit;

    true
}

/// Finalize sharing only once all scopes and parent dependencies are known.
fn finish(program: &mut AnchorProgram) -> Result<(), ScheduleError> {
    schedule_children(program)?;
    for branch in &mut program.enter.0 {
        // Compact away construction-only prefixes before sharing the pack.
        if !branch.ranges.is_empty() {
            let mut offsets = vec![0; branch.ranges.len()];
            let ranges = std::mem::take(&mut branch.ranges);
            let paths = std::mem::take(&mut branch.routes);
            branch.ranges.push(0..0);
            for group in branch.triggered.iter_mut().filter(|group| **group != 0) {
                let assigned = offsets.get_mut(*group).ok_or(ScheduleError::InvalidPath)?;
                if *assigned == 0 {
                    *assigned = branch.ranges.len();
                    let start = branch.routes.len();
                    let range = ranges.get(*group).ok_or(ScheduleError::InvalidPath)?;
                    branch.routes.extend_from_slice(
                        paths.get(range.clone()).ok_or(ScheduleError::InvalidPath)?,
                    );
                    branch.ranges.push(start..branch.routes.len());
                }
                *group = *assigned;
            }
        }
        for range in &branch.ranges {
            let mut mask = 0;
            for route in branch
                .routes
                .get(range.clone())
                .ok_or(ScheduleError::InvalidPath)?
            {
                let target = program
                    .code
                    .get(route.target.0)
                    .ok_or(ScheduleError::InvalidPath)?;
                mask |= SpellingBucket::try_from(target)?.0;
            }
            branch.spellings.push(mask);
        }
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

    Ok(())
}

/// Expansion can replace an operand's source span, so only compare unchanged names.
fn binding_pairs(conditions: &[Guard], projected: &[Count]) -> Vec<BindingPair> {
    let mut same_binding = Vec::new();
    for guard in conditions {
        let binding = MatchProperty::Fact(SyntaxProperty::BindingId);
        if guard.condition.comparison == Comparison::Equal
            && let (MatchValue::Read(left, lhs), MatchValue::Read(right, rhs)) =
                (&guard.condition.left, &guard.condition.right)
            && *lhs == binding
            && *rhs == binding
            && !projected.contains(left)
            && !projected.contains(right)
        {
            same_binding.push(BindingPair {
                left: *left,
                right: *right,
            });
        }
    }
    same_binding
}
