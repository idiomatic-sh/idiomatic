//! Single-slot text/op predicate pushdown.

use super::classify;
use crate::direct_match::concepts::compiler_shape::schema::ByteSetChoice;
use crate::direct_match::concepts::compiler_shape::types::{CompilerBytes, ShapeSlotMut, WordList};
use crate::direct_match::concepts::program_ir::schema::{CompiledShape, ConditionRegex};
use crate::direct_match::concepts::vm_ir::schema::{
    CapturePattern, CompiledRegex, OpSpellingFilter, SlotTarget,
};
use crate::direct_match::schema::CompiledCondition;
use rustc_hash::FxHashSet;
use ryo_language::{Count, Flag};
use ryo_plan::pattern_plan::types::{Comparison, MatchProperty, MatchValue};
use std::collections::BTreeSet;
use std::mem;

/// Intersects an existing operator-spelling filter with a new set of allowed spellings.
fn intersect_op_spellings(current: OpSpellingFilter, next: WordList) -> OpSpellingFilter {
    match current {
        OpSpellingFilter::Impossible => OpSpellingFilter::Impossible,
        OpSpellingFilter::Any if next.0.is_empty() => OpSpellingFilter::Impossible,
        OpSpellingFilter::Any => OpSpellingFilter::OneOf(next.0),
        OpSpellingFilter::OneOf(prev) => {
            let allowed = FxHashSet::from_iter(next.0.iter().map(Box::as_ref));
            let mut kept = Vec::with_capacity(prev.len());
            for word in prev {
                if allowed.contains(word.as_ref()) {
                    kept.push(word);
                }
            }
            if kept.is_empty() {
                OpSpellingFilter::Impossible
            } else {
                OpSpellingFilter::OneOf(kept.into_boxed_slice())
            }
        }
    }
}

/// Attempts to push an operator-spelling equality or membership test onto `shape`.
pub(super) fn push_op_spelling(
    shape: &mut CompiledShape,
    comparison: Comparison,
    rhs: &MatchValue,
) -> Flag {
    let next = match (comparison, rhs) {
        (Comparison::Equal, MatchValue::Bytes(word)) => {
            ByteSetChoice::Set(WordList(Box::new([word.as_ref().as_bytes().into()])))
        }
        (Comparison::In, MatchValue::ByteSet(words)) => ByteSetChoice::Set(WordList(
            words
                .iter()
                .map(|word| word.as_ref().as_bytes().into())
                .collect(),
        )),
        _ => ByteSetChoice::Absent,
    };
    if let ByteSetChoice::Set(word_list) = next {
        let prev = mem::replace(&mut shape.op_spellings, OpSpellingFilter::Any);
        shape.op_spellings = intersect_op_spellings(prev, word_list);
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Attempts to lower a text prefix/suffix condition directly onto `shape`.
pub(super) fn push_text_affix(
    shape: &mut CompiledShape,
    comparison: Comparison,
    word: CompilerBytes<'_>,
) -> Flag {
    let bytes: Box<[u8]> = word.0.into();
    match comparison {
        Comparison::StartsWith => {
            classify::push_boxed(&mut shape.matches, CompiledRegex::StartsWith(bytes));
            Flag::Raised
        }
        Comparison::NotStartsWith => {
            classify::push_boxed(&mut shape.excludes, CompiledRegex::StartsWith(bytes));
            Flag::Raised
        }
        Comparison::EndsWith => {
            classify::push_boxed(&mut shape.matches, CompiledRegex::EndsWith(bytes));
            Flag::Raised
        }
        Comparison::NotEndsWith => {
            classify::push_boxed(&mut shape.excludes, CompiledRegex::EndsWith(bytes));
            Flag::Raised
        }
        Comparison::Equal
        | Comparison::Unequal
        | Comparison::Less
        | Comparison::AtMost
        | Comparison::Greater
        | Comparison::AtLeast
        | Comparison::Matches
        | Comparison::Excludes
        | Comparison::In
        | Comparison::NotIn
        | Comparison::Glob
        | Comparison::NotGlob => Flag::Lowered,
    }
}

/// Pushes a compiled positive `Text` regex onto `shape`, lowering `ExactOneOf` into `source_one_of`.
pub(super) fn push_text_match_regex(shape: &mut CompiledShape, re: CompiledRegex) {
    match re {
        CompiledRegex::ExactOneOf(words)
            if !words.is_empty() && words.iter().all(|word| !word.is_empty()) =>
        {
            classify::push_boxed(&mut shape.source_one_of, words);
        }
        other @ (CompiledRegex::StartsWith(_)
        | CompiledRegex::EndsWith(_)
        | CompiledRegex::ExactOneOf(_)
        | CompiledRegex::SingleByteClass(_)
        | CompiledRegex::PrefixAsciiClass(_)
        | CompiledRegex::AnyAsciiOrWords(_)
        | CompiledRegex::StartsWithOneOf(_)
        | CompiledRegex::Full(_)) => classify::push_boxed(&mut shape.matches, other),
    }
}

/// Lowers a single non-regex text or operator-spelling condition directly onto `shape`.
pub(super) fn push_non_regex_text_op(shape: &mut CompiledShape, cond: &CompiledCondition) -> Flag {
    let pushed = match (
        &cond.condition.left,
        cond.condition.comparison,
        &cond.condition.right,
    ) {
        (MatchValue::Read(_, MatchProperty::Text), Comparison::Equal, MatchValue::Bytes(word)) => {
            classify::push_boxed(
                &mut shape.source_one_of,
                Box::new([word.as_ref().as_bytes().into()]),
            );
            true
        }
        (MatchValue::Read(_, MatchProperty::Text), Comparison::In, MatchValue::ByteSet(words)) => {
            let set: Box<[Box<[u8]>]> = words
                .iter()
                .map(|word| word.as_ref().as_bytes().into())
                .collect();
            classify::push_boxed(&mut shape.source_one_of, set);
            true
        }
        (
            MatchValue::Read(_, MatchProperty::Text),
            Comparison::Unequal,
            MatchValue::Bytes(word),
        ) => {
            classify::push_boxed(
                &mut shape.exclude_source_one_of,
                word.as_ref().as_bytes().into(),
            );
            true
        }
        (
            MatchValue::Read(_, MatchProperty::Text),
            Comparison::NotIn,
            MatchValue::ByteSet(words),
        ) => {
            let mut excluded = mem::take(&mut shape.exclude_source_one_of).into_vec();
            excluded.extend(words.iter().map(|word| word.as_ref().as_bytes().into()));
            shape.exclude_source_one_of = excluded.into_boxed_slice();
            true
        }
        (
            MatchValue::Read(_, MatchProperty::Text),
            cmp @ (Comparison::StartsWith
            | Comparison::NotStartsWith
            | Comparison::EndsWith
            | Comparison::NotEndsWith),
            MatchValue::Bytes(word),
        ) => push_text_affix(shape, cmp, CompilerBytes(word.as_ref().as_bytes())) == Flag::Raised,
        (MatchValue::Read(_, MatchProperty::Op), Comparison::Equal | Comparison::In, rhs) => {
            push_op_spelling(shape, cond.condition.comparison, rhs) == Flag::Raised
        }
        _ => false,
    };
    if pushed { Flag::Raised } else { Flag::Lowered }
}

/// Extracts the eligible single-slot pushdown target for a text/op condition, if any.
fn resolve_push_target(cond: &CompiledCondition, col_slots: &BTreeSet<Count>) -> SlotTarget {
    match &cond.condition.left {
        MatchValue::Read(slot, MatchProperty::Text | MatchProperty::Op)
            if !col_slots.contains(slot) =>
        {
            SlotTarget::Slot(*slot)
        }
        MatchValue::Path(_)
        | MatchValue::Bytes(_)
        | MatchValue::ByteSet(_)
        | MatchValue::Tuple(_)
        | MatchValue::TupleSet(_)
        | MatchValue::Number(_)
        | MatchValue::Read(..)
        | MatchValue::Between(..)
        | MatchValue::LeadingGap(_)
        | MatchValue::TrailingGap(_)
        | MatchValue::StripPrefix(..)
        | MatchValue::StripSuffix(..)
        | MatchValue::Concat(..)
        | MatchValue::Lower(_)
        | MatchValue::NaturalKey(_)
        | MatchValue::CharLen(_)
        | MatchValue::CountMatches(..)
        | MatchValue::DistinctMatches(..)
        | MatchValue::AncestorCount(..)
        | MatchValue::ChildCount(..)
        | MatchValue::Maximum(_)
        | MatchValue::DistinctCount(_)
        | MatchValue::FirstInFile(_)
        | MatchValue::PrevInFile(_)
        | MatchValue::PriorCountInFile(_)
        | MatchValue::CountInFile(_)
        | MatchValue::Add(..)
        | MatchValue::Subtract(..) => SlotTarget::Absent,
    }
}

/// Pushes single-slot text and operator-spelling conditions into `root` where sound.
pub(super) fn push_text_op_tests(
    root: &mut CompiledShape,
    mut conditions: Vec<CompiledCondition>,
    col_slots: &BTreeSet<Count>,
) -> Vec<CompiledCondition> {
    conditions.retain_mut(|cond| {
        let target_slot = resolve_push_target(cond, col_slots);
        let pushed = if let SlotTarget::Slot(slot) = target_slot
            && let ShapeSlotMut::Found(shape) = classify::unique_exists_slot_mut(root, slot)
            && matches!(shape.capture_pattern, CapturePattern::Whole)
        {
            match (
                &cond.condition.left,
                cond.condition.comparison,
                &cond.condition.right,
            ) {
                (
                    MatchValue::Read(_, MatchProperty::Text),
                    Comparison::Matches,
                    MatchValue::Bytes(_),
                ) => {
                    if let ConditionRegex::Pattern(re) =
                        mem::replace(&mut cond.regex, ConditionRegex::None)
                    {
                        push_text_match_regex(shape, *re);
                        Flag::Raised
                    } else {
                        Flag::Lowered
                    }
                }
                (
                    MatchValue::Read(_, MatchProperty::Text),
                    Comparison::Excludes,
                    MatchValue::Bytes(_),
                ) => {
                    if let ConditionRegex::Pattern(re) =
                        mem::replace(&mut cond.regex, ConditionRegex::None)
                    {
                        classify::push_boxed(&mut shape.excludes, *re);
                        Flag::Raised
                    } else {
                        Flag::Lowered
                    }
                }
                _ => push_non_regex_text_op(shape, cond),
            }
        } else {
            Flag::Lowered
        };
        pushed == Flag::Lowered
    });
    conditions
}
