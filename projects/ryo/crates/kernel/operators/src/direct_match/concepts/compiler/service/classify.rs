//! Leaf pure predicates, seal classifiers, needle deduplication, and value traversal classify.

use super::super::constants::MAX_NEEDLES;
use super::super::types::{ByteSliceRef, CompilerByte, NeedleScore, RarityScore, ShapeSlotMut};
use crate::direct_match::concepts::vm_ir::schema::{
    AncScope, CacheMode, KeyOrigin, LineExact, OpSpellingFilter, RequiredNeedle, SibKeyMode,
};
use crate::direct_match::schema::CompiledShape;
use ryo_language::{Flag, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, MatchCondition, MatchProperty, MatchValue, Navigation, Seal,
    Series,
};
use ryo_table::table::types::Count;
use std::mem;

pub(super) const fn pos_seal(s: Seal) -> Flag {
    if matches!(
        s,
        Seal::Exists | Seal::First | Seal::Last | Seal::MoreThan(_)
    ) || matches!(s, Seal::Count(n) if n.0 > 0)
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

pub(super) const fn bind_seal(s: Seal) -> Flag {
    if !matches!(s, Seal::Absent | Seal::Count(Count(0))) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

pub(super) const fn is_flow(p: SyntaxProperty) -> Flag {
    if matches!(
        p,
        SyntaxProperty::FlowPath
            | SyntaxProperty::FlowReachable
            | SyntaxProperty::FlowImplicitReturn
    ) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

pub(super) fn has_group_win(v: &MatchValue) -> Flag {
    match v {
        MatchValue::Maximum(_) | MatchValue::DistinctCount(_) => Flag::Raised,
        MatchValue::StripPrefix(i, _)
        | MatchValue::StripSuffix(i, _)
        | MatchValue::Lower(i)
        | MatchValue::NaturalKey(i)
        | MatchValue::CharLen(i)
        | MatchValue::CountMatches(i, _)
        | MatchValue::DistinctMatches(i, _)
        | MatchValue::FirstInFile(i)
        | MatchValue::PrevInFile(i)
        | MatchValue::PriorCountInFile(i)
        | MatchValue::CountInFile(i) => has_group_win(i),
        MatchValue::Tuple(items) => {
            if items.iter().any(|it| has_group_win(it) == Flag::Raised) {
                Flag::Raised
            } else {
                Flag::Lowered
            }
        }
        MatchValue::Concat(a, b) | MatchValue::Add(a, b) | MatchValue::Subtract(a, b) => {
            if has_group_win(a) == Flag::Raised {
                Flag::Raised
            } else {
                has_group_win(b)
            }
        }
        _ => Flag::Lowered,
    }
}

pub(super) fn has_file_stream(v: &MatchValue) -> Flag {
    match v {
        MatchValue::FirstInFile(_)
        | MatchValue::PrevInFile(_)
        | MatchValue::PriorCountInFile(_)
        | MatchValue::CountInFile(_) => Flag::Raised,
        MatchValue::StripPrefix(i, _)
        | MatchValue::StripSuffix(i, _)
        | MatchValue::Lower(i)
        | MatchValue::NaturalKey(i)
        | MatchValue::CharLen(i)
        | MatchValue::CountMatches(i, _)
        | MatchValue::DistinctMatches(i, _) => has_file_stream(i),
        MatchValue::Tuple(items) => {
            if items.iter().any(|it| has_file_stream(it) == Flag::Raised) {
                Flag::Raised
            } else {
                Flag::Lowered
            }
        }
        MatchValue::Concat(a, b) | MatchValue::Add(a, b) | MatchValue::Subtract(a, b) => {
            if has_file_stream(a) == Flag::Raised {
                Flag::Raised
            } else {
                has_file_stream(b)
            }
        }
        _ => Flag::Lowered,
    }
}

pub(super) fn has_win(v: &MatchValue) -> Flag {
    if has_group_win(v) == Flag::Raised || has_file_stream(v) == Flag::Raised {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

pub(super) const fn is_col(p: SyntaxProperty) -> Flag {
    if matches!(
        p,
        SyntaxProperty::PatternCharacter
            | SyntaxProperty::PatternClass
            | SyntaxProperty::PatternReference
            | SyntaxProperty::PatternSequence
            | SyntaxProperty::PatternIssue
            | SyntaxProperty::DecorationItem
            | SyntaxProperty::BindingTarget
            | SyntaxProperty::BindingDeclaration
    ) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

pub(super) fn shape_has_no_local_tests(s: &CompiledShape) -> Flag {
    let empty = s.field_index_tests.is_empty()
        && s.tags.is_empty()
        && matches!(s.op_spellings, OpSpellingFilter::Any)
        && s.exclude_op_spellings.is_empty()
        && s.source_one_of.is_empty()
        && s.exclude_source_one_of.is_empty()
        && s.line_head == Flag::Lowered
        && matches!(s.line_exact, LineExact::Any)
        && s.matches.is_empty()
        && s.excludes.is_empty()
        && s.fact_tests.is_empty()
        && s.fact_or_tests.is_empty()
        && s.join_tests.is_empty();
    if empty { Flag::Raised } else { Flag::Lowered }
}

pub(super) const fn resolve_sib_key(
    key: EdgeKey,
    origin: KeyOrigin,
    cacheable: CacheMode,
) -> SibKeyMode {
    let c = match cacheable {
        CacheMode::Cacheable => AncScope::Track,
        CacheMode::Uncached => AncScope::None,
    };
    match (key, origin) {
        (EdgeKey::Unkeyed, _) => SibKeyMode::Unkeyed,
        (
            EdgeKey::Equal {
                sibling,
                owner,
                property,
            },
            KeyOrigin::Root,
        ) => SibKeyMode::KeyedRoot {
            sibling,
            owner,
            property,
            cacheable: c,
        },
        (
            EdgeKey::Equal {
                sibling,
                owner,
                property,
            },
            KeyOrigin::Nested,
        ) => SibKeyMode::KeyedNested {
            sibling,
            owner,
            property,
            cacheable: c,
        },
    }
}

pub(super) fn val_uses_field_index(v: &MatchValue) -> Flag {
    match v {
        MatchValue::Read(_, MatchProperty::FieldIndex) => Flag::Raised,
        MatchValue::Maximum(Series::Value(i)) | MatchValue::DistinctCount(Series::Value(i)) => {
            val_uses_field_index(i)
        }
        MatchValue::StripPrefix(i, _)
        | MatchValue::StripSuffix(i, _)
        | MatchValue::Lower(i)
        | MatchValue::NaturalKey(i)
        | MatchValue::CharLen(i)
        | MatchValue::CountMatches(i, _)
        | MatchValue::DistinctMatches(i, _)
        | MatchValue::FirstInFile(i)
        | MatchValue::PrevInFile(i)
        | MatchValue::PriorCountInFile(i)
        | MatchValue::CountInFile(i) => val_uses_field_index(i),
        MatchValue::Tuple(items) => {
            if items
                .iter()
                .any(|it| val_uses_field_index(it) == Flag::Raised)
            {
                Flag::Raised
            } else {
                Flag::Lowered
            }
        }
        MatchValue::Concat(a, b) | MatchValue::Add(a, b) | MatchValue::Subtract(a, b) => {
            if val_uses_field_index(a) == Flag::Raised {
                Flag::Raised
            } else {
                val_uses_field_index(b)
            }
        }
        _ => Flag::Lowered,
    }
}

fn val_is_file_only(v: &MatchValue) -> Flag {
    let leaf_ok = matches!(
        v,
        MatchValue::Bytes(_)
            | MatchValue::ByteSet(_)
            | MatchValue::Tuple(..)
            | MatchValue::TupleSet(_)
            | MatchValue::Number(_)
            | MatchValue::Read(
                _,
                MatchProperty::File
                    | MatchProperty::FileExecutable
                    | MatchProperty::FileModule
                    | MatchProperty::FileReadable,
            )
            | MatchValue::StripPrefix(..)
            | MatchValue::StripSuffix(..)
            | MatchValue::Lower(..)
            | MatchValue::NaturalKey(..)
            | MatchValue::Concat(..)
            | MatchValue::CharLen(..)
            | MatchValue::CountMatches(..)
            | MatchValue::DistinctMatches(..)
            | MatchValue::Add(..)
            | MatchValue::Subtract(..)
    );
    if !leaf_ok {
        return Flag::Lowered;
    }
    match v {
        MatchValue::StripPrefix(i, _)
        | MatchValue::StripSuffix(i, _)
        | MatchValue::Lower(i)
        | MatchValue::NaturalKey(i)
        | MatchValue::CharLen(i)
        | MatchValue::CountMatches(i, _)
        | MatchValue::DistinctMatches(i, _) => val_is_file_only(i),
        MatchValue::Tuple(items) => {
            if items.iter().all(|it| val_is_file_only(it) == Flag::Raised) {
                Flag::Raised
            } else {
                Flag::Lowered
            }
        }
        MatchValue::Concat(a, b) | MatchValue::Add(a, b) | MatchValue::Subtract(a, b) => {
            if val_is_file_only(a) == Flag::Raised {
                val_is_file_only(b)
            } else {
                Flag::Lowered
            }
        }
        _ => Flag::Raised,
    }
}

pub(super) fn is_file_only(c: &MatchCondition) -> Flag {
    if val_is_file_only(&c.left) == Flag::Raised && val_is_file_only(&c.right) == Flag::Raised {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

pub(super) fn collect_anc_count_slots(v: &MatchValue, out: &mut Vec<Count>) {
    match v {
        MatchValue::AncestorCount(slot, _) => {
            if !out.contains(slot) {
                out.push(*slot);
            }
        }
        MatchValue::Maximum(Series::Value(i)) | MatchValue::DistinctCount(Series::Value(i)) => {
            collect_anc_count_slots(i, out);
        }
        MatchValue::StripPrefix(i, _)
        | MatchValue::StripSuffix(i, _)
        | MatchValue::Lower(i)
        | MatchValue::NaturalKey(i)
        | MatchValue::CharLen(i)
        | MatchValue::CountMatches(i, _)
        | MatchValue::DistinctMatches(i, _)
        | MatchValue::FirstInFile(i)
        | MatchValue::PrevInFile(i)
        | MatchValue::PriorCountInFile(i)
        | MatchValue::CountInFile(i) => collect_anc_count_slots(i, out),
        MatchValue::Tuple(items) => {
            for it in items {
                collect_anc_count_slots(it, out);
            }
        }
        MatchValue::Concat(a, b) | MatchValue::Add(a, b) | MatchValue::Subtract(a, b) => {
            collect_anc_count_slots(a, out);
            collect_anc_count_slots(b, out);
        }
        _ => {}
    }
}

pub(super) fn shape_needs_ancestors(shape: &CompiledShape) -> Flag {
    if shape.edges.iter().any(|e| {
        matches!(
            e.navigation,
            Navigation::Parent
                | Navigation::Nearest
                | Navigation::Ancestor
                | Navigation::After
                | Navigation::Before
                | Navigation::Prev
                | Navigation::Prior
                | Navigation::Next
                | Navigation::Leading
        ) || shape_needs_ancestors(&e.target) == Flag::Raised
    }) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

pub(super) const fn flip_comparison(c: Comparison) -> Comparison {
    match c {
        Comparison::Less => Comparison::Greater,
        Comparison::AtMost => Comparison::AtLeast,
        Comparison::Greater => Comparison::Less,
        Comparison::AtLeast => Comparison::AtMost,
        other => other,
    }
}

pub(super) fn shape_binds_slot(s: &CompiledShape, slot: Count) -> Flag {
    let matches = s.capture
        == if slot == Count(0) {
            CaptureMode::Project
        } else {
            CaptureMode::Operand(slot)
        };
    if matches { Flag::Raised } else { Flag::Lowered }
}

fn count_slot_bindings(
    s: &CompiledShape,
    slot: Count,
    exists_only: Flag,
    total: &mut Count,
    ok: &mut Flag,
) {
    if shape_binds_slot(s, slot) == Flag::Raised {
        total.0 += 1;
        if exists_only == Flag::Lowered {
            *ok = Flag::Lowered;
        }
    }
    for e in &s.edges {
        let child_exists = if exists_only == Flag::Raised && e.seal == Seal::Exists {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        count_slot_bindings(&e.target, slot, child_exists, total, ok);
    }
}

fn find_exists_slot_mut(s: &mut CompiledShape, slot: Count) -> ShapeSlotMut<'_> {
    if shape_binds_slot(s, slot) == Flag::Raised {
        return ShapeSlotMut::Found(s);
    }
    for e in &mut s.edges {
        if e.seal == Seal::Exists
            && let ShapeSlotMut::Found(hit) = find_exists_slot_mut(&mut e.target, slot)
        {
            return ShapeSlotMut::Found(hit);
        }
    }
    ShapeSlotMut::Absent
}

pub(super) fn unique_exists_slot_mut(root: &mut CompiledShape, slot: Count) -> ShapeSlotMut<'_> {
    let mut total = Count(0);
    let mut ok = Flag::Raised;
    count_slot_bindings(root, slot, Flag::Raised, &mut total, &mut ok);
    if total.0 == 1 && ok == Flag::Raised {
        find_exists_slot_mut(root, slot)
    } else {
        ShapeSlotMut::Absent
    }
}

pub(super) fn push_boxed<T>(slot: &mut Box<[T]>, item: T) {
    let mut v = mem::take(slot).into_vec();
    v.push(item);
    *slot = v.into_boxed_slice();
}

pub(super) const fn byte_rarity(b: CompilerByte) -> RarityScore {
    RarityScore(match b.0 {
        0 => 0,
        b' ' | b'\t' | b'\n' | b'\r' => 1,
        b'e' | b't' | b'a' | b'o' | b'i' | b'n' | b's' | b'r' => 2,
        b'l' | b'c' | b'd' | b'u' | b'm' | b'p' | b'f' | b'g' => 3,
        b'a'..=b'z' => 4,
        b'0'..=b'9' => 5,
        b'\'' | b'"' | b'.' | b',' | b'(' | b')' | b'{' | b'}' | b';' => 6,
        b'A'..=b'Z' => 8,
        b'\\' | b'$' | b'?' | b'!' | b'~' | b'^' | b'%' | b'#' | b'@' | b'`' => 10,
        _ => 9,
    })
}

fn needle_score(n: &RequiredNeedle) -> NeedleScore {
    let rarity = |bytes: ByteSliceRef<'_>| {
        bytes
            .0
            .iter()
            .copied()
            .map(|b| byte_rarity(CompilerByte(b)))
            .max()
            .unwrap_or(RarityScore(0))
    };
    let RequiredNeedle::AnyOf(g) = n;
    NeedleScore {
        single: Count(if g.len() == 1 { 2 } else { 1 }),
        min_len: Count(g.iter().map(|i| i.as_ref().len()).min().unwrap_or(0)),
        min_rarity: g
            .iter()
            .map(|i| rarity(ByteSliceRef(i.as_ref())))
            .min()
            .unwrap_or(RarityScore(0)),
        inv_count: Count(usize::MAX - g.len()),
    }
}

fn needle_subsumed_by(sub: &RequiredNeedle, sup: &RequiredNeedle) -> Flag {
    let (RequiredNeedle::AnyOf(subs), RequiredNeedle::AnyOf(sups)) = (sub, sup);
    if sups.iter().all(|b| {
        let bb = b.as_ref();
        subs.iter().any(|a| {
            let ab = a.as_ref();
            !ab.is_empty() && ab.len() <= bb.len() && bb.windows(ab.len()).any(|w| w == ab)
        })
    }) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

pub(super) fn add_needle(list: &mut Vec<RequiredNeedle>, cand: RequiredNeedle) {
    let RequiredNeedle::AnyOf(ref g) = cand;
    if g.is_empty() {
        return;
    }
    if list
        .iter()
        .any(|existing| needle_subsumed_by(&cand, existing) == Flag::Raised)
    {
        return;
    }
    list.retain(|existing| needle_subsumed_by(existing, &cand) == Flag::Lowered);
    list.push(cand);
    list.sort_by(|a, b| needle_score(b).cmp(&needle_score(a)));
    if list.len() > MAX_NEEDLES {
        list.truncate(MAX_NEEDLES);
    }
}
