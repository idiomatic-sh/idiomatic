//! Monotonic span-descent node locator with per-file cache for O(1) repeated semantic edge lookups.

mod child_index;

use super::super::constants::{
    LOCATE_CHILDREN_SOFT_CAP, LOCATE_ENTRIES_SOFT_CAP, LOCATE_PENDING_SOFT_CAP,
};
use super::super::types::{
    AnnotationOrigin, PackedOrigin, ParentNode, PyNode, ScopedSpan, SpanKey, StringAnnotations,
};
use super::semantic_types::SemanticTarget;
use crate::domain::labels::types::Field;
use child_index::{CachedChildren, ParentCacheKey};
use ruff_python_ast::{AnyNodeRef, NodeKind as RuffNodeKind};
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::walk::concepts::syntax_tree::schema::NodeLookup;
use ryo_language::{FieldCode, Offset};

/// High-water capacity cap for caller-supplied ancestor chains after failed-descent truncation.
const ANCESTORS_RETAIN_CAP: usize = 256_usize;

/// Compact `'static` cached outcome referencing nodes stored in [`LocateCache::node_arena`].
#[derive(Clone, Copy, Debug)]
pub(super) enum CachedLocateSlot {
    /// Target identity does not map to a tree `PyNode`.
    Absent,
    /// Target `PyNode` stored at `LocateCache::node_arena[node_idx]`.
    NodeOnly {
        /// Index of the resolved `PyNode` inside `LocateCache::node_arena`.
        node_idx: u32,
    },
    /// Target `PyNode` and its root-to-parent ancestors stored contiguously in `node_arena`.
    WithAncestors {
        /// Index of the resolved `PyNode` inside `LocateCache::node_arena`.
        node_idx: u32,
        /// Start offset of the ancestor slice inside `LocateCache::node_arena`.
        anc_start: u32,
        /// Number of ancestor nodes stored at `anc_start..anc_start + anc_len`.
        anc_len: u32,
    },
}

/// Reusable worker-local `'static` hash tables and stacks backing [`LocateCache`] across files.
#[derive(Debug)]
pub(in super::super) struct LocateScratch {
    /// Memoized `SemanticTarget -> CachedLocateSlot` entries for the current file.
    entries: FxHashMap<SemanticTarget, CachedLocateSlot>,
    /// Reusable pending-target stack for nested stringized annotation sub-AST resolution.
    pending: Vec<SemanticTarget>,
    /// Memoized sorted direct-child ranges per visited parent.
    children_by_parent: FxHashMap<ParentCacheKey, CachedChildren>,
}

impl LocateScratch {
    /// Construct empty reusable locate scratch with zero eager heap allocations.
    pub(in super::super) fn new() -> Self {
        Self {
            entries: FxHashMap::with_hasher(FxBuildHasher),
            pending: Vec::new(),
            children_by_parent: FxHashMap::with_hasher(FxBuildHasher),
        }
    }

    /// Clear all per-file locate maps and shrink oversized capacities back to bounded soft caps.
    pub(in super::super) fn reset_bounded(&mut self) {
        self.entries.clear();
        if self.entries.capacity() > LOCATE_ENTRIES_SOFT_CAP {
            self.entries.shrink_to(LOCATE_ENTRIES_SOFT_CAP);
        }
        self.pending.clear();
        if self.pending.capacity() > LOCATE_PENDING_SOFT_CAP {
            self.pending.shrink_to(LOCATE_PENDING_SOFT_CAP);
        }
        self.children_by_parent.clear();
        if self.children_by_parent.capacity() > LOCATE_CHILDREN_SOFT_CAP {
            self.children_by_parent.shrink_to(LOCATE_CHILDREN_SOFT_CAP);
        }
    }

    /// Measure retained heap capacity bytes across all reusable locate scratch containers (telemetry tests).
    #[cfg(test)]
    pub(in super::super) fn retained_capacity_bytes(&self) -> usize {
        self.entries
            .capacity()
            .saturating_mul(size_of::<(SemanticTarget, CachedLocateSlot)>())
            .saturating_add(
                self.pending
                    .capacity()
                    .saturating_mul(size_of::<SemanticTarget>()),
            )
            .saturating_add(
                self.children_by_parent
                    .capacity()
                    .saturating_mul(size_of::<(ParentCacheKey, CachedChildren)>()),
            )
    }

    /// Upper bound on retained `LocateScratch` bytes derived from soft caps (telemetry tests).
    #[cfg(test)]
    pub(in super::super) const fn soft_cap_bytes() -> usize {
        let entries_cap = LOCATE_ENTRIES_SOFT_CAP.saturating_mul(2_usize);
        let children_cap = LOCATE_CHILDREN_SOFT_CAP.saturating_mul(2_usize);
        entries_cap
            .saturating_mul(size_of::<(SemanticTarget, CachedLocateSlot)>())
            .saturating_add(LOCATE_PENDING_SOFT_CAP.saturating_mul(size_of::<SemanticTarget>()))
            .saturating_add(
                children_cap.saturating_mul(size_of::<(ParentCacheKey, CachedChildren)>()),
            )
    }
}

/// Per-file cache and per-parent sorted child index for O(log N) semantic edge resolution.
pub(in super::super) struct LocateCache<'ast> {
    /// Borrowed worker-local `'static` hash tables and pending stack (reused across files).
    scratch: &'ast mut LocateScratch,
    /// Single flat per-file arena holding located `PyNode`s, cached ancestors, and sorted child lists.
    node_arena: Vec<PyNode<'ast>>,
}

impl<'ast> LocateCache<'ast> {
    /// Bind a per-file semantic-edge location cache to reusable worker-local `scratch`.
    pub(in super::super) const fn new(scratch: &'ast mut LocateScratch) -> Self {
        Self {
            scratch,
            node_arena: Vec::new(),
        }
    }

    /// Locate the canonical `PyNode` for `target` without recording ancestors.
    pub(in super::super) fn locate_node(
        &mut self,
        root: PyNode<'ast>,
        source_len: Offset,
        annotations: &'ast StringAnnotations,
        target: SemanticTarget,
    ) -> NodeLookup<PyNode<'ast>> {
        let mut locator = Locator {
            cache: self,
            sink: AncestorSink::Ignore,
        };
        locator.resolve(root, source_len, annotations, target)
    }

    /// Locate the canonical `PyNode` for `target` and append its root-to-parent ancestors into `ancestors`.
    pub(in super::super) fn locate_node_with_ancestors(
        &mut self,
        root: PyNode<'ast>,
        source_len: Offset,
        annotations: &'ast StringAnnotations,
        target: SemanticTarget,
        ancestors: &mut Vec<PyNode<'ast>>,
    ) -> NodeLookup<PyNode<'ast>> {
        let mut locator = Locator {
            cache: self,
            sink: AncestorSink::Record(ancestors),
        };
        locator.resolve(root, source_len, annotations, target)
    }
}

/// Outcome of consulting `LocateCache::entries` for one `SemanticTarget`.
enum CacheLookup<'ast> {
    /// No usable cached entry; caller must descend from the tree root.
    Miss,
    /// Cached negative lookup.
    Absent,
    /// Cached positive lookup.
    Found(PyNode<'ast>),
}

/// Closed ancestor-recording policy for node-only vs ancestor-tracking semantic lookups.
enum AncestorSink<'buf, 'ast> {
    /// Discard ancestor chains during descent.
    Ignore,
    /// Record every traversed ancestor into a caller-supplied vector.
    Record(&'buf mut Vec<PyNode<'ast>>),
}

impl<'ast> AncestorSink<'_, 'ast> {
    /// Check `cache` for `target`, appending cached ancestors when recording is active.
    #[inline]
    fn lookup_cache(
        &mut self,
        cache: &LocateCache<'ast>,
        target: SemanticTarget,
    ) -> CacheLookup<'ast> {
        match self {
            Self::Ignore => match cache.scratch.entries.get(&target).copied() {
                Some(CachedLocateSlot::Absent) => CacheLookup::Absent,
                Some(
                    CachedLocateSlot::NodeOnly { node_idx }
                    | CachedLocateSlot::WithAncestors { node_idx, .. },
                ) => usize::try_from(node_idx)
                    .ok()
                    .and_then(|idx| cache.node_arena.get(idx).copied())
                    .map_or(CacheLookup::Miss, CacheLookup::Found),
                None => CacheLookup::Miss,
            },
            Self::Record(buf) => match cache.scratch.entries.get(&target).copied() {
                Some(CachedLocateSlot::Absent) => CacheLookup::Absent,
                Some(CachedLocateSlot::WithAncestors {
                    node_idx,
                    anc_start,
                    anc_len,
                }) => {
                    let Some(node) = usize::try_from(node_idx)
                        .ok()
                        .and_then(|idx| cache.node_arena.get(idx).copied())
                    else {
                        return CacheLookup::Miss;
                    };
                    if let (Ok(lo), Ok(count)) =
                        (usize::try_from(anc_start), usize::try_from(anc_len))
                        && let Some(chain) = cache.node_arena.get(lo..lo.saturating_add(count))
                    {
                        buf.extend_from_slice(chain);
                    }
                    CacheLookup::Found(node)
                }
                Some(CachedLocateSlot::NodeOnly { .. }) | None => CacheLookup::Miss,
            },
        }
    }

    /// Record the current ancestor buffer length before descending into one target.
    #[inline]
    fn mark(&self) -> usize {
        match self {
            Self::Ignore => 0_usize,
            Self::Record(buf) => buf.len(),
        }
    }

    /// Push one traversed ancestor node.
    #[inline]
    fn push(&mut self, node: PyNode<'ast>) {
        if let Self::Record(buf) = self {
            buf.push(node);
        }
    }

    /// Roll back recorded ancestors to `mark` on a failed descent.
    #[inline]
    fn rollback(&mut self, mark: usize) {
        if let Self::Record(buf) = self {
            buf.truncate(mark);
            if buf.capacity() > ANCESTORS_RETAIN_CAP {
                buf.shrink_to(ANCESTORS_RETAIN_CAP);
            }
        }
    }

    /// Store `node` and its optional ancestor slice into `arena` and return a `'static` cache slot.
    #[inline]
    fn cache_entry(
        &self,
        node: PyNode<'ast>,
        mark: usize,
        arena: &mut Vec<PyNode<'ast>>,
    ) -> CachedLocateSlot {
        let Ok(node_idx) = u32::try_from(arena.len()) else {
            return CachedLocateSlot::Absent;
        };
        arena.push(node);
        match self {
            Self::Ignore => CachedLocateSlot::NodeOnly { node_idx },
            Self::Record(buf) => {
                let start = arena.len();
                if let Some(slice) = buf.get(mark..) {
                    arena.extend_from_slice(slice);
                }
                let len = arena.len().saturating_sub(start);
                if let (Ok(anc_start), Ok(anc_len)) = (u32::try_from(start), u32::try_from(len)) {
                    CachedLocateSlot::WithAncestors {
                        node_idx,
                        anc_start,
                        anc_len,
                    }
                } else {
                    arena.truncate(start);
                    CachedLocateSlot::NodeOnly { node_idx }
                }
            }
        }
    }
}

/// Cohesive span-descent runner pairing a mutable cache borrow with an [`AncestorSink`].
struct Locator<'cache, 'buf, 'ast> {
    /// Per-file target memoization table and child index.
    cache: &'cache mut LocateCache<'ast>,
    /// Ancestor recording or discarding sink.
    sink: AncestorSink<'buf, 'ast>,
}

impl<'ast> Locator<'_, '_, 'ast> {
    /// Roll back recorded ancestors and memoize a negative lookup for `target`.
    fn abort(&mut self, target: SemanticTarget, initial_mark: usize) -> NodeLookup<PyNode<'ast>> {
        self.sink.rollback(initial_mark);
        self.cache
            .scratch
            .entries
            .extend([(target, CachedLocateSlot::Absent)]);
        NodeLookup::Absent
    }

    /// Enter one parsed stringized-annotation sub-AST rooted under `lit_node`.
    fn enter_sub_ast(
        &mut self,
        lit_node: PyNode<'ast>,
        origin: AnnotationOrigin,
        annotations: &'ast StringAnnotations,
    ) -> NodeLookup<PyNode<'ast>> {
        let AnnotationOrigin::SubAst(idx) = origin else {
            return NodeLookup::Absent;
        };
        let Some(entry) = annotations.entries.get(idx.0) else {
            return NodeLookup::Absent;
        };
        self.sink.push(lit_node);
        let ast = AnyNodeRef::from(entry.parsed.expr());
        NodeLookup::Found(PyNode {
            ast,
            parent: ParentNode::Node(lit_node.ast),
            kind: super::super::schemas::node_kind_bits(ast, lit_node.strings),
            field: Field::Value,
            field_code: FieldCode::from(Field::Value),
            strings: lit_node.strings,
            origin,
        })
    }

    /// Iteratively resolve `target` across any nested stringized annotation sub-ASTs.
    fn resolve(
        &mut self,
        root: PyNode<'ast>,
        source_len: Offset,
        annotations: &'ast StringAnnotations,
        target: SemanticTarget,
    ) -> NodeLookup<PyNode<'ast>> {
        match self.sink.lookup_cache(self.cache, target) {
            CacheLookup::Absent => return NodeLookup::Absent,
            CacheLookup::Found(node) => return NodeLookup::Found(node),
            CacheLookup::Miss => {}
        }
        let initial_mark = self.sink.mark();
        self.cache.scratch.pending.clear();
        if self.cache.scratch.pending.capacity() > LOCATE_PENDING_SOFT_CAP {
            self.cache
                .scratch
                .pending
                .shrink_to(LOCATE_PENDING_SOFT_CAP);
        }
        self.cache.scratch.pending.push(target);
        let mut cur_target = target;
        let mut base_start = NodeLookup::Absent;

        loop {
            match cur_target.span.origin.unpack() {
                AnnotationOrigin::Main => break,
                AnnotationOrigin::SubAst(idx) => {
                    let Some(entry) = annotations.entries.get(idx.0) else {
                        return self.abort(target, initial_mark);
                    };
                    let lit_target = SemanticTarget {
                        span: ScopedSpan {
                            origin: PackedOrigin::from_origin(entry.parent_origin),
                            span: SpanKey::from(entry.parent_span),
                        },
                        kind: RuffNodeKind::ExprStringLiteral,
                    };
                    match self.sink.lookup_cache(self.cache, lit_target) {
                        CacheLookup::Absent => return self.abort(target, initial_mark),
                        CacheLookup::Found(node) => {
                            base_start = NodeLookup::Found(node);
                            break;
                        }
                        CacheLookup::Miss => {
                            self.cache.scratch.pending.push(lit_target);
                            cur_target = lit_target;
                        }
                    }
                }
            }
        }

        let Some(mut step_target) = self.cache.scratch.pending.pop() else {
            return base_start;
        };
        let mut cur = match step_target.span.origin.unpack() {
            AnnotationOrigin::Main => root,
            origin @ AnnotationOrigin::SubAst(_) => {
                let NodeLookup::Found(lit_node) = base_start else {
                    return self.abort(target, initial_mark);
                };
                let NodeLookup::Found(sub_root) = self.enter_sub_ast(lit_node, origin, annotations)
                else {
                    return self.abort(target, initial_mark);
                };
                sub_root
            }
        };

        loop {
            let cur_span = child_index::raw_span(cur, source_len);
            if cur.origin == step_target.span.origin.unpack()
                && cur_span == step_target.span.span
                && cur.ast.kind() == step_target.kind
            {
                let entry = self
                    .sink
                    .cache_entry(cur, initial_mark, &mut self.cache.node_arena);
                if !matches!(entry, CachedLocateSlot::Absent) {
                    self.cache.scratch.entries.extend([(step_target, entry)]);
                }
                let Some(next_target) = self.cache.scratch.pending.pop() else {
                    return NodeLookup::Found(cur);
                };
                let NodeLookup::Found(sub_root) =
                    self.enter_sub_ast(cur, next_target.span.origin.unpack(), annotations)
                else {
                    return self.abort(target, initial_mark);
                };
                cur = sub_root;
                step_target = next_target;
                continue;
            }
            let NodeLookup::Found(next) = child_index::find_covering_child(
                &mut self.cache.scratch.children_by_parent,
                &mut self.cache.node_arena,
                cur,
                source_len,
                step_target,
            ) else {
                self.cache
                    .scratch
                    .entries
                    .extend([(step_target, CachedLocateSlot::Absent)]);
                return self.abort(target, initial_mark);
            };
            self.sink.push(cur);
            cur = next;
        }
    }
}
