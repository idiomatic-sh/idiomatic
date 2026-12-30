//! Dense slot assignment, kind-list resolution, stream eligibility, and leaf scalar lowering.

use super::super::types::{LeafScalarOutcome, TextArgKind, WindowPresence, WordKey};
use super::property_tests;
use super::scalar_domain;
use crate::pattern_lower::types::{ConditionEnv, ScalarDomain};
use crate::pattern_plan::constants as words;
use crate::pattern_plan::types::{MatchProperty, MatchValue, PatternFault};
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_relations::description::types::{KindBits, SyntaxProperty};
use ryo_relations::table::types::Count;
use ryo_ryoql::pattern::types::WrittenValue;
use ryo_ryoql::query_tokens::types::WordText;
use std::collections::BTreeMap;
use std::ops::ControlFlow;

/// Assign or reuse the dense capture slot for `name` (resolving any `contains_self` self-alias).
pub(super) fn assign_slot(
    names: &mut Vec<WordText>,
    aliases: &BTreeMap<WordText, WordText>,
    name: &WordText,
) -> Count {
    let canonical = match aliases.get(name) {
        Some(target) => target,
        None => name,
    };
    if let Some(index) = names.iter().position(|other| other == canonical) {
        return index.into();
    }
    names.push(canonical.clone());
    (names.len() - 1).into()
}

/// Assign or reuse the dense capture slot for `name`, discarding the slot index.
pub(super) fn record_slot(
    names: &mut Vec<WordText>,
    aliases: &BTreeMap<WordText, WordText>,
    name: &WordText,
) {
    let canonical = match aliases.get(name) {
        Some(target) => target,
        None => name,
    };
    if !names.iter().any(|other| other == canonical) {
        names.push(canonical.clone());
    }
}

/// Validate and wrap a text expression taking one literal byte argument.
pub(super) fn bind_text_with_arg(
    kind: TextArgKind,
    input: MatchValue,
    arg: &WordText,
) -> Result<MatchValue, PatternFault> {
    if scalar_domain::classify_domain(&input) != ScalarDomain::Text {
        return Err(PatternFault::Element);
    }
    Ok(match kind {
        TextArgKind::StripPrefix => MatchValue::StripPrefix(Box::new(input), arg.clone()),
        TextArgKind::StripSuffix => MatchValue::StripSuffix(Box::new(input), arg.clone()),
        TextArgKind::CountMatches => MatchValue::CountMatches(Box::new(input), arg.clone()),
        TextArgKind::DistinctMatches => MatchValue::DistinctMatches(Box::new(input), arg.clone()),
    })
}

/// Validate that a single non-tuple scalar expression is eligible for window/stream lifting.
fn check_leaf_stream_eligible(value: &MatchValue) -> Result<(), PatternFault> {
    if scalar_domain::classify_domain(value) == ScalarDomain::Expression
        || matches!(
            value,
            MatchValue::ByteSet(_)
                | MatchValue::TupleSet(_)
                | MatchValue::Path(_)
                | MatchValue::Read(_, MatchProperty::Fact(SyntaxProperty::FlowPath))
        )
    {
        return Err(PatternFault::Element);
    }
    Ok(())
}

/// Validate that `(value, presence)` is a non-nested numeric/text scalar or flat tuple eligible for lifting.
pub(super) fn check_stream_eligible(
    value: &MatchValue,
    presence: WindowPresence,
) -> Result<(), PatternFault> {
    if presence == WindowPresence::Present {
        return Err(PatternFault::Element);
    }
    if let MatchValue::Tuple(items) = value {
        if items.len() < 2 {
            return Err(PatternFault::Element);
        }
        for item in items {
            if matches!(item, MatchValue::Tuple(_)) {
                return Err(PatternFault::Element);
            }
            check_leaf_stream_eligible(item)?;
        }
        return Ok(());
    }
    check_leaf_stream_eligible(value)
}

/// Resolve a sorted node-kind list for `ancestor_count` / `child_count`.
fn bind_kind_list(
    items: &[WrittenValue],
    env: &ConditionEnv<'_>,
) -> Result<Vec<KindBits>, PatternFault> {
    if let [single] = items {
        let WrittenValue::Bytes(word) = single else {
            return Err(PatternFault::Element);
        };
        let Some(index) = env
            .vocabulary
            .kinds
            .iter()
            .position(|kind| kind.as_ref() == word.as_ref())
        else {
            return Err(PatternFault::Kind(word.clone()));
        };
        if index >= usize::from(env.node_count) {
            return Err(PatternFault::Element);
        }
        let Ok(code) = u16::try_from(index) else {
            return Err(PatternFault::Range);
        };
        return Ok(vec![KindBits::from(code)]);
    }
    let mut kind_map: FxHashMap<WordKey<'_>, Count> =
        FxHashMap::with_capacity_and_hasher(env.vocabulary.kinds.len(), FxBuildHasher);
    kind_map.extend(
        env.vocabulary
            .kinds
            .iter()
            .enumerate()
            .rev()
            .map(|(index, kind)| (WordKey(kind.as_ref()), Count(index))),
    );
    let mut kinds = Vec::with_capacity(items.len());
    let mut unknown = ControlFlow::Continue(());
    for item in items {
        let WrittenValue::Bytes(word) = item else {
            return Err(PatternFault::Element);
        };
        let Some(&index) = kind_map.get(&WordKey(word.as_ref())) else {
            unknown = ControlFlow::Break(word);
            break;
        };
        if index.0 >= usize::from(env.node_count) {
            return Err(PatternFault::Element);
        }
        let Ok(code) = u16::try_from(index.0) else {
            return Err(PatternFault::Range);
        };
        kinds.push(KindBits::from(code));
    }
    if let ControlFlow::Break(word) = unknown {
        return Err(PatternFault::Kind(word.clone()));
    }
    kinds.sort_unstable();
    kinds.dedup();
    Ok(kinds)
}

/// Attempt to lower a leaf `WrittenValue` directly without compound traversal.
pub(super) fn lower_leaf_scalar(
    value: &WrittenValue,
    env: &mut ConditionEnv<'_>,
) -> Result<LeafScalarOutcome, PatternFault> {
    match value {
        WrittenValue::Path(_) | WrittenValue::NumberSet(_) => Err(PatternFault::Element),
        WrittenValue::Param(name) => Err(PatternFault::Definition(name.clone())),
        WrittenValue::Bytes(text) => Ok(LeafScalarOutcome::Leaf(MatchValue::Bytes(text.clone()))),
        WrittenValue::ByteSet(word_set) => Ok(LeafScalarOutcome::Leaf(MatchValue::ByteSet(
            property_tests::resolve_word_set(env.consts, word_set)?,
        ))),
        WrittenValue::TupleSet(tuple_set) => Ok(LeafScalarOutcome::Leaf(MatchValue::TupleSet(
            property_tests::resolve_tuple_set(env.consts, tuple_set)?,
        ))),
        WrittenValue::Number(number) => Ok(LeafScalarOutcome::Leaf(MatchValue::Number(*number))),
        WrittenValue::Property(name, word) => {
            let prop = scalar_domain::bind_property(word)?;
            let slot = assign_slot(env.names, env.aliases, name);
            Ok(LeafScalarOutcome::Leaf(MatchValue::Read(slot, prop)))
        }
        WrittenValue::Call(function, args) => match (function.as_ref(), args.as_slice()) {
            (
                words::BETWEEN,
                [
                    WrittenValue::Property(lhs, first),
                    WrittenValue::Property(rhs, last),
                ],
            ) if first.as_ref() == words::TEXT && last.as_ref() == words::TEXT => {
                let left_slot = assign_slot(env.names, env.aliases, lhs);
                let right_slot = assign_slot(env.names, env.aliases, rhs);
                Ok(LeafScalarOutcome::Leaf(MatchValue::Between(
                    left_slot, right_slot,
                )))
            }
            (words::LEADING_GAP | words::TRAILING_GAP, [WrittenValue::Property(bind, prop)])
                if prop.as_ref() == words::TEXT =>
            {
                let slot = assign_slot(env.names, env.aliases, bind);
                Ok(LeafScalarOutcome::Leaf(
                    if function.as_ref() == words::LEADING_GAP {
                        MatchValue::LeadingGap(slot)
                    } else {
                        MatchValue::TrailingGap(slot)
                    },
                ))
            }
            (
                words::ANCESTOR_COUNT | words::CHILD_COUNT,
                [WrittenValue::Property(bind, prop), rest @ ..],
            ) if prop.as_ref() == words::TEXT && !rest.is_empty() => {
                let kinds = bind_kind_list(rest, env)?;
                let slot = assign_slot(env.names, env.aliases, bind);
                Ok(LeafScalarOutcome::Leaf(
                    if function.as_ref() == words::ANCESTOR_COUNT {
                        MatchValue::AncestorCount(slot, kinds)
                    } else {
                        MatchValue::ChildCount(slot, kinds)
                    },
                ))
            }
            _ => Ok(LeafScalarOutcome::Compound),
        },
        WrittenValue::Tuple(_) | WrittenValue::Add(..) | WrittenValue::Subtract(..) => {
            Ok(LeafScalarOutcome::Compound)
        }
    }
}
