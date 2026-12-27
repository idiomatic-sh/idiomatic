//! Cacheability analysis for `KeyedNested` descendant edge key inference.

use super::super::super::types::{
    CaptureMode, EdgeKey, MatchCondition, MatchValue, Seal, Series, StructuralMatch, StructuralTest,
};
use rustc_hash::FxHashSet;
use ryo_table::table::types::Count;

/// Whether a quantifier seal can export capture bindings.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum SealBinding {
    /// Seal binds slots inside its target.
    Binds,
    /// Seal is negated (`Absent` or `Count(0)`) and exports no bindings.
    NonBinding,
}

/// Classify whether `seal` exports capture bindings.
pub(super) const fn seal_binding(seal: Seal) -> SealBinding {
    match seal {
        Seal::Absent | Seal::Count(Count(0)) => SealBinding::NonBinding,
        Seal::Exists | Seal::First | Seal::Last | Seal::Count(_) | Seal::MoreThan(_) => {
            SealBinding::Binds
        }
    }
}

/// Whether a `KeyedNested` descendant target can build an outer-invariant cached hash index.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum TargetCacheability {
    /// No outer-slot dependency inside a bounded quantifier; strictly cacheable.
    Cacheable,
    /// Bounded quantifier depends on an outer slot; cannot cache across owners.
    Uncacheable,
}

/// Whether a shape's own capture is the direct root target of an `EdgeKey::Equal`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum RootKeyTarget {
    /// Sibling slot is `target`'s own whole root capture (`KeyedRoot`).
    Root,
    /// Sibling slot is nested inside `target` or uses a regex capture group (`KeyedNested`).
    Nested,
}

/// Binary presence flag used inside pure key-analysis helpers.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum SeenRef {
    /// Condition not yet observed.
    No,
    /// Condition observed.
    Yes,
}

/// Traversal scope while scanning a `KeyedNested` descendant target for outer-slot dependencies.
#[derive(Clone, Copy, PartialEq, Eq)]
enum QuantifierScope {
    /// Strictly outside bounded quantifiers (`Exists` only); exports slots and skips non-binding probes.
    Unbounded,
    /// Inside a binding `First` or `Last` bounded quantifier; exports bounded slots, forbids outer deps.
    BoundedPosition,
    /// Inside a binding `Count` or `MoreThan` cardinality quantifier; exports bounded and cardinality slots.
    BoundedCardinality,
    /// Inside a non-binding probe (`Absent` or `Count(0)`) nested under a bounded quantifier;
    /// exports no slots, but still forbids outer-slot dependencies anywhere in its subtree.
    BoundedNonBinding,
}

/// Summary of `KeyedNested` cacheability across a descendant target.
pub(super) struct TargetCacheSummary {
    /// Whether bounded quantifiers in `target` are free of outer-slot dependencies.
    pub(super) bounded_ok: TargetCacheability,
    /// Slots bound inside `Count` or `MoreThan` cardinality sub-edges (unsafe as `KeyedNested` siblings).
    pub(super) cardinality_slots: FxHashSet<Count>,
}

/// Check whether any inline join test on `shape` references an outer slot in `owner_set`.
fn shape_has_outer_join(
    shape: &StructuralMatch,
    owner_set: &FxHashSet<Count>,
) -> TargetCacheability {
    for test in &shape.tests {
        if let StructuralTest::Join { other_slot, .. } = test
            && owner_set.contains(other_slot)
        {
            return TargetCacheability::Uncacheable;
        }
    }
    TargetCacheability::Cacheable
}

/// Advance the quantifier scope across `edge.seal`.
const fn child_quantifier_scope(scope: QuantifierScope, seal: Seal) -> QuantifierScope {
    match (scope, seal) {
        (QuantifierScope::BoundedNonBinding, _) => QuantifierScope::BoundedNonBinding,
        (QuantifierScope::BoundedCardinality, _) | (_, Seal::Count(_) | Seal::MoreThan(_)) => {
            QuantifierScope::BoundedCardinality
        }
        (QuantifierScope::BoundedPosition, _) | (_, Seal::First | Seal::Last) => {
            QuantifierScope::BoundedPosition
        }
        (QuantifierScope::Unbounded, Seal::Exists | Seal::Absent) => QuantifierScope::Unbounded,
    }
}

/// Push child shapes of `shape` onto `stack`, rejecting bounded outer-keyed edges.
///
/// Outside bounded quantifiers, non-binding cardinality probes (`Absent` / `Count(0)`) are skipped
/// during `CollectKeys` to build an invariant superset. Inside bounded quantifiers (`First` / `Last` /
/// `Count` / `MoreThan`), non-binding probes run verbatim so they MUST NOT reference any outer slot.
fn push_cache_scan_edges<'a>(
    shape: &'a StructuralMatch,
    scope: QuantifierScope,
    owner_set: &FxHashSet<Count>,
    stack: &mut Vec<(&'a StructuralMatch, QuantifierScope)>,
) -> TargetCacheability {
    for edge in &shape.edges {
        if seal_binding(edge.seal) == SealBinding::NonBinding {
            if scope == QuantifierScope::Unbounded {
                continue;
            }
            if let EdgeKey::Equal { owner, .. } = edge.key
                && owner_set.contains(&owner)
            {
                return TargetCacheability::Uncacheable;
            }
            stack.push((&edge.target, QuantifierScope::BoundedNonBinding));
            continue;
        }
        if scope != QuantifierScope::Unbounded
            && let EdgeKey::Equal { owner, .. } = edge.key
            && owner_set.contains(&owner)
        {
            return TargetCacheability::Uncacheable;
        }
        stack.push((&edge.target, child_quantifier_scope(scope, edge.seal)));
    }
    TargetCacheability::Cacheable
}

/// Check whether `cond` references both a bounded inner slot and an outer slot outside `inner_slots`.
fn condition_links_bounded_and_outer<'a>(
    cond: &'a MatchCondition,
    inner_slots: &FxHashSet<Count>,
    bounded_slots: &FxHashSet<Count>,
    vals: &mut Vec<&'a MatchValue>,
) -> TargetCacheability {
    vals.clear();
    vals.push(&cond.left);
    vals.push(&cond.right);
    let mut touches_bounded = SeenRef::No;
    let mut touches_outer = SeenRef::No;
    while let Some(val) = vals.pop() {
        match val {
            MatchValue::Read(slot, _)
            | MatchValue::LeadingGap(slot)
            | MatchValue::TrailingGap(slot)
            | MatchValue::AncestorCount(slot, _)
            | MatchValue::ChildCount(slot, _) => {
                if bounded_slots.contains(slot) {
                    touches_bounded = SeenRef::Yes;
                }
                if !inner_slots.contains(slot) {
                    touches_outer = SeenRef::Yes;
                }
            }
            MatchValue::Between(lhs, rhs) => {
                if bounded_slots.contains(lhs) || bounded_slots.contains(rhs) {
                    touches_bounded = SeenRef::Yes;
                }
                if !inner_slots.contains(lhs) || !inner_slots.contains(rhs) {
                    touches_outer = SeenRef::Yes;
                }
            }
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
            | MatchValue::CountInFile(inner)
            | MatchValue::Maximum(Series::Value(inner))
            | MatchValue::DistinctCount(Series::Value(inner)) => vals.push(inner),
            MatchValue::Tuple(items) => vals.extend(items.iter()),
            MatchValue::Concat(lhs, rhs)
            | MatchValue::Add(lhs, rhs)
            | MatchValue::Subtract(lhs, rhs) => {
                vals.push(lhs);
                vals.push(rhs);
            }
            MatchValue::Path(_)
            | MatchValue::Bytes(_)
            | MatchValue::ByteSet(_)
            | MatchValue::TupleSet(_)
            | MatchValue::Number(_)
            | MatchValue::Maximum(_)
            | MatchValue::DistinctCount(_) => {}
        }
        if touches_bounded == SeenRef::Yes && touches_outer == SeenRef::Yes {
            return TargetCacheability::Uncacheable;
        }
    }
    TargetCacheability::Cacheable
}

/// Analyze whether `target` can safely build a cacheable `KeyedNested` descendant index.
pub(super) fn analyze_nested_desc_cacheability(
    target: &StructuralMatch,
    owner_set: &FxHashSet<Count>,
    conditions: &[MatchCondition],
) -> TargetCacheSummary {
    let mut inner_slots = FxHashSet::default();
    let mut bounded_slots = FxHashSet::default();
    let mut cardinality_slots = FxHashSet::default();
    let mut stack = vec![(target, QuantifierScope::Unbounded)];
    while let Some((shape, scope)) = stack.pop() {
        let slot_opt = match shape.capture {
            CaptureMode::Project => Some(Count(0)),
            CaptureMode::Operand(slot) | CaptureMode::KeyOnly(slot) => Some(slot),
            CaptureMode::Local => None,
        };
        if scope != QuantifierScope::BoundedNonBinding
            && let Some(slot) = slot_opt
        {
            inner_slots.extend([slot]);
            if scope != QuantifierScope::Unbounded {
                bounded_slots.extend([slot]);
            }
            if scope == QuantifierScope::BoundedCardinality {
                cardinality_slots.extend([slot]);
            }
        }
        if scope != QuantifierScope::Unbounded
            && shape_has_outer_join(shape, owner_set) == TargetCacheability::Uncacheable
        {
            return TargetCacheSummary {
                bounded_ok: TargetCacheability::Uncacheable,
                cardinality_slots,
            };
        }
        if push_cache_scan_edges(shape, scope, owner_set, &mut stack)
            == TargetCacheability::Uncacheable
        {
            return TargetCacheSummary {
                bounded_ok: TargetCacheability::Uncacheable,
                cardinality_slots,
            };
        }
    }
    if bounded_slots.is_empty() {
        return TargetCacheSummary {
            bounded_ok: TargetCacheability::Cacheable,
            cardinality_slots,
        };
    }
    let mut vals = Vec::new();
    for cond in conditions {
        if condition_links_bounded_and_outer(cond, &inner_slots, &bounded_slots, &mut vals)
            == TargetCacheability::Uncacheable
        {
            return TargetCacheSummary {
                bounded_ok: TargetCacheability::Uncacheable,
                cardinality_slots,
            };
        }
    }
    TargetCacheSummary {
        bounded_ok: TargetCacheability::Cacheable,
        cardinality_slots,
    }
}

/// Whether `sibling` resolves to `target`'s own whole root capture (making the key `KeyedRoot`).
pub(super) fn classify_key_target(target: &StructuralMatch, sibling: Count) -> RootKeyTarget {
    let has_capture_group = target
        .tests
        .iter()
        .any(|test| matches!(test, StructuralTest::Capture(_)));
    if has_capture_group {
        return RootKeyTarget::Nested;
    }
    let is_root = match target.capture {
        CaptureMode::Project => sibling == Count(0),
        CaptureMode::Operand(slot) | CaptureMode::KeyOnly(slot) => sibling == slot,
        CaptureMode::Local => false,
    };
    if is_root {
        RootKeyTarget::Root
    } else {
        RootKeyTarget::Nested
    }
}
