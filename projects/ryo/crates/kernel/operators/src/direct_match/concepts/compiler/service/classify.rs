//! Leaf pure predicates, seal classifiers, needle deduplication, and value traversal classify.

use super::super::constants::MAX_NEEDLES;
use super::super::types::local::WordList;
use super::super::types::local::{NeedleScore, ShapeSlotMut};
use super::super::types::{ByteSliceRef, CompilerByte, RarityScore};
use crate::direct_match::concepts::vm_ir::schema::{
    AncScope, CompiledFactConst, KeyOrigin, LineExact, OpSpellingFilter, RequiredNeedle, SibKeyMode,
};
use crate::direct_match::schema::internal::{CompiledEdge, CompiledShape};
use rustc_hash::FxHashSet;
use ryo_language::{Flag, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, MatchCondition, MatchProperty, MatchValue, Navigation, Seal,
    Series,
};
use ryo_table::table::types::Count;
use std::mem;

/// Sort the shared membership index once. Keep the original arity because the
/// planner uses it to decide whether a domain is eligible for exact dispatch.
pub(super) fn fact_set(words: WordList) -> CompiledFactConst {
    let mut keys = words.0.into_vec();
    keys.sort_unstable();
    CompiledFactConst::ByteSet(keys.into())
}

/// Returns [`Flag::Raised`] if `seal` requires at least one matching target.
pub(super) const fn pos_seal(seal: Seal) -> Flag {
    if matches!(
        seal,
        Seal::Exists | Seal::First | Seal::Last | Seal::MoreThan(_)
    ) || matches!(seal, Seal::Count(count) if count.0 > 0)
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Returns [`Flag::Raised`] if `seal` can export capture bindings.
pub(super) const fn bind_seal(seal: Seal) -> Flag {
    if matches!(seal, Seal::Absent | Seal::Count(Count(0))) {
        Flag::Lowered
    } else {
        Flag::Raised
    }
}

/// Returns [`Flag::Raised`] if `prop` requires control-flow graph analysis.
pub(super) const fn is_flow(prop: SyntaxProperty) -> Flag {
    if matches!(
        prop,
        SyntaxProperty::FlowPath
            | SyntaxProperty::FlowReachable
            | SyntaxProperty::FlowImplicitReturn
    ) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Returns [`Flag::Raised`] if `value` contains a group-window aggregation.
pub(super) fn has_group_win(value: &MatchValue) -> Flag {
    let mut stack = vec![value];
    while let Some(cur) = stack.pop() {
        match cur {
            MatchValue::Maximum(_) | MatchValue::DistinctCount(_) => return Flag::Raised,
            MatchValue::StripPrefix(inner, _)
            | MatchValue::StripSuffix(inner, _)
            | MatchValue::Lower(inner)
            | MatchValue::NaturalKey(inner)
            | MatchValue::CharLen(inner)
            | MatchValue::CountMatches(inner, _)
            | MatchValue::DistinctMatches(inner, _)
            | MatchValue::FirstInFile(inner)
            | MatchValue::PrevInFile(inner)
            | MatchValue::PriorCountInFile(inner)
            | MatchValue::CountInFile(inner) => stack.push(inner),
            MatchValue::Tuple(items) => stack.extend(items.iter()),
            MatchValue::Concat(lhs, rhs)
            | MatchValue::Add(lhs, rhs)
            | MatchValue::Subtract(lhs, rhs) => {
                stack.push(lhs);
                stack.push(rhs);
            }
            MatchValue::Path(_)
            | MatchValue::Bytes(_)
            | MatchValue::ByteSet(_)
            | MatchValue::TupleSet(_)
            | MatchValue::Number(_)
            | MatchValue::Read(..)
            | MatchValue::Between(..)
            | MatchValue::LeadingGap(_)
            | MatchValue::TrailingGap(_)
            | MatchValue::AncestorCount(..)
            | MatchValue::ChildCount(..) => {}
        }
    }
    Flag::Lowered
}

/// Returns [`Flag::Raised`] if `value` contains a file-order streaming operator.
pub(super) fn has_file_stream(value: &MatchValue) -> Flag {
    let mut stack = vec![value];
    while let Some(cur) = stack.pop() {
        match cur {
            MatchValue::FirstInFile(_)
            | MatchValue::PrevInFile(_)
            | MatchValue::PriorCountInFile(_)
            | MatchValue::CountInFile(_) => return Flag::Raised,
            MatchValue::StripPrefix(inner, _)
            | MatchValue::StripSuffix(inner, _)
            | MatchValue::Lower(inner)
            | MatchValue::NaturalKey(inner)
            | MatchValue::CharLen(inner)
            | MatchValue::CountMatches(inner, _)
            | MatchValue::DistinctMatches(inner, _) => stack.push(inner),
            MatchValue::Tuple(items) => stack.extend(items.iter()),
            MatchValue::Concat(lhs, rhs)
            | MatchValue::Add(lhs, rhs)
            | MatchValue::Subtract(lhs, rhs) => {
                stack.push(lhs);
                stack.push(rhs);
            }
            MatchValue::Path(_)
            | MatchValue::Bytes(_)
            | MatchValue::ByteSet(_)
            | MatchValue::TupleSet(_)
            | MatchValue::Number(_)
            | MatchValue::Read(..)
            | MatchValue::Between(..)
            | MatchValue::LeadingGap(_)
            | MatchValue::TrailingGap(_)
            | MatchValue::AncestorCount(..)
            | MatchValue::ChildCount(..)
            | MatchValue::Maximum(_)
            | MatchValue::DistinctCount(_) => {}
        }
    }
    Flag::Lowered
}

/// Returns [`Flag::Raised`] if `value` uses any group-window or file-stream operator.
pub(super) fn has_win(value: &MatchValue) -> Flag {
    if has_group_win(value) == Flag::Raised || has_file_stream(value) == Flag::Raised {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Returns [`Flag::Raised`] if `prop` is a multi-row collection syntax property.
pub(super) const fn is_col(prop: SyntaxProperty) -> Flag {
    if matches!(
        prop,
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

/// Returns [`Flag::Raised`] if `shape` carries no local value, regex, fact, or join tests.
pub(super) fn shape_has_no_local_tests(shape: &CompiledShape) -> Flag {
    let empty = shape.field_index_tests.is_empty()
        && shape.tags.is_empty()
        && matches!(shape.op_spellings, OpSpellingFilter::Any)
        && shape.exclude_op_spellings.is_empty()
        && shape.source_one_of.is_empty()
        && shape.exclude_source_one_of.is_empty()
        && shape.line_head == Flag::Lowered
        && matches!(shape.line_exact, LineExact::Any)
        && shape.matches.is_empty()
        && shape.excludes.is_empty()
        && shape.fact_tests.is_empty()
        && shape.fact_or_tests.is_empty()
        && shape.join_tests.is_empty();
    if empty { Flag::Raised } else { Flag::Lowered }
}

/// Lowers an edge key, origin, and cache scope into a VM sibling-key execution mode.
pub(super) const fn resolve_sib_key(
    key: EdgeKey,
    origin: KeyOrigin,
    cacheable: AncScope,
) -> SibKeyMode {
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
            cacheable,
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
            cacheable,
        },
    }
}

/// Returns [`Flag::Raised`] if `value` reads `MatchProperty::FieldIndex`.
pub(super) fn val_uses_field_index(value: &MatchValue) -> Flag {
    let mut stack = vec![value];
    while let Some(cur) = stack.pop() {
        match cur {
            MatchValue::Read(_, MatchProperty::FieldIndex) => return Flag::Raised,
            MatchValue::Maximum(Series::Value(inner))
            | MatchValue::DistinctCount(Series::Value(inner))
            | MatchValue::StripPrefix(inner, _)
            | MatchValue::StripSuffix(inner, _)
            | MatchValue::Lower(inner)
            | MatchValue::NaturalKey(inner)
            | MatchValue::CharLen(inner)
            | MatchValue::CountMatches(inner, _)
            | MatchValue::DistinctMatches(inner, _)
            | MatchValue::FirstInFile(inner)
            | MatchValue::PrevInFile(inner)
            | MatchValue::PriorCountInFile(inner)
            | MatchValue::CountInFile(inner) => stack.push(inner),
            MatchValue::Tuple(items) => stack.extend(items.iter()),
            MatchValue::Concat(lhs, rhs)
            | MatchValue::Add(lhs, rhs)
            | MatchValue::Subtract(lhs, rhs) => {
                stack.push(lhs);
                stack.push(rhs);
            }
            MatchValue::Path(_)
            | MatchValue::Bytes(_)
            | MatchValue::ByteSet(_)
            | MatchValue::TupleSet(_)
            | MatchValue::Number(_)
            | MatchValue::Read(..)
            | MatchValue::Between(..)
            | MatchValue::LeadingGap(_)
            | MatchValue::TrailingGap(_)
            | MatchValue::AncestorCount(..)
            | MatchValue::ChildCount(..)
            | MatchValue::Maximum(_)
            | MatchValue::DistinctCount(_) => {}
        }
    }
    Flag::Lowered
}

/// Returns [`Flag::Raised`] if `value` depends solely on constants and file-level metadata.
fn val_is_file_only(value: &MatchValue) -> Flag {
    let mut stack = vec![value];
    while let Some(cur) = stack.pop() {
        let leaf_ok = matches!(
            cur,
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
        match cur {
            MatchValue::StripPrefix(inner, _)
            | MatchValue::StripSuffix(inner, _)
            | MatchValue::Lower(inner)
            | MatchValue::NaturalKey(inner)
            | MatchValue::CharLen(inner)
            | MatchValue::CountMatches(inner, _)
            | MatchValue::DistinctMatches(inner, _) => stack.push(inner),
            MatchValue::Tuple(items) => stack.extend(items.iter()),
            MatchValue::Concat(lhs, rhs)
            | MatchValue::Add(lhs, rhs)
            | MatchValue::Subtract(lhs, rhs) => {
                stack.push(lhs);
                stack.push(rhs);
            }
            MatchValue::Path(_)
            | MatchValue::Bytes(_)
            | MatchValue::ByteSet(_)
            | MatchValue::TupleSet(_)
            | MatchValue::Number(_)
            | MatchValue::Read(..)
            | MatchValue::Between(..)
            | MatchValue::LeadingGap(_)
            | MatchValue::TrailingGap(_)
            | MatchValue::AncestorCount(..)
            | MatchValue::ChildCount(..)
            | MatchValue::Maximum(_)
            | MatchValue::DistinctCount(_)
            | MatchValue::FirstInFile(_)
            | MatchValue::PrevInFile(_)
            | MatchValue::PriorCountInFile(_)
            | MatchValue::CountInFile(_) => {}
        }
    }
    Flag::Raised
}

/// Returns [`Flag::Raised`] if both sides of `cond` depend only on file-level metadata.
pub(super) fn is_file_only(cond: &MatchCondition) -> Flag {
    if val_is_file_only(&cond.left) == Flag::Raised && val_is_file_only(&cond.right) == Flag::Raised
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Collects all unique `(slot, kinds)` specifications referenced by `MatchValue::AncestorCount`.
pub(super) fn collect_anc_count_queries(
    value: &MatchValue,
    out: &mut Vec<crate::direct_match::schema::internal::AncCountQuery>,
) {
    let mut seen: FxHashSet<_> = out
        .iter()
        .map(|entry| (entry.slot, &*entry.kinds))
        .collect();
    let mut pending = Vec::with_capacity(4);
    let mut stack = vec![value];
    while let Some(cur) = stack.pop() {
        match cur {
            MatchValue::AncestorCount(slot, kinds) => {
                let key = (*slot, kinds.as_slice());
                if seen.insert(key) {
                    pending.push(key);
                }
            }
            MatchValue::Maximum(Series::Value(inner))
            | MatchValue::DistinctCount(Series::Value(inner))
            | MatchValue::StripPrefix(inner, _)
            | MatchValue::StripSuffix(inner, _)
            | MatchValue::Lower(inner)
            | MatchValue::NaturalKey(inner)
            | MatchValue::CharLen(inner)
            | MatchValue::CountMatches(inner, _)
            | MatchValue::DistinctMatches(inner, _)
            | MatchValue::FirstInFile(inner)
            | MatchValue::PrevInFile(inner)
            | MatchValue::PriorCountInFile(inner)
            | MatchValue::CountInFile(inner) => stack.push(inner),
            MatchValue::Tuple(items) => stack.extend(items.iter().rev()),
            MatchValue::Concat(lhs, rhs)
            | MatchValue::Add(lhs, rhs)
            | MatchValue::Subtract(lhs, rhs) => {
                stack.push(rhs);
                stack.push(lhs);
            }
            MatchValue::Path(_)
            | MatchValue::Bytes(_)
            | MatchValue::ByteSet(_)
            | MatchValue::TupleSet(_)
            | MatchValue::Number(_)
            | MatchValue::Read(..)
            | MatchValue::Between(..)
            | MatchValue::LeadingGap(_)
            | MatchValue::TrailingGap(_)
            | MatchValue::ChildCount(..)
            | MatchValue::Maximum(_)
            | MatchValue::DistinctCount(_) => {}
        }
    }
    drop(seen);
    out.extend(pending.into_iter().map(|(slot, kinds)| {
        crate::direct_match::schema::internal::AncCountQuery {
            slot,
            kinds: Box::from(kinds),
        }
    }));
}

/// Returns [`Flag::Raised`] if `shape` or any nested edge navigates upward, along siblings, or via keyed descendants.
pub(super) fn shape_needs_ancestors(shape: &CompiledShape) -> Flag {
    let mut stack: Vec<&CompiledEdge> = shape.edges.iter().collect();
    while let Some(edge) = stack.pop() {
        if matches!(
            edge.navigation,
            Navigation::Parent
                | Navigation::Nearest
                | Navigation::Ancestor
                | Navigation::After
                | Navigation::Before
                | Navigation::Prev
                | Navigation::Prior
                | Navigation::Next
                | Navigation::Leading
        ) || (edge.navigation == Navigation::Descendant && edge.key != EdgeKey::Unkeyed)
        {
            return Flag::Raised;
        }
        stack.extend(edge.target.edges.iter());
    }
    Flag::Lowered
}

/// Flips an ordering comparison when swapping its left and right operands.
pub(super) const fn flip_comparison(cmp: Comparison) -> Comparison {
    match cmp {
        Comparison::Less => Comparison::Greater,
        Comparison::AtMost => Comparison::AtLeast,
        Comparison::Greater => Comparison::Less,
        Comparison::AtLeast => Comparison::AtMost,
        other @ (Comparison::Equal
        | Comparison::Unequal
        | Comparison::Matches
        | Comparison::Excludes
        | Comparison::In
        | Comparison::NotIn
        | Comparison::StartsWith
        | Comparison::NotStartsWith
        | Comparison::EndsWith
        | Comparison::NotEndsWith
        | Comparison::Glob
        | Comparison::NotGlob) => other,
    }
}

/// Returns [`Flag::Raised`] if `shape` directly captures `slot`.
pub(super) fn shape_binds_slot(shape: &CompiledShape, slot: Count) -> Flag {
    let matches = shape.capture
        == if slot == Count(0) {
            CaptureMode::Project
        } else {
            CaptureMode::Operand(slot)
        };
    if matches { Flag::Raised } else { Flag::Lowered }
}

/// Tracks whether every edge along a traversal path is `Seal::Exists`.
#[derive(Clone, Copy)]
enum ExistsPathKind {
    /// Every edge from the root to this shape has `Seal::Exists`.
    ExistsOnly,
    /// At least one edge along the path has a non-`Exists` seal.
    NonExists,
}

/// Returns [`Flag::Raised`] if `slot` is bound exactly once in `root` and only along `Exists` edges.
fn has_unique_exists_slot(root: &CompiledShape, slot: Count) -> Flag {
    let mut total = Count(0);
    let mut all_exists = Flag::Raised;
    let mut stack = vec![(root, ExistsPathKind::ExistsOnly)];
    while let Some((shape, path_kind)) = stack.pop() {
        if shape_binds_slot(shape, slot) == Flag::Raised {
            total.0 += 1;
            if matches!(path_kind, ExistsPathKind::NonExists) {
                all_exists = Flag::Lowered;
            }
        }
        stack.extend(shape.edges.iter().map(|edge| {
            let child_kind = match (path_kind, edge.seal) {
                (ExistsPathKind::ExistsOnly, Seal::Exists) => ExistsPathKind::ExistsOnly,
                _ => ExistsPathKind::NonExists,
            };
            (&edge.target, child_kind)
        }));
    }
    if total.0 == 1 && all_exists == Flag::Raised {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Returns a mutable reference to `slot`'s shape if it is bound exactly once along `Exists` edges.
pub(super) fn unique_exists_slot_mut(root: &mut CompiledShape, slot: Count) -> ShapeSlotMut<'_> {
    if has_unique_exists_slot(root, slot) != Flag::Raised {
        return ShapeSlotMut::Absent;
    }
    let mut stack = vec![root];
    while let Some(shape) = stack.pop() {
        if shape_binds_slot(shape, slot) == Flag::Raised {
            return ShapeSlotMut::Found(shape);
        }
        stack.extend(
            shape
                .edges
                .iter_mut()
                .rev()
                .filter(|edge| edge.seal == Seal::Exists)
                .map(|edge| &mut edge.target),
        );
    }
    ShapeSlotMut::Absent
}

/// Appends `item` onto a boxed slice in place.
pub(super) fn push_boxed<T>(slot: &mut Box<[T]>, item: T) {
    let mut items = mem::take(slot).into_vec();
    items.push(item);
    *slot = items.into_boxed_slice();
}

/// Returns a heuristic rarity score for `byte` used to prioritize screening needles.
pub(super) const fn byte_rarity(byte: CompilerByte) -> RarityScore {
    RarityScore(match byte.0 {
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

/// Computes the selection score for a required byte needle disjunction.
fn needle_score(needle: &RequiredNeedle) -> NeedleScore {
    let rarity = |bytes: ByteSliceRef<'_>| {
        bytes
            .0
            .iter()
            .copied()
            .map(|byte| byte_rarity(CompilerByte(byte)))
            .max()
            .unwrap_or(RarityScore(0))
    };
    let RequiredNeedle::AnyOf(group) = needle;
    NeedleScore {
        single: Count(if group.len() == 1 { 2 } else { 1 }),
        min_len: Count(
            group
                .iter()
                .map(|item| item.as_ref().len())
                .min()
                .unwrap_or(0),
        ),
        min_rarity: group
            .iter()
            .map(|item| rarity(ByteSliceRef(item.as_ref())))
            .min()
            .unwrap_or(RarityScore(0)),
        inv_count: Count(usize::MAX - group.len()),
    }
}

/// Returns [`Flag::Raised`] if `wide_bytes` contains at least one non-empty alternative in the
/// small, constant-bounded `narrower` needle disjunction.
fn bytes_covered_by_needle(wide_bytes: &[u8], narrower: &RequiredNeedle) -> Flag {
    let RequiredNeedle::AnyOf(narrow_alts) = narrower;
    for narrow_item in narrow_alts {
        let narrow_bytes = narrow_item.as_ref();
        if !narrow_bytes.is_empty()
            && narrow_bytes.len() <= wide_bytes.len()
            && memchr::memmem::find(wide_bytes, narrow_bytes).is_some()
        {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Returns [`Flag::Raised`] if every match of `wider` already implies a match of `narrower`.
fn needle_subsumed_by(narrower: &RequiredNeedle, wider: &RequiredNeedle) -> Flag {
    let RequiredNeedle::AnyOf(wide_alts) = wider;
    for wide_item in wide_alts {
        if bytes_covered_by_needle(wide_item.as_ref(), narrower) == Flag::Lowered {
            return Flag::Lowered;
        }
    }
    Flag::Raised
}

/// Inserts `cand` into `list`, pruning subsumed entries and keeping the top `MAX_NEEDLES`.
pub(super) fn add_needle(list: &mut Vec<RequiredNeedle>, cand: RequiredNeedle) {
    let RequiredNeedle::AnyOf(group) = &cand;
    if group.is_empty() {
        return;
    }
    if list
        .iter()
        .any(|existing| needle_subsumed_by(&cand, existing) == Flag::Raised)
    {
        return;
    }
    list.retain(|existing| needle_subsumed_by(existing, &cand) == Flag::Lowered);
    let cand_score = needle_score(&cand);
    let insert_at = list.partition_point(|existing| needle_score(existing) >= cand_score);
    if insert_at < MAX_NEEDLES {
        list.insert(insert_at, cand);
        if list.len() > MAX_NEEDLES {
            list.truncate(MAX_NEEDLES);
        }
    }
}

/// Inserts a clone of `cand` into `list` only when it is not subsumed and ranks within `MAX_NEEDLES`.
pub(super) fn add_needle_ref(list: &mut Vec<RequiredNeedle>, cand: &RequiredNeedle) {
    let RequiredNeedle::AnyOf(group) = cand;
    if group.is_empty() {
        return;
    }
    if list
        .iter()
        .any(|existing| needle_subsumed_by(cand, existing) == Flag::Raised)
    {
        return;
    }
    list.retain(|existing| needle_subsumed_by(existing, cand) == Flag::Lowered);
    let cand_score = needle_score(cand);
    let insert_at = list.partition_point(|existing| needle_score(existing) >= cand_score);
    if insert_at < MAX_NEEDLES {
        list.insert(insert_at, cand.clone());
        if list.len() > MAX_NEEDLES {
            list.truncate(MAX_NEEDLES);
        }
    }
}
