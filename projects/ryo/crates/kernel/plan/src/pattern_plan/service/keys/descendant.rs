//! Descendant edge key inference and nested inline join promotion helpers.

use super::super::super::schema::{EnclosingSeal, InferredEdgeKey, KeyIndexability};
use super::super::super::types::{
    CaptureMode, Comparison, EdgeKey, EdgePath, MatchElement, MatchProperty, Navigation, Seal,
    StructuralEdge, StructuralMatch, StructuralTest, WrapperField,
};
use super::KeyInferState;
use super::cacheable::{
    RootKeyTarget, SeenRef, TargetCacheability, analyze_nested_desc_cacheability,
    classify_key_target,
};
use super::summary::{EdgeTargetId, PatternTreeSummary};
use rustc_hash::FxHashSet;
use ryo_relations::description::types::{FieldMultiplicity, MultiValuedFields};
use ryo_ryoql::query_tokens::types::WordText;
use ryo_table::table::types::Count;
use std::fmt::Write as _;

/// Whether an intermediate path inside a keyed descendant edge can fan out across multiple nodes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PathFanout {
    /// Every edge along the path visits at most one candidate.
    Single,
    /// At least one edge along the path may visit multiple candidates.
    Multiple,
}

/// Whether a descendant edge target already exports user captures before key inference.
#[derive(Clone, Copy, PartialEq, Eq)]
enum TargetExportState {
    /// Target has no user-bound captures; it lowers as a short-circuiting probe.
    ProbeOnly,
    /// Target exports at least one user-bound capture.
    Exporting,
}

/// Result of searching a single shape's inline `StructuralTest::Join` list for an indexable equality.
enum InlineJoinFound {
    /// No eligible inline equality join was found on this shape.
    Absent,
    /// Found an eligible inline equality join at `test_idx`.
    Found {
        /// Index of the promoted `StructuralTest::Join` inside `shape.tests`.
        test_idx: usize,
        /// Already-bound enclosing or prior-sibling owner slot.
        owner: Count,
        /// Shared indexable property.
        property: MatchProperty,
    },
}

/// Result of locating a nested inline `StructuralTest::Join` to promote onto a descendant edge.
enum PromotedInlineJoin<'a> {
    /// No promotable nested inline equality join was found.
    Absent,
    /// Found a promotable join on `shape` at `test_idx`.
    Found {
        /// Preorder summary identifier of `shape`.
        shape_id: usize,
        /// Shape owning the promoted inline join.
        shape: &'a mut StructuralMatch,
        /// Index of the promoted join inside `shape.tests`.
        test_idx: usize,
        /// Already-bound owner slot.
        owner: Count,
        /// Shared indexable property.
        property: MatchProperty,
    },
}

/// Optional cached cacheability verdict computed during descendant key inference.
#[derive(Clone, Copy, PartialEq, Eq)]
enum CachedVerdict {
    /// Not yet evaluated for this descendant target.
    Unevaluated,
    /// Already evaluated with this verdict.
    Evaluated(TargetCacheability),
}

/// Classify whether navigating `edge` can visit multiple candidates per owner element.
fn nested_edge_fanout(edge: &StructuralEdge, multi_valued_fields: MultiValuedFields) -> PathFanout {
    let mut through_multi = PathFanout::Single;
    match &edge.through {
        EdgePath::Direct | EdgePath::Outside(_) => {}
        EdgePath::Through(wrapper) => {
            if multi_valued_fields.multiplicity(wrapper.field) == FieldMultiplicity::Multiple {
                through_multi = PathFanout::Multiple;
            }
        }
        EdgePath::ThroughAny(branches) => {
            for branch in branches {
                let multi = match branch.field {
                    WrapperField::Any => PathFanout::Multiple,
                    WrapperField::Field(field) => {
                        if multi_valued_fields.multiplicity(field) == FieldMultiplicity::Multiple {
                            PathFanout::Multiple
                        } else {
                            PathFanout::Single
                        }
                    }
                };
                if multi == PathFanout::Multiple {
                    through_multi = PathFanout::Multiple;
                    break;
                }
            }
        }
    }
    let is_multi_field = matches!(
        edge.navigation,
        Navigation::Field(field)
            if multi_valued_fields.multiplicity(field) == FieldMultiplicity::Multiple
    );
    if matches!(
        edge.navigation,
        Navigation::Descendant
            | Navigation::Child
            | Navigation::After
            | Navigation::Before
            | Navigation::Ancestor
    ) || through_multi == PathFanout::Multiple
        || is_multi_field
    {
        PathFanout::Multiple
    } else {
        PathFanout::Single
    }
}

/// Find the first inline `StructuralTest::Join` equality on `shape` eligible for a descendant key.
fn find_inline_desc_join(shape: &StructuralMatch, owner_set: &FxHashSet<Count>) -> InlineJoinFound {
    for test in &shape.tests {
        if matches!(test, StructuralTest::Capture(_)) {
            return InlineJoinFound::Absent;
        }
    }
    for (test_idx, test) in shape.tests.iter().enumerate() {
        let StructuralTest::Join {
            other_slot,
            other_prop,
            self_prop,
            comparison: Comparison::Equal,
        } = test
        else {
            continue;
        };
        if self_prop != other_prop
            || *self_prop == MatchProperty::FieldIndex
            || KeyIndexability::from(*self_prop) != KeyIndexability::Indexable
            || !owner_set.contains(other_slot)
        {
            continue;
        }
        return InlineJoinFound::Found {
            test_idx,
            owner: *other_slot,
            property: *self_prop,
        };
    }
    InlineJoinFound::Absent
}

/// Iterative searcher locating a promotable nested inline `StructuralTest::Join` along `Seal::Exists` edges.
struct NestedJoinFinder<'a, 'b> {
    /// Precomputed bottom-up pattern summary.
    summary: &'a PatternTreeSummary,
    /// Visible owner slots eligible as join partners.
    owner_set: &'a FxHashSet<Count>,
    /// Multi-valued field metadata.
    multi_valued_fields: MultiValuedFields,
    /// Whether the enclosing descendant target exports user captures.
    export_state: TargetExportState,
    /// Explicit traversal stack of `(shape_id, shape_mut, cumulative_fanout)`.
    stack: Vec<(usize, &'b mut StructuralMatch, PathFanout)>,
    /// Total nested shapes visited during this search.
    visits: usize,
}

impl<'b> NestedJoinFinder<'_, 'b> {
    /// Push `Seal::Exists` unkeyed children of `cur` whose subtrees contain inline equality joins.
    fn push_exists_children(
        &mut self,
        cur_id: usize,
        cur: &'b mut StructuralMatch,
        path_fanout: PathFanout,
    ) {
        for (edge_idx, child) in cur.edges.iter_mut().enumerate().rev() {
            if child.seal == Seal::Exists && child.key == EdgeKey::Unkeyed {
                let EdgeTargetId::At(child_id) = self.summary.edge_target(cur_id, edge_idx) else {
                    continue;
                };
                if self.summary.has_inline_eq_join(child_id) == SeenRef::No {
                    continue;
                }
                let next_fanout = if path_fanout == PathFanout::Multiple
                    || nested_edge_fanout(child, self.multi_valued_fields) == PathFanout::Multiple
                {
                    PathFanout::Multiple
                } else {
                    PathFanout::Single
                };
                self.stack.push((child_id, &mut child.target, next_fanout));
            }
        }
    }

    /// Run the iterative DFS and return `(found, visits)`.
    fn search(
        mut self,
        target_id: usize,
        target: &'b mut StructuralMatch,
    ) -> (PromotedInlineJoin<'b>, usize) {
        self.push_exists_children(target_id, target, PathFanout::Single);
        while let Some((cur_id, cur, path_fanout)) = self.stack.pop() {
            self.visits = self.visits.saturating_add(1);
            let local_safe = matches!(cur.capture, CaptureMode::Project | CaptureMode::Operand(_))
                || self.export_state == TargetExportState::ProbeOnly
                || path_fanout == PathFanout::Single;
            if local_safe
                && let InlineJoinFound::Found {
                    test_idx,
                    owner,
                    property,
                } = find_inline_desc_join(cur, self.owner_set)
            {
                return (
                    PromotedInlineJoin::Found {
                        shape_id: cur_id,
                        shape: cur,
                        test_idx,
                        owner,
                        property,
                    },
                    self.visits,
                );
            }
            self.push_exists_children(cur_id, cur, path_fanout);
        }
        (PromotedInlineJoin::Absent, self.visits)
    }
}

/// Cohesive allocator minting synthetic `KeyOnly` capture slots and updating `PatternTreeSummary`.
struct InlineSlotAllocator<'a> {
    /// Mutable dense capture slot table.
    names: &'a mut Vec<WordText>,
    /// Mutable tree summary tracking per-slot bindings.
    summary: &'a mut PatternTreeSummary,
}

impl InlineSlotAllocator<'_> {
    /// Allocate or reuse a dense capture slot on `shape` for an inferred inline `EdgeKey::Equal`.
    fn alloc_key_slot(&mut self, shape_id: usize, shape: &mut StructuralMatch) -> Count {
        match shape.capture {
            CaptureMode::Project => Count(0),
            CaptureMode::Operand(index) | CaptureMode::KeyOnly(index) => index,
            CaptureMode::Local => {
                let index = Count::from(self.names.len());
                let mut label = String::with_capacity(24);
                label.push_str("__key_slot_");
                if write!(label, "{}", usize::from(index)).is_err() {
                    // Writing to an in-memory String is infallible.
                }
                self.names.push(WordText::from(label));
                shape.capture = CaptureMode::KeyOnly(index);
                self.summary.record_key_slot(shape_id, index);
                index
            }
        }
    }
}

/// Cohesive context binding key-inference state and one descendant edge under inspection.
pub(super) struct DescendantKeyCtx<'a, 'b> {
    /// Shared mutable key-inference state.
    pub(super) state: &'a mut KeyInferState<'b>,
    /// Candidate node-only `Navigation::Descendant` edge.
    pub(super) edge: &'a mut StructuralEdge,
}

impl DescendantKeyCtx<'_, '_> {
    /// Try to infer an `EdgeKey::Equal` on `self.edge` from top-level `conditions`.
    fn try_infer_condition_key(
        &mut self,
        has_bounded: SeenRef,
        use_restricted: SeenRef,
    ) -> CachedVerdict {
        let owner_set = if use_restricted == SeenRef::Yes {
            &self.state.restricted_owners
        } else {
            &self.state.owner_set
        };
        let inferred = InferredEdgeKey::from((&*self.edge, self.state.conditions, owner_set)).0;
        let EdgeKey::Equal { sibling, .. } = inferred else {
            return CachedVerdict::Unevaluated;
        };
        if classify_key_target(&self.edge.target, sibling) == RootKeyTarget::Root
            || has_bounded == SeenRef::No
        {
            self.edge.key = inferred;
            return CachedVerdict::Evaluated(TargetCacheability::Cacheable);
        }
        let summary =
            analyze_nested_desc_cacheability(&self.edge.target, owner_set, self.state.conditions);
        self.state.shape_visits = self.state.shape_visits.saturating_add(summary.visits);
        if summary.bounded_ok == TargetCacheability::Cacheable
            && !summary.cardinality_slots.contains(&sibling)
        {
            self.edge.key = inferred;
        }
        CachedVerdict::Evaluated(summary.bounded_ok)
    }

    /// Borrow the active owner-slot set (`restricted_owners` or `owner_set`).
    const fn active_owners(&self, use_restricted: SeenRef) -> &FxHashSet<Count> {
        match use_restricted {
            SeenRef::Yes => &self.state.restricted_owners,
            SeenRef::No => &self.state.owner_set,
        }
    }

    /// Infer an acyclic `EdgeKey::Equal` on `self.edge`.
    pub(super) fn infer(
        &mut self,
        target_id: usize,
        enclosing: EnclosingSeal,
        use_restricted: SeenRef,
    ) {
        if self.edge.target.element != MatchElement::Node
            || self.active_owners(use_restricted).is_empty()
        {
            return;
        }
        if let InlineJoinFound::Found {
            owner, property, ..
        } = find_inline_desc_join(&self.edge.target, self.active_owners(use_restricted))
        {
            let mut allocator = InlineSlotAllocator {
                names: self.state.names,
                summary: &mut self.state.summary,
            };
            let sibling = allocator.alloc_key_slot(target_id, &mut self.edge.target);
            self.edge.key = EdgeKey::Equal {
                sibling,
                owner,
                property,
            };
            return;
        }
        let has_bounded = self.state.summary.has_bounded_quantifier(target_id);
        let mut cached_verdict = CachedVerdict::Unevaluated;
        if enclosing == EnclosingSeal::ExistsOnly
            && self.edge.seal == Seal::Exists
            && !self.state.conditions.is_empty()
            && self.state.summary.has_user_bound(target_id) == SeenRef::Yes
        {
            cached_verdict = self.try_infer_condition_key(has_bounded, use_restricted);
            if self.edge.key != EdgeKey::Unkeyed {
                return;
            }
        }
        if cached_verdict == CachedVerdict::Evaluated(TargetCacheability::Uncacheable)
            || self.state.summary.has_inline_eq_join(target_id) == SeenRef::No
        {
            return;
        }
        let export_state = if self.state.summary.has_user_bound(target_id) == SeenRef::No {
            TargetExportState::ProbeOnly
        } else {
            TargetExportState::Exporting
        };
        if has_bounded == SeenRef::Yes && cached_verdict == CachedVerdict::Unevaluated {
            let summary = analyze_nested_desc_cacheability(
                &self.edge.target,
                self.active_owners(use_restricted),
                self.state.conditions,
            );
            self.state.shape_visits = self.state.shape_visits.saturating_add(summary.visits);
            if summary.bounded_ok == TargetCacheability::Uncacheable {
                return;
            }
        }
        let owner_set = match use_restricted {
            SeenRef::Yes => &self.state.restricted_owners,
            SeenRef::No => &self.state.owner_set,
        };
        let (found, nested_visits) = NestedJoinFinder {
            summary: &self.state.summary,
            owner_set,
            multi_valued_fields: self.state.multi_valued_fields,
            export_state,
            stack: Vec::with_capacity(4_usize),
            visits: 0_usize,
        }
        .search(target_id, &mut self.edge.target);
        self.state.shape_visits = self.state.shape_visits.saturating_add(nested_visits);
        let PromotedInlineJoin::Found {
            shape_id,
            shape: cur,
            test_idx,
            owner,
            property,
        } = found
        else {
            return;
        };
        let mut allocator = InlineSlotAllocator {
            names: self.state.names,
            summary: &mut self.state.summary,
        };
        let sibling = allocator.alloc_key_slot(shape_id, cur);
        drop(cur.tests.remove(test_idx));
        self.edge.key = EdgeKey::Equal {
            sibling,
            owner,
            property,
        };
    }
}
