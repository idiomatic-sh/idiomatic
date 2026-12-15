//! Per-element byte-slice resolution and condition evaluation for syntax prefix matchers.

use super::types::{AnchorChoice, AnchorSource, SeedStatus};
use crate::compare::types::{Comparator, LiteralWord, PredicateOutcome};
use crate::prepare::concepts::prefix::constants::MAX_PATTERN_REGS;
use crate::prepare::concepts::prefix::types::PrefixPatternBytes;
use crate::prepare::concepts::prefix::types::{
    BytePredicate, ChildCountSpec, FieldCondition, NodeCheck, PatternChildOrdinal, PatternCountLit,
    PatternGuard, PrefixAtom, PrefixCondition, PrefixExpr, PrefixMatcherId, PrefixReg, TreePattern,
};
use crate::prepare::concepts::prefix_fields::service::field_is_always;
use crate::run::concepts::prefix::types::{MatcherEvalStatus, MatcherFileState, PrefixEpoch};
use crate::run::concepts::resources::types::OpenFileBytes;
use crate::run::types::PrefixPassInput;
use crate::run::types::TextCarriage;
use ryo_symbols::lookup::types::TextBytes;
use ryo_table::table::types::{CellWord, Count, Position};
use ryo_tree::tree_read::types::{FieldCode, Presence, TokenText};

/// Outcome of evaluating a [`PrefixCondition`] against one tree element.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EvalOutcome {
    /// Element satisfied the predicate.
    Match,
    /// Element failed the predicate.
    NoMatch,
    /// Out-of-bounds span encountered; delegate this matcher to `RunService`.
    Fallback,
}

/// Decoded raw source byte slice for `SourceMatches` span inspection.
#[derive(Clone, Copy)]
pub(crate) enum SpanBytes<'a> {
    /// Valid `&source[start..end]` slice.
    Slice(TextBytes<'a>),
    /// `ryo_table::table::types::ByteSpan::NO_SPAN` sentinel skipped without faulting by `SourceMatches`.
    NoSpan,
    /// Out-of-bounds span that faults with `InvalidSourceMatchSpan`.
    Invalid,
}

/// Extract raw source span bytes for `SourceMatches` (`NoSpan` skipped, `Invalid` triggers fallback).
#[inline]
pub(crate) fn resolve_span<'a>(
    tree: &ryo_tree::tree_read::types::FileColumns,
    source: OpenFileBytes<'a>,
    pos: Position,
) -> SpanBytes<'a> {
    let range = ryo_tree::tree_read::types::Element::from((tree, pos)).span;
    if range == ryo_table::table::types::ByteSpan::NO_SPAN {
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
            let holds = eval_predicate(pred, bytes) == PredicateOutcome::Holds;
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
                if eval_predicate(pred, bytes) == PredicateOutcome::Holds {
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

/// Evaluate a [`PrefixCondition`] for one tree element.
#[inline]
pub(crate) fn eval_condition(
    cond: &PrefixCondition,
    predicates: &[BytePredicate],
    kind_word: LiteralWord,
    text: Option<TextBytes<'_>>,
    span: SpanBytes<'_>,
) -> EvalOutcome {
    match cond {
        PrefixCondition::Always => EvalOutcome::Match,
        PrefixCondition::All(atoms) => {
            for atom in atoms {
                match eval_atom(atom, predicates, kind_word, text, span) {
                    EvalOutcome::Match => {}
                    other @ (EvalOutcome::NoMatch | EvalOutcome::Fallback) => return other,
                }
            }
            EvalOutcome::Match
        }
        PrefixCondition::Tree(expr) => eval_expr(expr, predicates, kind_word, text, span),
    }
}

/// Evaluate a [`FieldCondition`] against `field_code` using `field_words` (`NO_FIELD` uses `matches_empty`).
#[inline]
pub(crate) fn eval_field_condition(
    cond: &FieldCondition,
    field_code: FieldCode,
    field_words: &[CellWord],
) -> Presence {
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

/// Evaluate a child ordinal comparison (`lhs <op> rhs`).
#[inline]
pub(crate) const fn eval_ordinal_cmp(
    lhs: PatternChildOrdinal,
    rhs: PatternChildOrdinal,
    op: Comparator,
) -> Presence {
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

/// Compare a signed 64-bit child count against a literal using `op`.
#[inline]
pub(crate) const fn eval_count_cmp(
    lhs: PatternCountLit,
    rhs: PatternCountLit,
    op: Comparator,
) -> Presence {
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

/// Result of counting matching direct children for a [`ChildCountSpec`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ChildCountOutcome {
    /// Counted every matching direct child cleanly.
    Count(Count),
    /// Invalid span encountered; delegate matcher to `RunService`.
    Fallback,
}

/// Bundled tree-extent context passed to child-count and pattern-guard evaluators.
pub(crate) struct GuardEvalCtx<'a, T: ryo_tree::tree_lookup::interface::TreeLookupServicePort> {
    /// Compiled byte predicates shared across the program.
    pub predicates: &'a [BytePredicate],
    /// Current file tree, source bytes, and kind-word tables.
    pub input: &'a Scan<'a, T>,
    /// Whether the walk extent is restricted to the host file's own nodes.
    pub is_own: Presence,
    /// Upper position bound for visible tree nodes.
    pub limit: Position,
    /// Whether the file tree carries embedded subtrees.
    pub has_embedded: Presence,
}

/// Evaluate one [`BytePredicate`] directly against a raw byte slice (zero dictionary interning).
#[inline]
pub(crate) fn eval_predicate(pred: &BytePredicate, text: TextBytes<'_>) -> PredicateOutcome {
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
            return crate::compare::concepts::glob_matching::service::holds(program, text);
        }
    };
    if matched {
        PredicateOutcome::Holds
    } else {
        PredicateOutcome::Fails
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

/// Read the per-file status of an optional `SingleNode` seed matcher for `is_own`.
#[inline]
pub(crate) fn inspect_seed(
    seed: Option<PrefixMatcherId>,
    states: &[MatcherFileState],
    file_epoch: PrefixEpoch,
    is_own: Presence,
) -> SeedStatus {
    let Some(seed_mid) = seed else {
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

impl<Owner: crate::operator_catalog::concepts::observation::interface::OperationInstruments>
    super::interface::AnchorSelection for Owner
{
    fn select_rarest_anchor<'a>(
        &self,
        pattern: &'a TreePattern,
        states: &[MatcherFileState],
        file_epoch: PrefixEpoch,
        is_own: Presence,
        postings: impl Fn(PrefixReg) -> Count,
    ) -> Option<AnchorChoice<'a>> {
        use instrumentation::Instruments as _;
        self.operation_observer().measure(
            concat!(module_path!(), stringify!(::select_rarest_anchor)).into(),
            || {
                let mut best: Option<AnchorChoice<'a>> = None;
                for plan in &pattern.anchors {
                    let node = pattern.nodes.get(usize::from(plan.anchor.0))?;
                    let (count, source) = match inspect_seed(node.seed, states, file_epoch, is_own)
                    {
                        SeedStatus::Empty => {
                            return Some(AnchorChoice {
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
                        SeedStatus::Unavailable => (postings(plan.anchor), AnchorSource::KindCodes),
                    };
                    if usize::from(count) == 0 {
                        return Some(AnchorChoice {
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
                best
            },
        )
    }
}

impl<T: ryo_tree::tree_lookup::interface::TreeLookupServicePort> GuardEvalCtx<'_, T> {
    /// Evaluate all pairwise, ordinal, and child-count guards on the fully bound `regs`.
    pub(crate) fn eval_pattern_guards(
        &self,
        guards: &[PatternGuard],
        child_counts: &[ChildCountSpec],
        regs: &[Position; MAX_PATTERN_REGS],
    ) -> EvalOutcome {
        let tree = self.input.file.tree;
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
                    eval_ordinal_cmp(
                        PatternChildOrdinal(u32::from(
                            ryo_tree::tree_read::types::Element::from((tree, lp)).ordinal,
                        )),
                        PatternChildOrdinal(u32::from(
                            ryo_tree::tree_read::types::Element::from((tree, rp)).ordinal,
                        )),
                        op,
                    ) == Presence::Present
                }
                PatternGuard::OrdinalLit(reg, op, lit) => {
                    let Some(&pos) = regs.get(usize::from(reg.0)) else {
                        return EvalOutcome::NoMatch;
                    };
                    eval_ordinal_cmp(
                        PatternChildOrdinal(u32::from(
                            ryo_tree::tree_read::types::Element::from((tree, pos)).ordinal,
                        )),
                        lit,
                        op,
                    ) == Presence::Present
                }
                PatternGuard::ChildCountLit(reg, idx, op, lit) => {
                    let (Some(&pos), Some(spec)) = (
                        regs.get(usize::from(reg.0)),
                        child_counts.get(usize::from(idx.0)),
                    ) else {
                        return EvalOutcome::Fallback;
                    };
                    match self.count_matching_children(pos, spec) {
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
    pub(crate) fn count_matching_children(
        &self,
        parent: Position,
        spec: &ChildCountSpec,
    ) -> ChildCountOutcome {
        let tree = self.input.file.tree;
        let mut count = 0_usize;
        let mut check_child = |child: Position| -> Result<(), ()> {
            for guard in &spec.child_ordinals {
                if eval_ordinal_cmp(
                    PatternChildOrdinal(u32::from(
                        ryo_tree::tree_read::types::Element::from((tree, child)).ordinal,
                    )),
                    guard.ordinal,
                    guard.op,
                ) == Presence::Absent
                {
                    return Ok(());
                }
            }
            match self
                .input
                .eval_node_check(&spec.child_check, self.predicates, child)
            {
                EvalOutcome::Fallback => Err(()),
                EvalOutcome::NoMatch => Ok(()),
                EvalOutcome::Match => {
                    count += 1;
                    Ok(())
                }
            }
        };
        if self.has_embedded == Presence::Present && self.is_own == Presence::Absent {
            for child in self.input.reader.child_rows(tree, parent) {
                if u32::from(child) != 0 && child < self.limit && check_child(child).is_err() {
                    return ChildCountOutcome::Fallback;
                }
            }
        } else {
            for &child in ryo_tree::tree_read::types::Element::from((tree, parent)).children {
                if u32::from(child) != 0
                    && child < self.limit
                    && child != parent
                    && ryo_tree::tree_read::types::Element::from((tree, child)).parent == parent
                    && check_child(child).is_err()
                {
                    return ChildCountOutcome::Fallback;
                }
            }
        }
        ChildCountOutcome::Count(count.into())
    }
}

impl<'a, T: ryo_tree::tree_lookup::interface::TreeLookupServicePort> Scan<'a, T> {
    /// Bind a file to the worker's syntax lookup.
    pub(crate) const fn new(reader: &'a T, file: &'a PrefixPassInput<'a>) -> Self {
        Self { reader, file }
    }

    /// Evaluate a complete [`NodeCheck`] on tree position `pos` with zero dictionary interning.
    #[inline]
    pub(crate) fn eval_node_check(
        &self,
        check: &NodeCheck,
        predicates: &[BytePredicate],
        pos: Position,
    ) -> EvalOutcome {
        if check.must_have_parent == Presence::Present
            && (u32::from(pos) == 0
                || ryo_tree::tree_read::types::Element::from((self.file.tree, pos)).parent == pos)
        {
            return EvalOutcome::NoMatch;
        }
        if field_is_always(&check.field) == Presence::Absent
            && eval_field_condition(
                &check.field,
                ryo_tree::tree_read::types::Element::from((self.file.tree, pos)).field,
                self.file.field_words,
            ) == Presence::Absent
        {
            return EvalOutcome::NoMatch;
        }
        let kind_code = usize::from(u16::from(
            ryo_tree::tree_read::types::Element::from((self.file.tree, pos)).kind,
        ));
        let Some(&raw_kind_word) = self.file.kind_words.get(kind_code) else {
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
            let carriage = self
                .file
                .text_kinds
                .get(kind_code)
                .copied()
                .unwrap_or(TextCarriage::Omitted);
            let resolved = TokenReader(self.reader).resolve_text(
                self.file.tree,
                self.file.source,
                pos,
                carriage,
            );
            if check.reads_base_text == Presence::Present && resolved.is_none() {
                return EvalOutcome::Fallback;
            }
            resolved
        } else {
            Some(TextBytes::from([].as_slice()))
        };
        let span = if check.needs_span == Presence::Present {
            resolve_span(self.file.tree, self.file.source, pos)
        } else {
            SpanBytes::NoSpan
        };
        eval_condition(&check.condition, predicates, kind_word, text, span)
    }
}

/// Token text resolution using the worker's selected lookup.
pub(crate) struct TokenReader<'a, T>(pub(crate) &'a T);

impl<T: ryo_tree::tree_lookup::interface::TreeLookupServicePort> TokenReader<'_, T> {
    /// Check that a text-carrying token has either a decoded value or an in-bounds span.
    pub(crate) fn validate_text_span(
        &self,
        tree: &ryo_tree::tree_read::types::FileColumns,
        source: OpenFileBytes<'_>,
        text_kinds: &[TextCarriage],
        at: Position,
    ) -> Result<(), crate::operator_catalog::errors::OperatorFault> {
        let kind = usize::from(u16::from(
            ryo_tree::tree_read::types::Element::from((tree, at)).kind,
        ));
        if text_kinds.get(kind) == Some(&TextCarriage::Carries)
            && self
                .resolve_text(tree, source, at, TextCarriage::Carries)
                .is_none()
        {
            return Err(crate::operator_catalog::errors::OperatorFault::InvalidSpan);
        }
        Ok(())
    }
    /// Extract element `text` bytes matching `native_tables::native_word` (`None` on out-of-bounds span).
    #[inline]
    pub(crate) fn resolve_text<'a>(
        &self,
        tree: &'a ryo_tree::tree_read::types::FileColumns,
        source: OpenFileBytes<'a>,
        pos: Position,
        carriage: TextCarriage,
    ) -> Option<TextBytes<'a>> {
        if carriage != TextCarriage::Carries {
            return Some([].as_slice().into());
        }
        match self.0.decoded_of(tree, pos) {
            TokenText::Decoded(text) => Some(<&str>::from(text).as_bytes().into()),
            TokenText::AsWritten => {
                let range = ryo_tree::tree_read::types::Element::from((tree, pos)).span;
                let Ok(start) = usize::try_from(u32::from(range.start)) else {
                    return None;
                };
                let Ok(end) = usize::try_from(u32::from(range.end)) else {
                    return None;
                };
                <&[u8]>::from(source).get(start..end).map(TextBytes::from)
            }
        }
    }
}

/// Lookup and borrowed data bound for one pass.
pub(crate) struct Scan<'a, T> {
    /// Reader owned by the syntax scan.
    pub(crate) reader: &'a T,
    /// File-local input.
    pub(crate) file: &'a PrefixPassInput<'a>,
}
