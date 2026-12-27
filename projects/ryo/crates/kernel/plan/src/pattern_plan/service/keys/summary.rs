//! Single-pass O(S) bottom-up summary of a `StructuralMatch` tree for linear-time key inference.

use super::super::super::schema::{KeyIndexability, SlotPresence};
use super::super::super::types::{
    CaptureMode, Comparison, MatchProperty, Seal, StructuralEdge, StructuralMatch, StructuralTest,
};
use super::cacheable::{SealBinding, SeenRef, ShapeSlot, seal_binding, shape_capture_slot};
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_table::table::types::Count;

/// Per-shape precomputed bottom-up facts indexed by dense preorder `ShapeId`.
#[derive(Clone, Copy)]
pub(super) struct ShapeSummary {
    /// Exclusive end of this shape's preorder subtree range `[id, tout)`.
    pub(super) tout: usize,
    /// Number of enclosing `NonBinding` (`Absent` / `Count(0)`) edges above this shape.
    pub(super) non_binding_depth: u32,
    /// Starting offset of this shape's child edge targets in `PatternTreeSummary::edge_targets`.
    pub(super) edge_start: usize,
    /// Raised when `shape` or any binding descendant binds a user slot (`Project` or `Operand`).
    pub(super) has_user_bound: SeenRef,
    /// Raised when `shape` or any `Seal::Exists` descendant has an indexable inline equality join.
    pub(super) has_inline_eq_join: SeenRef,
    /// Raised when any binding edge in `shape`'s subtree has a bounded quantifier seal.
    pub(super) has_bounded_quantifier: SeenRef,
    /// Direct user slot (`Project` or `Operand`) bound on this shape itself.
    pub(super) direct_user_slot: ShapeSlot,
}

/// Contiguous slice range inside `PatternTreeSummary::slot_entries` for one capture slot.
#[derive(Clone, Copy)]
struct SlotRange {
    /// Start index into `slot_entries`.
    start: usize,
    /// Number of sorted `(shape_id, non_binding_depth)` entries for this slot.
    len: usize,
}

/// Precomputed single-pass O(S) summary of a `StructuralMatch` tree using flat CSR slot storage.
pub(super) struct PatternTreeSummary {
    /// Per-shape summary indexed by dense preorder `shape_id`.
    shapes: Vec<ShapeSummary>,
    /// Flat array of child target `shape_id`s indexed by `shapes[id].edge_start + edge_idx`.
    edge_targets: Vec<usize>,
    /// Flat CSR range metadata for each capture slot's sorted binding occurrences.
    slot_ranges: FxHashMap<Count, SlotRange>,
    /// Flat array of `(shape_id, non_binding_depth)` pairs sorted by `shape_id` per slot range.
    slot_entries: Vec<(usize, u32)>,
}

/// Explicit DFS frame used during iterative O(S) `PatternTreeSummary::build`.
enum SummaryStep<'a> {
    /// Enter `shape` for the first time, assigning its preorder `shape_id`.
    Enter {
        /// Borrowed shape node being entered.
        shape: &'a StructuralMatch,
        /// Parent shape's flat slot inside `edge_targets` (`usize::MAX` for root).
        parent_edge_slot: usize,
        /// Number of enclosing `NonBinding` edges above `shape`.
        non_binding_depth: u32,
    },
    /// Leave `shape_id` after all child shapes have been summarized.
    Leave {
        /// Preorder identifier of the completing shape.
        shape_id: usize,
        /// Borrowed edge list of `shape_id` for bottom-up aggregation.
        edges: &'a [StructuralEdge],
    },
}

/// Return `SeenRef::Yes` if `shape` has at least one indexable inline equality join and no `Capture`.
fn shape_has_inline_eq_join(shape: &StructuralMatch) -> SeenRef {
    let mut found = SeenRef::No;
    for test in &shape.tests {
        match test {
            StructuralTest::Capture(_) => return SeenRef::No,
            StructuralTest::Join {
                self_prop,
                other_prop,
                comparison: Comparison::Equal,
                ..
            } if self_prop == other_prop
                && *self_prop != MatchProperty::FieldIndex
                && KeyIndexability::from(*self_prop) == KeyIndexability::Indexable =>
            {
                found = SeenRef::Yes;
            }
            StructuralTest::Matches(_)
            | StructuralTest::Excludes(_)
            | StructuralTest::Tag(_)
            | StructuralTest::OpSpelling(_)
            | StructuralTest::ExcludeOpSpelling(_)
            | StructuralTest::Source(_)
            | StructuralTest::SourceOneOf(_)
            | StructuralTest::ExcludeSourceOneOf(_)
            | StructuralTest::StartsWith(_)
            | StructuralTest::NotStartsWith(_)
            | StructuralTest::EndsWith(_)
            | StructuralTest::NotEndsWith(_)
            | StructuralTest::Line(_)
            | StructuralTest::LineHead
            | StructuralTest::Fact { .. }
            | StructuralTest::Join { .. } => {}
        }
    }
    found
}

/// Extract the direct user-visible capture slot (`Project` or `Operand`, excluding `KeyOnly`).
const fn direct_user_slot(shape: &StructuralMatch) -> ShapeSlot {
    match shape.capture {
        CaptureMode::Project => ShapeSlot::Slot(Count(0)),
        CaptureMode::Operand(slot) => ShapeSlot::Slot(slot),
        CaptureMode::Local | CaptureMode::KeyOnly(_) => ShapeSlot::None,
    }
}

/// Combine two `SeenRef` flags with logical OR.
const fn seen_or(lhs: SeenRef, rhs: SeenRef) -> SeenRef {
    match (lhs, rhs) {
        (SeenRef::Yes, _) | (_, SeenRef::Yes) => SeenRef::Yes,
        (SeenRef::No, SeenRef::No) => SeenRef::No,
    }
}

/// Closed lookup result for a shape's outgoing edge target `shape_id`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum EdgeTargetId {
    /// Edge index or shape identifier was out of bounds.
    Absent,
    /// Dense preorder `shape_id` of the child edge target.
    At(usize),
}

/// Current open slot run while building CSR ranges in a single linear pass.
#[derive(Clone, Copy)]
enum ActiveSlotRun {
    /// No entries processed yet.
    Empty,
    /// Active run for `slot` starting at `start`.
    Run {
        /// Capture slot being grouped.
        slot: Count,
        /// Start offset inside `slot_entries`.
        start: usize,
    },
}

/// Cohesive builder assembling `PatternTreeSummary` in one iterative DFS pass.
struct SummaryBuilder {
    /// Per-shape summary entries in preorder.
    shapes: Vec<ShapeSummary>,
    /// Flat child edge target table.
    edge_targets: Vec<usize>,
    /// Flat unsorted `(slot, shape_id, non_binding_depth)` binding tuples collected during DFS.
    raw_bindings: Vec<(Count, usize, u32)>,
}

impl SummaryBuilder {
    /// Propagate bottom-up flags from `edges` into `self.shapes[shape_id]` on DFS exit.
    fn finalize_shape(&mut self, shape_id: usize, edges: &[StructuralEdge]) {
        let tout = self.shapes.len();
        let Some(base) = self.shapes.get(shape_id).copied() else {
            return;
        };
        let mut has_user_bound = base.has_user_bound;
        let mut has_inline_eq_join = base.has_inline_eq_join;
        let mut has_bounded_quantifier = base.has_bounded_quantifier;
        for (offset, edge) in edges.iter().enumerate() {
            let Some(&child_id) = self.edge_targets.get(base.edge_start + offset) else {
                continue;
            };
            let Some(child) = self.shapes.get(child_id).copied() else {
                continue;
            };
            if seal_binding(edge.seal) == SealBinding::Binds {
                has_user_bound = seen_or(has_user_bound, child.has_user_bound);
                if edge.seal != Seal::Exists {
                    has_bounded_quantifier = SeenRef::Yes;
                }
                has_bounded_quantifier =
                    seen_or(has_bounded_quantifier, child.has_bounded_quantifier);
            }
            if edge.seal == Seal::Exists {
                has_inline_eq_join = seen_or(has_inline_eq_join, child.has_inline_eq_join);
            }
        }
        if let Some(entry) = self.shapes.get_mut(shape_id) {
            entry.tout = tout;
            entry.has_user_bound = has_user_bound;
            entry.has_inline_eq_join = has_inline_eq_join;
            entry.has_bounded_quantifier = has_bounded_quantifier;
        }
    }

    /// Freeze `self` into a flat CSR `PatternTreeSummary` in a single linear pass.
    fn finish(mut self) -> PatternTreeSummary {
        self.raw_bindings
            .sort_unstable_by_key(|&(slot, shape_id, _)| (usize::from(slot), shape_id));
        let mut slot_entries = Vec::with_capacity(self.raw_bindings.len());
        let mut slot_ranges: FxHashMap<Count, SlotRange> = FxHashMap::with_hasher(FxBuildHasher);
        let mut active = ActiveSlotRun::Empty;
        for (slot, shape_id, nb) in self.raw_bindings {
            let entry_pos = slot_entries.len();
            slot_entries.push((shape_id, nb));
            match active {
                ActiveSlotRun::Empty => {
                    active = ActiveSlotRun::Run {
                        slot,
                        start: entry_pos,
                    };
                }
                ActiveSlotRun::Run {
                    slot: prev_slot,
                    start,
                } if prev_slot != slot => {
                    slot_ranges.extend([(
                        prev_slot,
                        SlotRange {
                            start,
                            len: entry_pos.saturating_sub(start),
                        },
                    )]);
                    active = ActiveSlotRun::Run {
                        slot,
                        start: entry_pos,
                    };
                }
                ActiveSlotRun::Run { .. } => {}
            }
        }
        if let ActiveSlotRun::Run { slot, start } = active {
            let len = slot_entries.len().saturating_sub(start);
            slot_ranges.extend([(slot, SlotRange { start, len })]);
        }
        PatternTreeSummary {
            shapes: self.shapes,
            edge_targets: self.edge_targets,
            slot_ranges,
            slot_entries,
        }
    }
}

impl PatternTreeSummary {
    /// Build a reusable O(S) bottom-up summary of `root` in one iterative DFS pass.
    pub(super) fn build(root: &StructuralMatch) -> Self {
        let mut builder = SummaryBuilder {
            shapes: Vec::with_capacity(8_usize),
            edge_targets: Vec::with_capacity(8_usize),
            raw_bindings: Vec::with_capacity(4_usize),
        };
        let mut stack: Vec<SummaryStep<'_>> = Vec::with_capacity(8_usize);
        stack.push(SummaryStep::Enter {
            shape: root,
            parent_edge_slot: usize::MAX,
            non_binding_depth: 0,
        });
        while let Some(step) = stack.pop() {
            match step {
                SummaryStep::Enter {
                    shape,
                    parent_edge_slot,
                    non_binding_depth,
                } => {
                    let shape_id = builder.shapes.len();
                    if let Some(target_slot) = builder.edge_targets.get_mut(parent_edge_slot) {
                        *target_slot = shape_id;
                    }
                    let user_slot = direct_user_slot(shape);
                    if let ShapeSlot::Slot(slot) = shape_capture_slot(shape) {
                        builder
                            .raw_bindings
                            .push((slot, shape_id, non_binding_depth));
                    }
                    let edge_start = builder.edge_targets.len();
                    builder
                        .edge_targets
                        .resize(edge_start + shape.edges.len(), 0);
                    builder.shapes.push(ShapeSummary {
                        tout: shape_id + 1,
                        non_binding_depth,
                        edge_start,
                        has_user_bound: if matches!(user_slot, ShapeSlot::Slot(_)) {
                            SeenRef::Yes
                        } else {
                            SeenRef::No
                        },
                        has_inline_eq_join: shape_has_inline_eq_join(shape),
                        has_bounded_quantifier: SeenRef::No,
                        direct_user_slot: user_slot,
                    });
                    if !shape.edges.is_empty() {
                        stack.push(SummaryStep::Leave {
                            shape_id,
                            edges: &shape.edges,
                        });
                        stack.extend(shape.edges.iter().enumerate().rev().map(|(offset, edge)| {
                            let child_nb = if seal_binding(edge.seal) == SealBinding::NonBinding {
                                non_binding_depth.saturating_add(1)
                            } else {
                                non_binding_depth
                            };
                            SummaryStep::Enter {
                                shape: &edge.target,
                                parent_edge_slot: edge_start + offset,
                                non_binding_depth: child_nb,
                            }
                        }));
                    }
                }
                SummaryStep::Leave { shape_id, edges } => {
                    builder.finalize_shape(shape_id, edges);
                }
            }
        }
        builder.finish()
    }

    /// Return the target `shape_id` of `shape_id`'s `edge_idx`-th outgoing edge.
    #[inline]
    pub(super) fn edge_target(&self, shape_id: usize, edge_idx: usize) -> EdgeTargetId {
        match self
            .shapes
            .get(shape_id)
            .and_then(|summary| self.edge_targets.get(summary.edge_start + edge_idx))
            .copied()
        {
            Some(target_id) => EdgeTargetId::At(target_id),
            None => EdgeTargetId::Absent,
        }
    }

    /// Return whether `shape_id` or any binding descendant binds a user capture slot in O(1).
    #[inline]
    pub(super) fn has_user_bound(&self, shape_id: usize) -> SeenRef {
        self.shapes
            .get(shape_id)
            .map_or(SeenRef::No, |summary| summary.has_user_bound)
    }

    /// Return whether `shape_id` or any `Seal::Exists` descendant has an inline equality join in O(1).
    #[inline]
    pub(super) fn has_inline_eq_join(&self, shape_id: usize) -> SeenRef {
        self.shapes
            .get(shape_id)
            .map_or(SeenRef::No, |summary| summary.has_inline_eq_join)
    }

    /// Return whether any binding edge in `shape_id`'s subtree has a bounded quantifier seal in O(1).
    #[inline]
    pub(super) fn has_bounded_quantifier(&self, shape_id: usize) -> SeenRef {
        self.shapes
            .get(shape_id)
            .map_or(SeenRef::No, |summary| summary.has_bounded_quantifier)
    }

    /// Return the direct user capture slot bound on `shape_id` itself in O(1).
    #[inline]
    pub(super) fn direct_user_slot(&self, shape_id: usize) -> ShapeSlot {
        self.shapes
            .get(shape_id)
            .map_or(ShapeSlot::None, |summary| summary.direct_user_slot)
    }

    /// Record a freshly synthesized `KeyOnly(slot)` binding on `shape_id` while preserving sorted order.
    pub(super) fn record_key_slot(&mut self, shape_id: usize, slot: Count) {
        let nb = self
            .shapes
            .get(shape_id)
            .map_or(0, |summary| summary.non_binding_depth);
        let Some(span) = self.slot_ranges.get(&slot).copied() else {
            let start = self.slot_entries.len();
            self.slot_entries.push((shape_id, nb));
            self.slot_ranges
                .extend([(slot, SlotRange { start, len: 1 })]);
            return;
        };
        let end = span.start.saturating_add(span.len);
        let Some(existing) = self.slot_entries.get(span.start..end) else {
            return;
        };
        let pos = existing.partition_point(|&(tin, _)| tin < shape_id);
        if existing.get(pos).is_some_and(|&(tin, _)| tin == shape_id) {
            return;
        }
        let new_start = self.slot_entries.len();
        let split = span.start.saturating_add(pos);
        self.slot_entries.reserve(span.len + 1_usize);
        self.slot_entries.extend_from_within(span.start..split);
        self.slot_entries.push((shape_id, nb));
        self.slot_entries.extend_from_within(split..end);
        self.slot_ranges.extend([(
            slot,
            SlotRange {
                start: new_start,
                len: span.len + 1_usize,
            },
        )]);
    }

    /// Return `SlotPresence::Bound` iff `slot` is bound via binding edges inside `shape_id`'s subtree.
    #[inline]
    pub(super) fn slot_presence(&self, shape_id: usize, slot: Count) -> SlotPresence {
        let Some(summary) = self.shapes.get(shape_id) else {
            return SlotPresence::Absent;
        };
        let Some(&span) = self.slot_ranges.get(&slot) else {
            return SlotPresence::Absent;
        };
        let end = span.start.saturating_add(span.len);
        let Some(list) = self.slot_entries.get(span.start..end) else {
            return SlotPresence::Absent;
        };
        let pos = list.partition_point(|&(tin, _)| tin < shape_id);
        let Some(tail) = list.get(pos..) else {
            return SlotPresence::Absent;
        };
        for &(tin, nb) in tail {
            if tin >= summary.tout {
                break;
            }
            if nb == summary.non_binding_depth {
                return SlotPresence::Bound;
            }
        }
        SlotPresence::Absent
    }
}
