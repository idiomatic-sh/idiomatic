//! Per-element byte-slice resolution and condition evaluation for syntax prefix matchers.

use crate::compare::types::{Comparator, LiteralWord, PredicateOutcome};
use crate::prepare::concepts::prefix::types::{
    BytePredicate, FieldCondition, NodeCheck, PatternChildOrdinal, PrefixAtom, PrefixCondition,
    PrefixExpr,
};
use crate::prepare::concepts::prefix_fields::service::field_is_always;
use crate::prepare::concepts::prefix_predicates::service::eval_predicate;
use crate::run::concepts::resources::types::OpenFileBytes;
use crate::run::types::{PrefixPassInput, TextCarriage};
use ryo_symbols::TextBytes;
use ryo_table::{CellWord, Position};
use ryo_tree::{FieldCode, Presence, TokenText, TreeRead};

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
    /// `NO_SPAN` sentinel skipped without faulting by `SourceMatches`.
    NoSpan,
    /// Out-of-bounds span that faults with `InvalidSourceMatchSpan`.
    Invalid,
}

/// Extract element `text` bytes matching `native_tables::native_word` (`None` on out-of-bounds span).
#[inline]
pub(crate) fn resolve_text<'a, T>(
    tree: &'a T,
    source: OpenFileBytes<'a>,
    pos: Position,
    carriage: TextCarriage,
) -> Option<TextBytes<'a>>
where
    T: TreeRead,
{
    if carriage != TextCarriage::Carries {
        return Some([].as_slice().into());
    }
    match tree.decoded_of(pos) {
        TokenText::Decoded(text) => Some(<&str>::from(text).as_bytes().into()),
        TokenText::AsWritten => {
            let range = tree.span_of(pos);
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

/// Extract raw source span bytes for `SourceMatches` (`NoSpan` skipped, `Invalid` triggers fallback).
#[inline]
pub(crate) fn resolve_span<'a, T>(
    tree: &T,
    source: OpenFileBytes<'a>,
    pos: Position,
) -> SpanBytes<'a>
where
    T: TreeRead,
{
    let range = tree.span_of(pos);
    if range == ryo_table::NO_SPAN {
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

/// Evaluate a complete [`NodeCheck`] on tree position `pos` with zero dictionary interning.
#[inline]
pub(crate) fn eval_node_check<T>(
    check: &NodeCheck,
    predicates: &[BytePredicate],
    input: &PrefixPassInput<'_, T>,
    pos: Position,
) -> EvalOutcome
where
    T: TreeRead,
{
    if check.must_have_parent == Presence::Present
        && (u32::from(pos) == 0 || input.tree.parent_of(pos) == pos)
    {
        return EvalOutcome::NoMatch;
    }
    if field_is_always(&check.field) == Presence::Absent
        && eval_field_condition(&check.field, input.tree.field_of(pos), input.field_words)
            == Presence::Absent
    {
        return EvalOutcome::NoMatch;
    }
    let kind_code = usize::from(u16::from(input.tree.kind_of(pos)));
    let Some(&raw_kind_word) = input.kind_words.get(kind_code) else {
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
    let text =
        if check.needs_text == Presence::Present || check.reads_base_text == Presence::Present {
            let carriage = input
                .text_kinds
                .get(kind_code)
                .copied()
                .unwrap_or(TextCarriage::Omitted);
            let resolved = resolve_text(input.tree, input.source, pos, carriage);
            if check.reads_base_text == Presence::Present && resolved.is_none() {
                return EvalOutcome::Fallback;
            }
            resolved
        } else {
            Some(TextBytes::from([].as_slice()))
        };
    let span = if check.needs_span == Presence::Present {
        resolve_span(input.tree, input.source, pos)
    } else {
        SpanBytes::NoSpan
    };
    eval_condition(&check.condition, predicates, kind_word, text, span)
}
