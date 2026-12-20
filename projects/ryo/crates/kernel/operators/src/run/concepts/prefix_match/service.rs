//! Per-element byte-slice resolution and condition evaluation for syntax prefix matchers.
use super::interface::PrefixMatchServicePort;
use super::types::{
    AnchorChoice, AnchorSource, ByteOutcome, ByteTest, ChildCountOutcome, ConditionInput,
    ConditionOutcome, EvalOutcome, FieldTest, GuardEvalCtx, OrdinalTest, SeedLookup, SeedStatus,
    SpanBytes,
};
use crate::compare::types::{Comparator, LiteralWord, PredicateOutcome};
use crate::file_resources::types::OpenFileBytes;
use crate::observation::interface::ObservationServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::prefix::types::{MatcherEvalStatus, MatcherFileState, PrefixEpoch};
use crate::prepare::concepts::prefix::constants::MAX_PATTERN_REGS;
use crate::prepare::concepts::prefix::types::FieldConstraint;
use crate::prepare::concepts::prefix::types::{
    BytePredicate, ChildCountSpec, FieldCondition, NodeCheck, PatternChildOrdinal, PatternCountLit,
    PatternGuard, PrefixAtom, PrefixCondition, PrefixExpr, PrefixPatternBytes, TreePattern,
};
use crate::run::types::{PrefixPassInput, TextCarriage};
use instrumentation::Instruments;
use ryo_symbols::lookup::types::TextBytes;
use ryo_table::table::types::{ByteSpan, Count, Position};
use ryo_tree::tree_lookup::interface::TreeLookupServicePort;
use ryo_tree::tree_read::types::{Element, FileColumns, Presence, SpanValidity, TokenText};

/// A source match distinguishes a missing span from a malformed one.
impl<'a> From<(ByteSpan, OpenFileBytes<'a>)> for SpanBytes<'a> {
    #[inline]
    fn from((range, source): (ByteSpan, OpenFileBytes<'a>)) -> Self {
        if range == ByteSpan::NO_SPAN {
            return SpanBytes::NoSpan;
        }
        let (Ok(start), Ok(end)) = (
            usize::try_from(u32::from(range.start)),
            usize::try_from(u32::from(range.end)),
        ) else {
            return SpanBytes::Invalid;
        };
        match <&[u8]>::from(source).get(start..end) {
            Some(bytes) => SpanBytes::Slice(bytes.into()),
            None => SpanBytes::Invalid,
        }
    }
}

/// Convert a predicate outcome into [`EvalOutcome`].
#[inline]
const fn outcome_from_match(matched: Presence) -> EvalOutcome {
    match matched {
        Presence::Present => EvalOutcome::Match,
        Presence::Absent => EvalOutcome::NoMatch,
    }
}

/// Evaluate one [`PrefixAtom`] against pre-extracted kind/text/span values.
#[inline]
fn eval_atom(
    atom: &PrefixAtom,
    predicates: &[BytePredicate],
    kind_word: LiteralWord,
    text: Option<TextBytes<'_>>,
    span: SpanBytes<'_>,
) -> EvalOutcome {
    match atom {
        PrefixAtom::Text(id) | PrefixAtom::NotText(id) => {
            let Some(bytes) = text else {
                return EvalOutcome::Fallback;
            };
            let Some(pred) = predicates.get(usize::try_from(id.0).unwrap_or(usize::MAX)) else {
                return EvalOutcome::Fallback;
            };
            let holds = ByteOutcome::from(ByteTest(pred, bytes)).0 == PredicateOutcome::Holds;
            let want = matches!(atom, PrefixAtom::Text(_));
            outcome_from_match(if holds == want {
                Presence::Present
            } else {
                Presence::Absent
            })
        }
        PrefixAtom::SpanRegex(id) => match span {
            SpanBytes::Invalid => EvalOutcome::Fallback,
            SpanBytes::NoSpan => EvalOutcome::NoMatch,
            SpanBytes::Slice(bytes) => {
                let Some(pred) = predicates.get(usize::try_from(id.0).unwrap_or(usize::MAX)) else {
                    return EvalOutcome::Fallback;
                };
                if ByteOutcome::from(ByteTest(pred, bytes)).0 == PredicateOutcome::Holds {
                    EvalOutcome::Match
                } else {
                    EvalOutcome::NoMatch
                }
            }
        },
        PrefixAtom::KindEq(word) => outcome_from_match(if kind_word == *word {
            Presence::Present
        } else {
            Presence::Absent
        }),
        PrefixAtom::KindNe(word) => outcome_from_match(if kind_word == *word {
            Presence::Absent
        } else {
            Presence::Present
        }),
        PrefixAtom::KindIn(words) => {
            outcome_from_match(if words.binary_search(&kind_word).is_ok() {
                Presence::Present
            } else {
                Presence::Absent
            })
        }
        PrefixAtom::KindNotIn(words) => {
            outcome_from_match(if words.binary_search(&kind_word).is_err() {
                Presence::Present
            } else {
                Presence::Absent
            })
        }
    }
}

/// Recursively evaluate a [`PrefixExpr`] tree.
fn eval_expr(
    expr: &PrefixExpr,
    predicates: &[BytePredicate],
    kind_word: LiteralWord,
    text: Option<TextBytes<'_>>,
    span: SpanBytes<'_>,
) -> EvalOutcome {
    match expr {
        PrefixExpr::Atom(atom) => eval_atom(atom, predicates, kind_word, text, span),
        PrefixExpr::Not(inner) => match eval_expr(inner, predicates, kind_word, text, span) {
            EvalOutcome::Match => EvalOutcome::NoMatch,
            EvalOutcome::NoMatch => EvalOutcome::Match,
            EvalOutcome::Fallback => EvalOutcome::Fallback,
        },
        PrefixExpr::And(items) => {
            for item in items {
                match eval_expr(item, predicates, kind_word, text, span) {
                    EvalOutcome::Match => {}
                    other @ (EvalOutcome::NoMatch | EvalOutcome::Fallback) => return other,
                }
            }
            EvalOutcome::Match
        }
        PrefixExpr::Or(items) => {
            for item in items {
                match eval_expr(item, predicates, kind_word, text, span) {
                    EvalOutcome::NoMatch => {}
                    other @ (EvalOutcome::Match | EvalOutcome::Fallback) => return other,
                }
            }
            EvalOutcome::NoMatch
        }
    }
}

impl From<ConditionInput<'_>> for ConditionOutcome {
    #[inline]
    fn from(input: ConditionInput<'_>) -> Self {
        let ConditionInput {
            cond,
            predicates,
            kind_word,
            text,
            span,
        } = input;
        // Invalid spans affect only predicates that actually read text. Other
        // lookup failures require the full evaluator even for a kind-only test.
        let text = match text {
            Ok(bytes) => Some(*bytes),
            Err(OperatorFault::InvalidSpan) => None,
            Err(_) => return Self(EvalOutcome::Fallback),
        };
        Self(match cond {
            PrefixCondition::Always => EvalOutcome::Match,
            PrefixCondition::All(atoms) => {
                for atom in atoms {
                    match eval_atom(atom, predicates, kind_word, text, span) {
                        EvalOutcome::Match => {}
                        other @ (EvalOutcome::NoMatch | EvalOutcome::Fallback) => {
                            return Self(other);
                        }
                    }
                }
                EvalOutcome::Match
            }
            PrefixCondition::Tree(expr) => eval_expr(expr, predicates, kind_word, text, span),
        })
    }
}

impl From<FieldTest<'_>> for Presence {
    #[inline]
    fn from(FieldTest(cond, field_code, field_words): FieldTest<'_>) -> Self {
        let idx = usize::from(u16::from(field_code));
        let Some(&word) = field_words.get(idx) else {
            return match cond {
                FieldCondition::Positive { matches_empty, .. }
                | FieldCondition::Negative { matches_empty, .. } => *matches_empty,
            };
        };
        let target = LiteralWord(u64::from(word));
        match cond {
            FieldCondition::Positive { words, .. } => {
                let found = if words.len() <= 8 {
                    words.contains(&target)
                } else {
                    words.binary_search(&target).is_ok()
                };
                if found {
                    Presence::Present
                } else {
                    Presence::Absent
                }
            }
            FieldCondition::Negative { words, .. } => {
                let excluded = if words.len() <= 8 {
                    words.contains(&target)
                } else {
                    words.binary_search(&target).is_ok()
                };
                if excluded {
                    Presence::Absent
                } else {
                    Presence::Present
                }
            }
        }
    }
}

impl From<OrdinalTest> for Presence {
    #[inline]
    fn from(OrdinalTest(lhs, rhs, op): OrdinalTest) -> Self {
        let holds = match op {
            Comparator::Equal => lhs.0 == rhs.0,
            Comparator::NotEqual => lhs.0 != rhs.0,
            Comparator::Less => lhs.0 < rhs.0,
            Comparator::LessOrEqual => lhs.0 <= rhs.0,
            Comparator::Greater => lhs.0 > rhs.0,
            Comparator::GreaterOrEqual => lhs.0 >= rhs.0,
        };
        if holds {
            Presence::Present
        } else {
            Presence::Absent
        }
    }
}

impl From<ByteTest<'_>> for ByteOutcome {
    #[inline]
    fn from(ByteTest(pred, text): ByteTest<'_>) -> Self {
        let bytes: &[u8] = text.into();
        let matched = match pred {
            BytePredicate::Eq(target) => bytes == target.0.as_ref(),
            BytePredicate::Ne(target) => bytes != target.0.as_ref(),
            BytePredicate::InSet(set) => in_byte_set(set, text) == Presence::Present,
            BytePredicate::NotInSet(set) => in_byte_set(set, text) == Presence::Absent,
            BytePredicate::StartsWith(prefix) => bytes.starts_with(prefix.0.as_ref()),
            BytePredicate::EndsWith(suffix) => bytes.ends_with(suffix.0.as_ref()),
            BytePredicate::Regex(regex) => regex.is_match(bytes),
            BytePredicate::Glob(program) => {
                return Self(PredicateOutcome::from((program, text)));
            }
        };
        Self(if matched {
            PredicateOutcome::Holds
        } else {
            PredicateOutcome::Fails
        })
    }
}

/// Check membership of `text` in a sorted unique byte-slice set.
#[inline]
fn in_byte_set(set: &[PrefixPatternBytes], text: TextBytes<'_>) -> Presence {
    let bytes: &[u8] = text.into();
    let found = if set.len() <= 8 {
        set.iter().any(|item| item.0.as_ref() == bytes)
    } else {
        set.binary_search_by(|item| item.0.as_ref().cmp(bytes))
            .is_ok()
    };
    if found {
        Presence::Present
    } else {
        Presence::Absent
    }
}

impl From<SeedLookup<'_>> for SeedStatus {
    #[inline]
    fn from(lookup: SeedLookup<'_>) -> Self {
        let SeedLookup {
            node,
            states,
            file_epoch,
            is_own,
        } = lookup;
        let Some(seed_mid) = node.seed else {
            return SeedStatus::Unavailable;
        };
        let Some(&st) = states.get(usize::try_from(seed_mid.0).unwrap_or(usize::MAX)) else {
            return SeedStatus::Unavailable;
        };
        if st.epoch != file_epoch {
            return SeedStatus::Unavailable;
        }
        match (st.status, is_own) {
            (MatcherEvalStatus::EmptyOwn, Presence::Present)
            | (MatcherEvalStatus::EmptyWhole, Presence::Absent) => SeedStatus::Empty,
            (MatcherEvalStatus::HitsOwn, Presence::Present)
            | (MatcherEvalStatus::HitsWhole, Presence::Absent) => {
                SeedStatus::Hits(st.hit_start, st.hit_end)
            }
            _ => SeedStatus::Unavailable,
        }
    }
}

/// Compare a signed 64-bit child count against a literal using `op`.
#[inline]
const fn eval_count_cmp(lhs: PatternCountLit, rhs: PatternCountLit, op: Comparator) -> Presence {
    let holds = match op {
        Comparator::Equal => lhs.0 == rhs.0,
        Comparator::NotEqual => lhs.0 != rhs.0,
        Comparator::Less => lhs.0 < rhs.0,
        Comparator::LessOrEqual => lhs.0 <= rhs.0,
        Comparator::Greater => lhs.0 > rhs.0,
        Comparator::GreaterOrEqual => lhs.0 >= rhs.0,
    };
    if holds {
        Presence::Present
    } else {
        Presence::Absent
    }
}

/// Checks syntax predicates and chooses anchors.
#[derive(Clone)]
pub(super) struct PrefixMatchService<I, T> {
    /// Worker recorder.
    instruments: I,
    /// Syntax lookup selected for this worker.
    reader: T,
}
impl<I, T> PrefixMatchService<I, T>
where
    I: Instruments,
{
    /// Install the recorder and collaborators before any file is scanned.
    pub(super) const fn new(instruments: I, reader: T) -> Self {
        Self {
            instruments,
            reader,
        }
    }
}

impl<I: Instruments, T: TreeLookupServicePort> ObservationServicePort for PrefixMatchService<I, T> {
    type Kit = I;
    fn operation_observer(&self) -> &I {
        &self.instruments
    }
}

impl<I: Instruments, T: TreeLookupServicePort> PrefixMatchServicePort for PrefixMatchService<I, T> {
    fn select_rarest_anchor<'a>(
        &self,
        pattern: &'a TreePattern,
        states: &[MatcherFileState],
        file_epoch: PrefixEpoch,
        is_own: Presence,
        postings: &[Count],
    ) -> Result<AnchorChoice<'a>, OperatorFault> {
        self.operation_observer().measure(
            concat!(module_path!(), stringify!(::select_rarest_anchor)).into(),
            || {
                let mut best: Option<AnchorChoice<'a>> = None;
                for plan in &pattern.anchors {
                    let node = pattern
                        .nodes
                        .get(usize::from(plan.anchor.0))
                        .ok_or(OperatorFault::WrongBinding)?;
                    let (count, source) = match SeedStatus::from(SeedLookup {
                        node,
                        states,
                        file_epoch,
                        is_own,
                    }) {
                        SeedStatus::Empty => {
                            return Ok(AnchorChoice {
                                plan,
                                count: Count::from(0_usize),
                                source: AnchorSource::Empty,
                            });
                        }
                        SeedStatus::Hits(start, end) => {
                            let len = usize::try_from(end.0.saturating_sub(start.0))
                                .unwrap_or(usize::MAX);
                            (Count::from(len), AnchorSource::SeedSlice(start, end))
                        }
                        SeedStatus::Unavailable => (
                            *postings
                                .get(usize::from(plan.anchor.0))
                                .ok_or(OperatorFault::WrongBinding)?,
                            AnchorSource::KindCodes,
                        ),
                    };
                    if usize::from(count) == 0 {
                        return Ok(AnchorChoice {
                            plan,
                            count: Count::from(0_usize),
                            source: AnchorSource::Empty,
                        });
                    }
                    match &best {
                        None => {
                            best = Some(AnchorChoice {
                                plan,
                                count,
                                source,
                            });
                        }
                        Some(prev)
                            if (usize::from(count), plan.branch_weight)
                                < (usize::from(prev.count), prev.plan.branch_weight) =>
                        {
                            best = Some(AnchorChoice {
                                plan,
                                count,
                                source,
                            });
                        }
                        Some(_) => {}
                    }
                }
                best.ok_or(OperatorFault::WrongBinding)
            },
        )
    }
    type Reader = T;
    /// Resolve syntax positions through the reader selected by the worker.
    fn reader(&self) -> &T {
        &self.reader
    }
    /// Evaluate all pairwise, ordinal, and child-count guards on the fully bound `regs`.
    fn eval_pattern_guards(
        &self,
        ctx: &GuardEvalCtx<'_>,
        guards: &[PatternGuard],
        child_counts: &[ChildCountSpec],
        regs: &[Position; MAX_PATTERN_REGS],
    ) -> EvalOutcome {
        let tree = ctx.input.tree;
        for guard in guards {
            let holds = match *guard {
                PatternGuard::RegNe(lhs, rhs) => {
                    regs.get(usize::from(lhs.0)) != regs.get(usize::from(rhs.0))
                }
                PatternGuard::OrdinalCmp(lhs, rhs, op) => {
                    let (Some(&lp), Some(&rp)) =
                        (regs.get(usize::from(lhs.0)), regs.get(usize::from(rhs.0)))
                    else {
                        return EvalOutcome::NoMatch;
                    };
                    Presence::from(OrdinalTest(
                        PatternChildOrdinal(u32::from(Element::from((tree, lp)).ordinal)),
                        PatternChildOrdinal(u32::from(Element::from((tree, rp)).ordinal)),
                        op,
                    )) == Presence::Present
                }
                PatternGuard::OrdinalLit(reg, op, lit) => {
                    let Some(&pos) = regs.get(usize::from(reg.0)) else {
                        return EvalOutcome::NoMatch;
                    };
                    Presence::from(OrdinalTest(
                        PatternChildOrdinal(u32::from(Element::from((tree, pos)).ordinal)),
                        lit,
                        op,
                    )) == Presence::Present
                }
                PatternGuard::ChildCountLit(reg, idx, op, lit) => {
                    let (Some(&pos), Some(spec)) = (
                        regs.get(usize::from(reg.0)),
                        child_counts.get(usize::from(idx.0)),
                    ) else {
                        return EvalOutcome::Fallback;
                    };
                    match self.count_matching_children(ctx, pos, spec) {
                        ChildCountOutcome::Fallback => return EvalOutcome::Fallback,
                        ChildCountOutcome::Count(cnt) => {
                            let Ok(signed) = i64::try_from(usize::from(cnt)) else {
                                return EvalOutcome::Fallback;
                            };
                            eval_count_cmp(PatternCountLit(signed), lit, op) == Presence::Present
                        }
                    }
                }
            };
            if !holds {
                return EvalOutcome::NoMatch;
            }
        }
        EvalOutcome::Match
    }
    /// Count visible direct children of `parent` satisfying `spec` under `ctx`.
    fn count_matching_children(
        &self,
        ctx: &GuardEvalCtx<'_>,
        parent: Position,
        spec: &ChildCountSpec,
    ) -> ChildCountOutcome {
        let tree = ctx.input.tree;
        let mut count = 0_usize;
        let mut check_child = |child: Position| -> Result<(), ()> {
            for guard in &spec.child_ordinals {
                if Presence::from(OrdinalTest(
                    PatternChildOrdinal(u32::from(Element::from((tree, child)).ordinal)),
                    guard.ordinal,
                    guard.op,
                )) == Presence::Absent
                {
                    return Ok(());
                }
            }
            match self.eval_node_check(ctx.input, &spec.child_check, ctx.predicates, child) {
                EvalOutcome::Fallback => Err(()),
                EvalOutcome::NoMatch => Ok(()),
                EvalOutcome::Match => {
                    count += 1;
                    Ok(())
                }
            }
        };
        if ctx.has_embedded == Presence::Present && ctx.is_own == Presence::Absent {
            for child in self.reader.child_rows(tree, parent) {
                if u32::from(child) != 0 && child < ctx.limit && check_child(child).is_err() {
                    return ChildCountOutcome::Fallback;
                }
            }
        } else {
            for &child in Element::from((tree, parent)).children {
                if u32::from(child) != 0
                    && child < ctx.limit
                    && child != parent
                    && Element::from((tree, child)).parent == parent
                    && check_child(child).is_err()
                {
                    return ChildCountOutcome::Fallback;
                }
            }
        }
        ChildCountOutcome::Count(count.into())
    }
    /// Evaluate a complete [`NodeCheck`] on tree position `pos` with zero dictionary interning.
    #[inline]
    fn eval_node_check(
        &self,
        file: &PrefixPassInput<'_>,
        check: &NodeCheck,
        predicates: &[BytePredicate],
        pos: Position,
    ) -> EvalOutcome {
        if check.must_have_parent == Presence::Present
            && (u32::from(pos) == 0 || Element::from((file.tree, pos)).parent == pos)
        {
            return EvalOutcome::NoMatch;
        }
        if FieldConstraint::from(&check.field) != FieldConstraint::Always
            && Presence::from(FieldTest(
                &check.field,
                Element::from((file.tree, pos)).field,
                file.field_words,
            )) == Presence::Absent
        {
            return EvalOutcome::NoMatch;
        }
        let kind_code = usize::from(u16::from(Element::from((file.tree, pos)).kind));
        let Some(&raw_kind_word) = file.kind_words.get(kind_code) else {
            return EvalOutcome::Fallback;
        };
        let kind_word = LiteralWord(u64::from(raw_kind_word));
        if !check.required_kinds.is_empty() {
            let matched = if check.required_kinds.len() <= 8 {
                check.required_kinds.contains(&kind_word)
            } else {
                check.required_kinds.binary_search(&kind_word).is_ok()
            };
            if !matched {
                return EvalOutcome::NoMatch;
            }
        }
        let text = if check.needs_text == Presence::Present
            || check.reads_base_text == Presence::Present
        {
            let carriage = file
                .text_kinds
                .get(kind_code)
                .copied()
                .unwrap_or(TextCarriage::Omitted);
            let resolved = self.resolve_text(file.tree, file.source, pos, carriage);
            if check.reads_base_text == Presence::Present && resolved.is_err() {
                return EvalOutcome::Fallback;
            }
            resolved
        } else {
            Ok(TextBytes::from([].as_slice()))
        };
        let span = if check.needs_span == Presence::Present {
            SpanBytes::from((Element::from((file.tree, pos)).span, file.source))
        } else {
            SpanBytes::NoSpan
        };
        ConditionOutcome::from(ConditionInput {
            cond: &check.condition,
            predicates,
            kind_word,
            text: &text,
            span,
        })
        .0
    }
    /// Check that a text-carrying token has either a decoded value or an in-bounds span.
    fn validate_text_span(
        &self,
        tree: &FileColumns,
        source: OpenFileBytes<'_>,
        text_kinds: &[TextCarriage],
        at: Position,
    ) -> Result<(), OperatorFault> {
        let kind = Element::from((tree, at)).kind;
        if text_kinds.get(usize::from(u16::from(kind))) == Some(&TextCarriage::Carries)
            && SpanValidity::from((
                tree,
                kind,
                Count::from(<&[u8]>::from(source).len()),
                Presence::Absent,
            ))
            .invalid_text
                == Presence::Present
            && self
                .resolve_text(tree, source, at, TextCarriage::Carries)
                .is_err()
        {
            return Err(OperatorFault::InvalidSpan);
        }
        Ok(())
    }
    /// Extract element `text` bytes matching `native_tables::native_word`.
    #[inline]
    fn resolve_text<'file>(
        &self,
        tree: &'file FileColumns,
        source: OpenFileBytes<'file>,
        pos: Position,
        carriage: TextCarriage,
    ) -> Result<TextBytes<'file>, OperatorFault> {
        if carriage != TextCarriage::Carries {
            return Ok([].as_slice().into());
        }
        match self.reader.decoded_of(tree, pos) {
            TokenText::Decoded(text) => Ok(<&str>::from(text).as_bytes().into()),
            TokenText::AsWritten => {
                let range = Element::from((tree, pos)).span;
                let Ok(start) = usize::try_from(u32::from(range.start)) else {
                    return Err(OperatorFault::InvalidSpan);
                };
                let Ok(end) = usize::try_from(u32::from(range.end)) else {
                    return Err(OperatorFault::InvalidSpan);
                };
                <&[u8]>::from(source)
                    .get(start..end)
                    .map(TextBytes::from)
                    .ok_or(OperatorFault::InvalidSpan)
            }
        }
    }
}
