//! Leaf scalar expression and kind-list lowering for `where` conditions.

use super::super::{AssignedSlot, ConditionEnv};
use super::TextArgKind;
use crate::pattern_plan::concepts::properties::schema::{ResolvedTupleSet, ResolvedWordSet};
use crate::pattern_plan::constants as words;
use crate::pattern_plan::schema::{BoundProperty, ScalarDomain};
use crate::pattern_plan::types::{MatchValue, PatternFault};
use rustc_hash::FxHashMap;
use ryo_relations::description::types::KindBits;
use ryo_ryoql::pattern::types::WrittenValue;
use ryo_ryoql::query_tokens::types::WordText;
use std::ops::ControlFlow;

/// Complete a `FinishTextWithArg` task cleanly outside the main worklist loop.
pub(super) fn finish_text_with_arg(
    kind: TextArgKind,
    input: MatchValue,
    arg: &WordText,
) -> Result<MatchValue, PatternFault> {
    if ScalarDomain::from(&input) != ScalarDomain::Text {
        return Err(PatternFault::Element);
    }
    Ok(match kind {
        TextArgKind::StripPrefix => MatchValue::StripPrefix(Box::new(input), arg.clone()),
        TextArgKind::StripSuffix => MatchValue::StripSuffix(Box::new(input), arg.clone()),
        TextArgKind::CountMatches => MatchValue::CountMatches(Box::new(input), arg.clone()),
        TextArgKind::DistinctMatches => MatchValue::DistinctMatches(Box::new(input), arg.clone()),
    })
}

/// Resolved sorted node-kind list for `ancestor_count` / `child_count`.
struct BoundKindList(Vec<KindBits>);

impl TryFrom<(&[WrittenValue], &ConditionEnv<'_>)> for BoundKindList {
    type Error = PatternFault;

    fn try_from((items, env): (&[WrittenValue], &ConditionEnv<'_>)) -> Result<Self, Self::Error> {
        let kind_map: FxHashMap<&str, usize> = env
            .vocabulary
            .kinds
            .iter()
            .enumerate()
            .rev()
            .map(|(index, kind)| (kind.as_ref(), index))
            .collect();
        let mut kinds = Vec::with_capacity(items.len());
        let mut unknown = ControlFlow::Continue(());
        for item in items {
            let WrittenValue::Bytes(word) = item else {
                return Err(PatternFault::Element);
            };
            let Some(&index) = kind_map.get(word.as_ref()) else {
                unknown = ControlFlow::Break(word);
                break;
            };
            if index >= usize::from(env.node_count) {
                return Err(PatternFault::Element);
            }
            let Ok(code) = u16::try_from(index) else {
                return Err(PatternFault::Range);
            };
            kinds.push(KindBits::from(code));
        }
        if let ControlFlow::Break(word) = unknown {
            return Err(PatternFault::Kind(word.clone()));
        }
        kinds.sort_unstable();
        kinds.dedup();
        Ok(Self(kinds))
    }
}

/// Lower a leaf `WrittenValue` directly when it requires no child expression evaluation.
pub(super) fn try_lower_leaf_scalar(
    value: &WrittenValue,
    env: &mut ConditionEnv<'_>,
) -> ControlFlow<Result<MatchValue, PatternFault>> {
    match value {
        WrittenValue::Path(_) | WrittenValue::NumberSet(_) => {
            ControlFlow::Break(Err(PatternFault::Element))
        }
        WrittenValue::Param(name) => {
            ControlFlow::Break(Err(PatternFault::Definition(name.clone())))
        }
        WrittenValue::Bytes(text) => ControlFlow::Break(Ok(MatchValue::Bytes(text.clone()))),
        WrittenValue::ByteSet(word_set) => ControlFlow::Break(
            ResolvedWordSet::try_from((env.consts, word_set))
                .map(|ResolvedWordSet(values)| MatchValue::ByteSet(values)),
        ),
        WrittenValue::TupleSet(tuple_set) => ControlFlow::Break(
            ResolvedTupleSet::try_from((env.consts, tuple_set))
                .map(|ResolvedTupleSet(rows)| MatchValue::TupleSet(rows)),
        ),
        WrittenValue::Number(number) => ControlFlow::Break(Ok(MatchValue::Number(*number))),
        WrittenValue::Property(name, word) => {
            ControlFlow::Break(BoundProperty::try_from(word).map(|BoundProperty(prop)| {
                MatchValue::Read(
                    AssignedSlot::from((&mut *env.names, env.aliases, name)).0,
                    prop,
                )
            }))
        }
        WrittenValue::Call(function, args) => match (function.as_ref(), args.as_slice()) {
            (
                words::BETWEEN,
                [
                    WrittenValue::Property(lhs, first),
                    WrittenValue::Property(rhs, last),
                ],
            ) if first.as_ref() == words::TEXT && last.as_ref() == words::TEXT => {
                let left_slot = AssignedSlot::from((&mut *env.names, env.aliases, lhs)).0;
                let right_slot = AssignedSlot::from((&mut *env.names, env.aliases, rhs)).0;
                ControlFlow::Break(Ok(MatchValue::Between(left_slot, right_slot)))
            }
            (words::LEADING_GAP | words::TRAILING_GAP, [WrittenValue::Property(bind, prop)])
                if prop.as_ref() == words::TEXT =>
            {
                let slot = AssignedSlot::from((&mut *env.names, env.aliases, bind)).0;
                ControlFlow::Break(Ok(if function.as_ref() == words::LEADING_GAP {
                    MatchValue::LeadingGap(slot)
                } else {
                    MatchValue::TrailingGap(slot)
                }))
            }
            (
                words::ANCESTOR_COUNT | words::CHILD_COUNT,
                [WrittenValue::Property(bind, prop), rest @ ..],
            ) if prop.as_ref() == words::TEXT && !rest.is_empty() => {
                let kinds = match BoundKindList::try_from((rest, &*env)) {
                    Ok(BoundKindList(list)) => list,
                    Err(err) => return ControlFlow::Break(Err(err)),
                };
                let slot = AssignedSlot::from((&mut *env.names, env.aliases, bind)).0;
                ControlFlow::Break(Ok(if function.as_ref() == words::ANCESTOR_COUNT {
                    MatchValue::AncestorCount(slot, kinds)
                } else {
                    MatchValue::ChildCount(slot, kinds)
                }))
            }
            _ => ControlFlow::Continue(()),
        },
        WrittenValue::Tuple(_) | WrittenValue::Add(..) | WrittenValue::Subtract(..) => {
            ControlFlow::Continue(())
        }
    }
}
