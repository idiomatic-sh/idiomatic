//! Compare correlated operands in their original source coordinates.
use super::interface::GuardsServicePort;
use super::schema::ComparisonResult;
use crate::anchor_match::schema::{
    AnchorEmission, AnchorFrame, AnchorPreparation, AnchorProjection, AnchorSettlement, Arena,
    BindingPrefix, FileCoordinates, GuardFailure, GuardTest, GuardValue, GuardVerdict, LiveMatch,
    Reduction, ScopePhase, SourceLineOffsets, SpellingPresence, WaitingMatch, Witnesses,
};
use crate::pack_compile::schema::{
    AnchorHit, AnchorProgram, Capture, CaptureRange, Continuation, EdgeCounter, GrammarBounds,
    Guard, LineFilter, LiteralSearch, MatchSettlement, PublicationPolicy, SourceFilter,
};
use aho_corasick::{Anchored, automaton::Automaton as _};
use instrumentation::Instruments;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::walk::concepts::syntax_stream::schema::{CommentDemand, FactRequest, FactValue};
use ryo_language::walk::concepts::syntax_visit::schema::{SyntaxDemand, SyntaxNode};
use ryo_language::{ByteSpan, NameText, SyntaxProperty};
use ryo_plan::pattern_plan::types::{CaptureMode, MatchProperty, MatchValue, Navigation, Seal};
use ryo_table::table::types::Count;
use std::borrow::Cow;

/// A measured predicate evaluator.
pub(super) struct GuardsService<I> {
    /// Caller recorder.
    instruments: I,
}
impl<I: Instruments> GuardsService<I> {
    /// Bind the recorder.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}
impl<I: Instruments> GuardsServicePort for GuardsService<I> {
    fn prepare(
        &self,
        program: &AnchorProgram,
        file: &FileCoordinates<'_>,
        source: ByteSlice<'_>,
        storage: AnchorPreparation<'_>,
    ) -> Result<(), WalkError> {
        let arena = storage.arena;
        arena
            .subscriptions
            .scoped
            .resize_with(program.scoped_limit, Vec::new);
        arena
            .subscriptions
            .descendants
            .resize_with(program.descendant_limit, Vec::new);

        arena
            .enabled
            .words
            .resize(program.independent.0.len(), (0, 0, 0));
        arena.nested.clear();
        arena.nested.resize(program.counters.len(), 0);
        let width = program.reduction_width;
        arena
            .reductions
            .resize_with(width + usize::from(width > 0), Vec::new);

        let enabled = &mut arena.admitted;
        let relevant = &mut arena.enabled.relevant;
        let _span = self.instruments.span(module_path!().into());
        let present = &mut arena.present;
        present.clear();
        if let LiteralSearch::Scan(search) = &program.search {
            present.resize(search.patterns_len(), SpellingPresence::Missing);
            let mut state = search
                .start_state(Anchored::No)
                .map_err(|_error| WalkError::Library)?;
            for &byte in <&[u8]>::from(source) {
                state = search.next_state(Anchored::No, state, byte);
                if search.is_match(state) {
                    for index in 0..search.match_len(state) {
                        let id = search.match_pattern(state, index).as_usize();
                        *present.get_mut(id).ok_or(WalkError::Library)? = SpellingPresence::Found;
                    }
                }
            }
        }
        enabled.clear();
        enabled.extend(program.flows.iter().map(|flow| {
            if flow.clauses.iter().all(|group| {
                group
                    .iter()
                    .any(|&id| present.get(id) == Some(&SpellingPresence::Found))
            }) && flow.file.iter().all(|guard| {
                holds(guard, &[], &[], file, &[], Err(GuardFailure::Undefined)).is_ok()
            }) {
                GuardVerdict::Admit
            } else {
                GuardVerdict::Reject
            }
        }));
        relevant.clear();
        relevant.resize(program.independent.0.len(), 0);
        for (admitted, words) in enabled.iter().zip(&program.dependencies) {
            if *admitted == GuardVerdict::Admit {
                for word in words {
                    *relevant.get_mut(word.index).ok_or(WalkError::Library)? |= word.bits;
                }
            }
        }
        prepare_demand(program, arena)
    }
    /// Finish deferred predicates that have all their enclosing evidence.
    /// # Errors
    /// Reject invalid waiting states and failed publication.
    fn resolve(&self, input: AnchorSettlement<'_>) -> Result<(), WalkError> {
        let AnchorSettlement {
            file,
            source,
            ordered,
            admitted,
            out,
            program,
            ancestors,
            frame,
            product,
            reductions,
        } = input;
        let node = frame.node;
        for mut waiting in frame.pending.drain(..) {
            let code = program
                .code
                .get(waiting.active.state.0)
                .ok_or(WalkError::Library)?;
            if outstanding(program, ancestors, code, &mut waiting, node)? == ScopePhase::Local {
                ancestors
                    .last_mut()
                    .ok_or(WalkError::Library)?
                    .pending
                    .push(waiting);
                continue;
            }
            if satisfied(code, &waiting.active, ScopePhase::Closed).is_ok() {
                combine(code, &waiting.active, &mut waiting.bindings, product);
                self.emit(AnchorEmission {
                    program,
                    code,
                    bindings: &waiting.bindings,
                    source,
                    file,
                    ordered,
                    admitted,
                    out,
                })?;
            }
            let edges = waiting.active.edges;
            reductions
                .get_mut(edges.len())
                .ok_or(WalkError::Library)?
                .push(edges);
        }
        Ok(())
    }
    #[inline]
    fn project(&self, input: AnchorProjection<'_>) -> Result<GuardVerdict, WalkError> {
        let AnchorProjection {
            mut reduction,
            nested,
            ancestors,
            reductions,
            product,
            code,
            node,
            source,
            bytes,
            line,
            end,
            rows,
        } = input;
        let phase = if ancestors.is_empty() {
            ScopePhase::Closed
        } else {
            ScopePhase::Local
        };
        let local = match &mut reduction {
            Reduction::Local => true,
            Reduction::Active(active) => {
                // Subtract the preorder totals recorded at entry to exclude prior siblings.
                for (edge, hold) in code.edges.iter().zip(&mut active.edges) {
                    if edge.axis == Navigation::Descendant
                        && let EdgeCounter::Slot(slot) = edge.counter
                    {
                        hold.count = *nested.get(slot).ok_or(WalkError::Library)? - hold.count;
                    }
                }
                satisfied(code, active, phase).is_ok()
            }
        };
        let rejected = !local
            || matches!(&code.source, SourceFilter::Exact(expected) if expected.as_slice() != bytes)
            || matches!(code.line, LineFilter::Exact(wanted) if wanted != line)
            || (code.line_head == SyntaxDemand::Resolve
                && line_head(
                    source
                        .get(..usize::try_from(node.start).map_err(|_e| WalkError::Library)?)
                        .ok_or(WalkError::Library)?,
                )
                .is_err())
            || code.required.iter().any(|test| !test.is_match(bytes))
            || code.forbidden.iter().any(|test| test.is_match(bytes));
        if !rejected {
            capture(code, node, end, bytes, rows)?;
        }
        let accepted =
            !rejected && (matches!(code.projection, CaptureRange::Whole) || !rows.is_empty());
        if let Reduction::Active(active) = reduction {
            if accepted {
                let depth = ancestors.len();
                if code.delayed == MatchSettlement::Enclosing
                    && let Some(parent) = ancestors.last_mut()
                {
                    for edge in &code.edges {
                        if matches!(edge.axis, Navigation::Before | Navigation::Next) {
                            parent.children |= edge.kinds;
                        }
                    }
                    parent.pending.push(WaitingMatch {
                        parent: depth,
                        node,
                        active,
                        bindings: rows.clone(),
                    });
                    return Ok(GuardVerdict::Reject);
                }
                combine(code, &active, rows, product);
            }
            if !active.edges.is_empty() {
                reductions
                    .get_mut(active.edges.len())
                    .ok_or(WalkError::Library)?
                    .push(active.edges);
            }
        }
        Ok(if accepted {
            GuardVerdict::Admit
        } else {
            GuardVerdict::Reject
        })
    }

    fn requests(
        &self,
        program: &AnchorProgram,
        hits: &[AnchorHit],
        output: &mut Vec<FactRequest>,
    ) -> Result<CommentDemand, WalkError> {
        let mut demand = CommentDemand::Dormant;

        for hit in hits {
            let flow = program.flows.get(hit.rule).ok_or(WalkError::Library)?;
            if matches!(flow.suppression, PublicationPolicy::Comments(_)) {
                demand = CommentDemand::Requested;
            }
            for read in &flow.contextual {
                let capture = hit
                    .bindings
                    .get(usize::from(read.slot))
                    .ok_or(WalkError::Library)?;
                let span = ByteSpan {
                    start: capture.start.into(),
                    end: capture.end.into(),
                };

                output.push(FactRequest {
                    span,
                    property: read.property,
                    value: FactValue::Pending,
                });
            }
        }
        Ok(demand)
    }
    fn emit(&self, batch: AnchorEmission<'_>) -> Result<(), WalkError> {
        let AnchorEmission {
            code,
            program,
            source,
            file,
            bindings,
            admitted,
            ordered,
            out,
        } = batch;
        for word in &code.emit {
            let mut pending = word.bits;
            while pending != 0 {
                let bit = pending.trailing_zeros();
                let Ok(offset) = usize::try_from(bit) else {
                    return Err(WalkError::Library);
                };
                let rule = word.index * 64 + offset;
                pending &= pending - 1;
                if *admitted.get(rule).ok_or(WalkError::Library)? == GuardVerdict::Reject {
                    continue;
                }
                if code.width == 0 {
                    return Err(WalkError::Library);
                }
                let flow = program.flows.get(rule).ok_or(WalkError::Library)?;
                'rows: for row in bindings.chunks_exact(code.width) {
                    ordered.clear();
                    ordered.extend_from_slice(row);
                    ordered.sort_unstable_by_key(|capture| capture.slot);
                    let prefix = |slot: Count| {
                        let item = ordered.get(usize::from(slot)).ok_or(WalkError::Library)?;
                        let text = segment(source, item.start, item.end)
                            .map_err(|_error| WalkError::Library)?;
                        Ok::<_, WalkError>(BindingPrefix::from((file, text)).0)
                    };
                    for pair in &flow.same_binding {
                        let (lhs, rhs) = (prefix(pair.left)?, prefix(pair.right)?);
                        if !lhs.starts_with(rhs) && !rhs.starts_with(lhs) {
                            continue 'rows;
                        }
                    }
                    if flow.early.iter().all(|guard| {
                        self.accepts(GuardTest {
                            guard,
                            bindings: ordered,
                            source,
                            file,
                            values: &[],
                            maximum: Err(GuardFailure::Undefined),
                        })
                        .is_ok()
                    }) {
                        out.push(AnchorHit {
                            rule,
                            bindings: ordered.clone(),
                        });
                    }
                }
            }
        }
        Ok(())
    }

    #[inline]
    fn accepts(&self, test: GuardTest<'_>) -> Result<(), GuardFailure> {
        holds(
            test.guard,
            test.bindings,
            test.source,
            test.file,
            test.values,
            test.maximum,
        )
    }
}
/// Borrowed file contents.
type SourceBytes = [u8];

/// Original source offsets.
type Coordinate = u32;
/// Position in the compiled graph.
type SourceIndex = usize;
/// Arithmetic in the signed expression domain.
type SignedValue = i64;

/// Values already requested on one binding tuple.
type CatalogValues = [(Count, SyntaxProperty, SyntaxValue)];

/// Match a contiguous byte range in original coordinates.
fn segment(
    source: &SourceBytes,
    start: Coordinate,
    end: Coordinate,
) -> Result<&SourceBytes, GuardFailure> {
    let (Ok(lo), Ok(hi)) = (usize::try_from(start), usize::try_from(end)) else {
        return Err(GuardFailure::Undefined);
    };
    source.get(lo..hi).ok_or(GuardFailure::Range)
}

/// Read source locations only when needed by a candidate.
fn property<'a>(
    slot: Capture,
    field: MatchProperty,
    source: &'a SourceBytes,
    file: &FileCoordinates<'a>,
    values: &'a CatalogValues,
) -> Result<GuardValue<'a>, GuardFailure> {
    let number = match field {
        MatchProperty::File => return Ok(GuardValue::Bytes(file.file.0.as_bytes().into())),
        MatchProperty::Text => {
            return Ok(GuardValue::Bytes(
                segment(source, slot.start, slot.end)?.into(),
            ));
        }
        MatchProperty::Fact(fact) => {
            let (_, _, value) = values
                .iter()
                .find(|(index, property, _)| *index == slot.slot && *property == fact)
                .ok_or(GuardFailure::Undefined)?;
            let category =
                |name: NameText<'static>| Ok(GuardValue::Bytes(name.0.as_bytes().into()));
            return match value {
                SyntaxValue::BindingState(state) => category((*state).into()),
                SyntaxValue::BindingAccess(access) => category((*access).into()),
                SyntaxValue::PatternStatus(status) => category((*status).into()),
                SyntaxValue::Absent | SyntaxValue::Items(_) => Err(GuardFailure::Undefined),
                SyntaxValue::Number(value) => Ok(GuardValue::Number((*value).into())),
                SyntaxValue::FloatOrder { key, precision } => Ok(GuardValue::Float(key, precision)),
                SyntaxValue::Expression(key) => Ok(GuardValue::Expression(key)),
                SyntaxValue::Text(text) => Ok(GuardValue::Bytes(text.as_bytes().into())),
            };
        }
        MatchProperty::FieldIndex => i64::from(u32::from(slot.field_index)),
        MatchProperty::Start => i64::from(slot.start),
        MatchProperty::End => i64::from(slot.end),
        MatchProperty::Line | MatchProperty::EndLine | MatchProperty::Column => {
            let position = if field == MatchProperty::EndLine {
                slot.end.saturating_sub(1).max(slot.start)
            } else {
                slot.start
            };
            let Ok(offset) = usize::try_from(position) else {
                return Err(GuardFailure::Undefined);
            };
            if offset > source.len() {
                return Err(GuardFailure::Undefined);
            }
            let starts = &file
                .starts
                .get_or_init(|| SourceLineOffsets::from(source))
                .0;
            let line = starts.partition_point(|start| *start <= offset);
            let value = if field == MatchProperty::Column {
                offset
                    - *starts
                        .get(line.checked_sub(1).ok_or(GuardFailure::Range)?)
                        .ok_or(GuardFailure::Range)?
                    + 1
            } else {
                line
            };
            let Ok(result) = i64::try_from(value) else {
                return Err(GuardFailure::Undefined);
            };
            result
        }
    };
    Ok(GuardValue::Number(number))
}

/// Undefined operations cannot satisfy a predicate, including inequality.
fn scalar<'lhs>(
    expr: &'lhs MatchValue,
    bindings: &[Capture],
    source: &'lhs SourceBytes,
    file: &FileCoordinates<'lhs>,
    values: &'lhs CatalogValues,
    maximum: Result<SignedValue, GuardFailure>,
) -> Result<GuardValue<'lhs>, GuardFailure> {
    let read = |index: Count| {
        bindings
            .get(usize::from(index))
            .ok_or(GuardFailure::Undefined)
    };
    match expr {
        MatchValue::Bytes(text) => Ok(GuardValue::Bytes(text.as_ref().as_bytes().into())),
        MatchValue::Path(_) => Err(GuardFailure::Undefined),
        MatchValue::Number(value) => Ok(GuardValue::Number(i64::from(*value))),
        MatchValue::Read(_, MatchProperty::File) => {
            Ok(GuardValue::Bytes(file.file.0.as_bytes().into()))
        }
        MatchValue::Read(index, field) => property(*read(*index)?, *field, source, file, values),
        MatchValue::Between(lhs, rhs) => Ok(GuardValue::Bytes(
            segment(source, read(*lhs)?.end, read(*rhs)?.start)?.into(),
        )),
        MatchValue::Maximum(_) | MatchValue::DistinctCount(_) | MatchValue::SameSet(..) => {
            Ok(GuardValue::Number(maximum?))
        }
        MatchValue::BitLength(input, base) => {
            let GuardValue::Bytes(digits) = scalar(input, bindings, source, file, values, maximum)?
            else {
                return Err(GuardFailure::Undefined);
            };
            let GuardValue::Number(base) = scalar(base, bindings, source, file, values, maximum)?
            else {
                return Err(GuardFailure::Undefined);
            };
            let Ok(base) = u32::try_from(base) else {
                return Err(GuardFailure::Undefined);
            };
            if !(2..=36).contains(&base) {
                return Err(GuardFailure::Undefined);
            }
            let Ok(text) = std::str::from_utf8(&digits) else {
                return Err(GuardFailure::Undefined);
            };
            let Ok(value) = u128::from_str_radix(&text.replace('_', Default::default()), base)
            else {
                return Err(GuardFailure::Undefined);
            };
            Ok(GuardValue::Number(i64::from(value.bit_width())))
        }
        MatchValue::StripSuffix(input, prefix) | MatchValue::StripPrefix(input, prefix) => {
            let GuardValue::Bytes(text) = scalar(input, bindings, source, file, values, maximum)?
            else {
                return Err(GuardFailure::Undefined);
            };
            let bytes = prefix.as_ref().as_bytes();
            Ok(GuardValue::Bytes(match text {
                Cow::Borrowed(text) => if matches!(expr, MatchValue::StripPrefix(..)) {
                    text.strip_prefix(bytes).ok_or(GuardFailure::Mismatch)?
                } else {
                    text.strip_suffix(bytes).ok_or(GuardFailure::Mismatch)?
                }
                .into(),
                Cow::Owned(text) => if matches!(expr, MatchValue::StripPrefix(..)) {
                    text.strip_prefix(bytes).ok_or(GuardFailure::Mismatch)?
                } else {
                    text.strip_suffix(bytes).ok_or(GuardFailure::Mismatch)?
                }
                .to_vec()
                .into(),
            }))
        }
        MatchValue::Add(left, right) | MatchValue::Subtract(left, right) => {
            let GuardValue::Number(lhs) = scalar(left, bindings, source, file, values, maximum)?
            else {
                return Err(GuardFailure::Undefined);
            };
            let GuardValue::Number(rhs) = scalar(right, bindings, source, file, values, maximum)?
            else {
                return Err(GuardFailure::Undefined);
            };
            Ok(GuardValue::Number(if matches!(expr, MatchValue::Add(..)) {
                lhs.checked_add(rhs).ok_or(GuardFailure::Undefined)?
            } else {
                lhs.checked_sub(rhs).ok_or(GuardFailure::Undefined)?
            }))
        }
    }
}

/// Evaluate an already type-checked comparison.
fn holds(
    guard: &Guard,
    bindings: &[Capture],
    source: &SourceBytes,
    file: &FileCoordinates<'_>,
    values: &CatalogValues,
    maximum: Result<SignedValue, GuardFailure>,
) -> Result<(), GuardFailure> {
    let test = &guard.condition;
    let left = scalar(&test.left, bindings, source, file, values, maximum)?;
    let right = scalar(&test.right, bindings, source, file, values, maximum)?;
    match ComparisonResult::try_from((guard, left, right))? {
        ComparisonResult::Satisfied => Ok(()),
        ComparisonResult::Unsatisfied => Err(GuardFailure::Mismatch),
    }
}

/// Copy only the selected source ranges, never the underlying source.
fn capture(
    code: &Continuation,
    node: SyntaxNode,
    end: Coordinate,
    bytes: &SourceBytes,
    rows: &mut Vec<Capture>,
) -> Result<(), WalkError> {
    rows.clear();
    let slot = match code.bind {
        CaptureMode::Project => Count(0),
        CaptureMode::Operand(index) => index,
        CaptureMode::Local => return Ok(()),
    };
    if let CaptureRange::Group(pattern) = &code.projection {
        for found in pattern.captures_iter(bytes) {
            let span = found.get(1).ok_or(WalkError::Library)?;
            rows.push(Capture {
                field_index: 0_u32.into(),
                slot,
                id: node.id,
                start: node.start
                    + u32::try_from(span.start()).map_err(|_error| WalkError::Library)?,
                end: node.start + u32::try_from(span.end()).map_err(|_error| WalkError::Library)?,
            });
        }
    } else {
        rows.push(Capture {
            field_index: 0_u32.into(),
            slot,
            id: node.id,
            start: node.start,
            end,
        });
    }
    Ok(())
}

/// The prefix back to the last newline contains only indentation.
fn line_head(prefix: &SourceBytes) -> Result<(), GuardFailure> {
    prefix
        .iter()
        .rev()
        .take_while(|&&byte| byte != b'\n')
        .all(u8::is_ascii_whitespace)
        .then_some(())
        .ok_or(GuardFailure::Mismatch)
}

/// Install roots, scopes and child triggers only for admitted terminals.
fn prepare_demand(program: &AnchorProgram, arena: &mut Arena) -> Result<(), WalkError> {
    let words = &arena.enabled.relevant;
    let active = words.iter().any(|bits| *bits != 0);
    let subscriptions = &mut arena.subscriptions;
    subscriptions.active = if active {
        SyntaxDemand::Resolve
    } else {
        SyntaxDemand::Skip
    };
    subscriptions.descend.clear();
    subscriptions
        .descend
        .extend(program.subtrees.iter().map(|row| {
            let GrammarBounds::Known(row) = row else {
                return subscriptions.active;
            };
            if row.states.iter().any(|word| {
                words
                    .get(word.index)
                    .is_some_and(|bits| bits & word.bits != 0)
            }) {
                SyntaxDemand::Resolve
            } else {
                SyntaxDemand::Skip
            }
        }));
    let relevant = |id: SourceIndex| {
        words
            .get(id / 64)
            .is_some_and(|bits| bits & (1 << (id % 64)) != 0)
    };
    subscriptions.demand.clear();
    subscriptions.demand.extend(
        program
            .enter
            .0
            .iter()
            .map(|branch| usize::from(branch.starts.iter().any(|state| relevant(state.0)))),
    );
    subscriptions.lexical = subscriptions
        .demand
        .iter()
        .zip(&program.enter.0)
        .enumerate()
        .filter(|(_, (count, branch))| branch.token == SyntaxDemand::Resolve && **count != 0)
        .fold(0, |bits, (index, _)| bits | (1 << (index % 64)));
    subscriptions
        .scopes
        .resize_with(program.scope_limit, Vec::new);
    for (scope, starts) in subscriptions.scopes.iter_mut().zip(&program.enter.0) {
        scope.clear();
        scope.extend(
            starts
                .scopes
                .iter()
                .filter(|(_, state)| relevant(state.0))
                .copied(),
        );
    }
    arena
        .enabled
        .demands
        .resize_with(program.demand_limit, Vec::new);
    for (demands, branch) in arena.enabled.demands.iter_mut().zip(&program.enter.0) {
        demands.clear();
        for state in branch.demands.iter().filter(|state| relevant(state.0)) {
            {
                let code = program.code.get(state.0).ok_or(WalkError::Library)?;
                if let Some((_, mask, tokens)) = demands
                    .iter_mut()
                    .find(|(required, _, _)| *required == code.required_kinds)
                {
                    *mask |= code.children;
                    *tokens |= code.tokens;
                } else {
                    demands.push((code.required_kinds, code.children, code.tokens));
                }
            }
        }
    }
    Ok(())
}
/// A state's local acceptance conditions at close.
fn accepted(seal: Seal, hold: &Witnesses) -> Result<(), GuardFailure> {
    match seal {
        Seal::Exists | Seal::First | Seal::Last => hold.count != 0,
        Seal::Absent => hold.count == 0,
        Seal::Count(number) => hold.count == usize::from(number),
        Seal::MoreThan(number) => hold.count > usize::from(number),
    }
    .then_some(())
    .ok_or(GuardFailure::Mismatch)
}

/// A nearest test stops at the first enclosing kind, including a failed predicate.
fn outstanding(
    program: &AnchorProgram,
    stack: &[AnchorFrame],
    code: &Continuation,
    waiting: &mut WaitingMatch,
    node: SyntaxNode,
) -> Result<ScopePhase, WalkError> {
    let mut outstanding = false;
    for (edge, hold) in code.edges.iter().zip(&mut waiting.active.edges) {
        if !matches!(
            edge.axis,
            Navigation::Ancestor | Navigation::Parent | Navigation::Nearest
        ) || hold.phase == ScopePhase::Closed
        {
            continue;
        }
        let target = program.code.get(edge.target.0).ok_or(WalkError::Library)?;
        if edge.axis == Navigation::Parent
            || (edge.axis == Navigation::Nearest && target.kinds.contains(&node.kind))
        {
            hold.phase = ScopePhase::Closed;
        } else {
            outstanding |= stack
                .iter()
                .any(|owner| target.kinds.contains(&owner.node.kind));
        }
    }
    Ok(if outstanding {
        ScopePhase::Local
    } else {
        ScopePhase::Closed
    })
}
/// Local witnesses must pass even when an outer predicate is not yet available.
#[inline]
fn satisfied(
    code: &Continuation,
    active: &LiveMatch,
    phase: ScopePhase,
) -> Result<(), GuardFailure> {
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
                || accepted(edge.seal, hold).is_ok()
        })
        .then_some(())
        .ok_or(GuardFailure::Mismatch)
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
