//! Per-element byte-slice resolution and condition evaluation for syntax prefix matchers.

use crate::compare::types::{LiteralWord, PredicateOutcome};
use crate::prepare::concepts::prefix::types::{
    BytePredicate, PrefixAtom, PrefixCondition, PrefixExpr,
};
use crate::prepare::concepts::prefix_predicates::service::eval_predicate;
use crate::run::concepts::resources::types::OpenFileBytes;
use crate::run::types::TextCarriage;
use ryo_symbols::TextBytes;
use ryo_table::Position;
use ryo_tree::{Presence, TokenText, TreeRead};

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
