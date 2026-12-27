//! Single-slot text/op predicate pushdown.

use super::super::types::local::{ByteSetChoice, ShapeSlotMut, WordList};
use super::classify;
use crate::direct_match::concepts::vm_ir::schema::{
    CapturePattern, CompiledRegex, OpSpellingFilter,
};
use crate::direct_match::schema::CompiledCondition;
use crate::direct_match::schema::internal::{CompiledShape, ConditionRegex};
use rustc_hash::FxHashSet;
use ryo_language::Flag;
use ryo_plan::pattern_plan::types::{Comparison, MatchProperty, MatchValue};
use ryo_table::table::types::Count;
use std::collections::BTreeSet;
use std::mem;

/// Target capture slot eligible for text/op predicate pushdown.
enum PushTarget {
    /// Condition is not eligible for single-slot text/op pushdown.
    None,
    /// Eligible single-slot target.
    Slot(Count),
}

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

/// Stateful helper lowering single-slot text and operator-spelling predicates onto a shape.
struct ShapeTextOpPusher<'a> {
    /// Target shape receiving pushed predicates.
    shape: &'a mut CompiledShape,
}

impl ShapeTextOpPusher<'_> {
    /// Attempts to push an operator-spelling equality or membership test onto `self.shape`.
    fn push_op_spelling(&mut self, comparison: Comparison, rhs: &MatchValue) -> Flag {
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
            let prev = mem::replace(&mut self.shape.op_spellings, OpSpellingFilter::Any);
            self.shape.op_spellings = intersect_op_spellings(prev, word_list);
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Attempts to lower a text prefix/suffix condition directly onto `self.shape`.
    fn push_text_affix(&mut self, comparison: Comparison, word: &[u8]) -> Flag {
        let bytes: Box<[u8]> = word.into();
        match comparison {
            Comparison::StartsWith => {
                classify::push_boxed(&mut self.shape.matches, CompiledRegex::StartsWith(bytes));
                Flag::Raised
            }
            Comparison::NotStartsWith => {
                classify::push_boxed(&mut self.shape.excludes, CompiledRegex::StartsWith(bytes));
                Flag::Raised
            }
            Comparison::EndsWith => {
                classify::push_boxed(&mut self.shape.matches, CompiledRegex::EndsWith(bytes));
                Flag::Raised
            }
            Comparison::NotEndsWith => {
                classify::push_boxed(&mut self.shape.excludes, CompiledRegex::EndsWith(bytes));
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

    /// Pushes a compiled positive `Text` regex onto `self.shape`, lowering `ExactOneOf` into `source_one_of`.
    fn push_text_match_regex(&mut self, re: CompiledRegex) {
        match re {
            CompiledRegex::ExactOneOf(words)
                if !words.is_empty() && words.iter().all(|word| !word.is_empty()) =>
            {
                classify::push_boxed(&mut self.shape.source_one_of, words);
            }
            other @ (CompiledRegex::StartsWith(_)
            | CompiledRegex::EndsWith(_)
            | CompiledRegex::ExactOneOf(_)
            | CompiledRegex::SingleByteClass(_)
            | CompiledRegex::PrefixAsciiClass(_)
            | CompiledRegex::AnyAsciiOrWords(_)
            | CompiledRegex::StartsWithOneOf(_)
            | CompiledRegex::Full(_)) => classify::push_boxed(&mut self.shape.matches, other),
        }
    }

    /// Attempts to lower a single text or operator-spelling condition directly onto `self.shape`.
    fn push_one(&mut self, cond: &mut CompiledCondition) -> Flag {
        let pushed = match (
            &cond.condition.left,
            cond.condition.comparison,
            &cond.condition.right,
        ) {
            (
                MatchValue::Read(_, MatchProperty::Text),
                Comparison::Equal,
                MatchValue::Bytes(word),
            ) => {
                classify::push_boxed(
                    &mut self.shape.source_one_of,
                    Box::new([word.as_ref().as_bytes().into()]),
                );
                true
            }
            (
                MatchValue::Read(_, MatchProperty::Text),
                Comparison::In,
                MatchValue::ByteSet(words),
            ) => {
                let set: Box<[Box<[u8]>]> = words
                    .iter()
                    .map(|word| word.as_ref().as_bytes().into())
                    .collect();
                classify::push_boxed(&mut self.shape.source_one_of, set);
                true
            }
            (
                MatchValue::Read(_, MatchProperty::Text),
                Comparison::Unequal,
                MatchValue::Bytes(word),
            ) => {
                classify::push_boxed(
                    &mut self.shape.exclude_source_one_of,
                    word.as_ref().as_bytes().into(),
                );
                true
            }
            (
                MatchValue::Read(_, MatchProperty::Text),
                Comparison::NotIn,
                MatchValue::ByteSet(words),
            ) => {
                let mut excluded = mem::take(&mut self.shape.exclude_source_one_of).into_vec();
                excluded.extend(words.iter().map(|word| word.as_ref().as_bytes().into()));
                self.shape.exclude_source_one_of = excluded.into_boxed_slice();
                true
            }
            (
                MatchValue::Read(_, MatchProperty::Text),
                cmp @ (Comparison::StartsWith
                | Comparison::NotStartsWith
                | Comparison::EndsWith
                | Comparison::NotEndsWith),
                MatchValue::Bytes(word),
            ) => self.push_text_affix(cmp, word.as_ref().as_bytes()) == Flag::Raised,
            (
                MatchValue::Read(_, MatchProperty::Text),
                Comparison::Matches,
                MatchValue::Bytes(_),
            ) => {
                if let ConditionRegex::Pattern(re) =
                    mem::replace(&mut cond.regex, ConditionRegex::None)
                {
                    self.push_text_match_regex(*re);
                    true
                } else {
                    false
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
                    classify::push_boxed(&mut self.shape.excludes, *re);
                    true
                } else {
                    false
                }
            }
            (MatchValue::Read(_, MatchProperty::Op), Comparison::Equal | Comparison::In, rhs) => {
                self.push_op_spelling(cond.condition.comparison, rhs) == Flag::Raised
            }
            _ => false,
        };
        if pushed { Flag::Raised } else { Flag::Lowered }
    }
}

/// Pushes single-slot text and operator-spelling conditions into `root` where sound.
pub(super) fn push_text_op_tests(
    root: &mut CompiledShape,
    mut conditions: Vec<CompiledCondition>,
    col_slots: &BTreeSet<Count>,
) -> Vec<CompiledCondition> {
    conditions.retain_mut(|cond| {
        let target_slot = match &cond.condition.left {
            MatchValue::Read(slot, MatchProperty::Text | MatchProperty::Op)
                if !col_slots.contains(slot) =>
            {
                PushTarget::Slot(*slot)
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
            | MatchValue::Subtract(..) => PushTarget::None,
        };
        let pushed = if let PushTarget::Slot(slot) = target_slot
            && let ShapeSlotMut::Found(shape) = classify::unique_exists_slot_mut(root, slot)
            && matches!(shape.capture_pattern, CapturePattern::Whole)
        {
            ShapeTextOpPusher { shape }.push_one(cond)
        } else {
            Flag::Lowered
        };
        pushed == Flag::Lowered
    });
    conditions
}
