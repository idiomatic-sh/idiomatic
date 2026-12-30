//! Monotonic span-descent node locator with per-file cache for O(1) repeated semantic edge lookups.

use super::super::constants::{
    LOCATE_CHILDREN_SOFT_CAP, LOCATE_ENTRIES_SOFT_CAP, LOCATE_PENDING_SOFT_CAP,
};
use super::super::schemas;
use super::super::types::{
    AnnotationOrigin, PackedOrigin, ParentNode, PyNode, ScopedSpan, SpanKey,
};
use super::dismantle::StringAnnotations;
use super::locate_child_index::{self, CachedChildren, ChildIndexLookup, ParentCacheKey};
use super::semantic_types::SemanticTarget;
use crate::domain::labels::types::Field;
use ruff_python_ast::{AnyNodeRef, NodeKind as RuffNodeKind};
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::walk::concepts::syntax_tree::schema::NodeLookup;
use ryo_language::{FieldCode, Offset};

/// High-water capacity cap for caller-supplied ancestor chains after failed-descent truncation.
const ANCESTORS_RETAIN_CAP: usize = 256_usize;

/// Index of a cached `PyNode` inside `LocateCache::node_arena`.
#[derive(Clone, Copy, Debug)]
#[repr(transparent)]
pub(super) struct ArenaNodeIdx(u32);

/// Start offset of a cached ancestor slice inside `LocateCache::node_arena`.
#[derive(Clone, Copy, Debug)]
#[repr(transparent)]
pub(super) struct AncestorStart(u32);

/// Number of cached ancestors stored at `anc_start..anc_start + anc_len`.
#[derive(Clone, Copy, Debug)]
#[repr(transparent)]
pub(super) struct AncestorLen(u32);

/// Saved length of a caller-supplied ancestor buffer for rollback on failed descent.
#[derive(Clone, Copy, Debug)]
#[repr(transparent)]
struct AncestorMark(usize);

/// Compact `'static` cached outcome referencing nodes stored in [`LocateCache::node_arena`].
#[derive(Clone, Copy, Debug)]
pub(super) enum CachedLocateSlot {
    /// Target identity does not map to a tree `PyNode`.
    Absent,
    /// Target `PyNode` stored at `LocateCache::node_arena[node_idx]`.
    NodeOnly {
        /// Index of the resolved `PyNode` inside `LocateCache::node_arena`.
        node_idx: ArenaNodeIdx,
    },
    /// Target `PyNode` and its root-to-parent ancestors stored contiguously in `node_arena`.
    WithAncestors {
        /// Index of the resolved `PyNode` inside `LocateCache::node_arena`.
        node_idx: ArenaNodeIdx,
        /// Start offset of the ancestor slice inside `LocateCache::node_arena`.
        anc_start: AncestorStart,
        /// Number of ancestor nodes stored at `anc_start..anc_start + anc_len`.
        anc_len: AncestorLen,
    },
}

/// Reusable worker-local `'static` hash tables and stacks backing [`LocateCache`] across files.
#[derive(Debug)]
pub(in super::super) struct LocateScratch {
    /// Memoized `SemanticTarget -> CachedLocateSlot` entries for the current file.
    pub(super) entries: FxHashMap<SemanticTarget, CachedLocateSlot>,
    /// Reusable pending-target stack for nested stringized annotation sub-AST resolution.
    pub(super) pending: Vec<SemanticTarget>,
    /// Memoized sorted direct-child ranges per visited parent.
    pub(super) children_by_parent: FxHashMap<ParentCacheKey, CachedChildren>,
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
                ) => match usize::try_from(node_idx.0) {
                    Ok(idx) => match cache.node_arena.get(idx).copied() {
                        Some(node) => CacheLookup::Found(node),
                        None => CacheLookup::Miss,
                    },
                    Err(_) => CacheLookup::Miss,
                },
                None => CacheLookup::Miss,
            },
            Self::Record(buf) => match cache.scratch.entries.get(&target).copied() {
                Some(CachedLocateSlot::Absent) => CacheLookup::Absent,
                Some(CachedLocateSlot::WithAncestors {
                    node_idx,
                    anc_start,
                    anc_len,
                }) => {
                    let Ok(idx) = usize::try_from(node_idx.0) else {
                        return CacheLookup::Miss;
                    };
                    let Some(node) = cache.node_arena.get(idx).copied() else {
                        return CacheLookup::Miss;
                    };
                    if let (Ok(lo), Ok(count)) =
                        (usize::try_from(anc_start.0), usize::try_from(anc_len.0))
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
    fn mark(&self) -> AncestorMark {
        match self {
            Self::Ignore => AncestorMark(0_usize),
            Self::Record(buf) => AncestorMark(buf.len()),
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
    fn rollback(&mut self, mark: AncestorMark) {
        if let Self::Record(buf) = self {
            buf.truncate(mark.0);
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
        mark: AncestorMark,
        arena: &mut Vec<PyNode<'ast>>,
    ) -> CachedLocateSlot {
        let Ok(node_idx) = u32::try_from(arena.len()) else {
            return CachedLocateSlot::Absent;
        };
        let node_idx = ArenaNodeIdx(node_idx);
        arena.push(node);
        match self {
            Self::Ignore => CachedLocateSlot::NodeOnly { node_idx },
            Self::Record(buf) => {
                let start = arena.len();
                if let Some(slice) = buf.get(mark.0..) {
                    arena.extend_from_slice(slice);
                }
                let len = arena.len().saturating_sub(start);
                if let (Ok(anc_start), Ok(anc_len)) = (u32::try_from(start), u32::try_from(len)) {
                    CachedLocateSlot::WithAncestors {
                        node_idx,
                        anc_start: AncestorStart(anc_start),
                        anc_len: AncestorLen(anc_len),
                    }
                } else {
                    arena.truncate(start);
                    CachedLocateSlot::NodeOnly { node_idx }
                }
            }
        }
    }
}

/// Outcome of resolving the enclosing string-literal target of a sub-AST origin.
enum ParentTargetStep {
    /// Target already belongs to the main parsed module.
    Main,
    /// Sub-AST annotation index was missing from `StringAnnotations`.
    Missing,
    /// Enclosing `ExprStringLiteral` target in the parent parsed tree.
    Parent(SemanticTarget),
}

/// Resolve the enclosing `ExprStringLiteral` target for `origin`, if it belongs to a sub-AST.
fn sub_ast_parent_target(
    annotations: &StringAnnotations,
    origin: PackedOrigin,
) -> ParentTargetStep {
    match AnnotationOrigin::from(origin) {
        AnnotationOrigin::Main => ParentTargetStep::Main,
        AnnotationOrigin::SubAst(idx) => match annotations.entries.get(idx.0) {
            Some(entry) => ParentTargetStep::Parent(SemanticTarget {
                span: ScopedSpan {
                    origin: PackedOrigin::from(entry.parent_origin),
                    span: SpanKey::from(entry.parent_span),
                },
                kind: RuffNodeKind::ExprStringLiteral,
            }),
            None => ParentTargetStep::Missing,
        },
    }
}

/// Enter one parsed stringized-annotation sub-AST rooted under `lit_node`.
fn enter_sub_ast<'ast>(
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
    let ast = AnyNodeRef::from(entry.parsed.expr());
    NodeLookup::Found(PyNode {
        ast,
        parent: ParentNode::Node(lit_node.ast),
        kind: schemas::node_kind_bits(ast, lit_node.strings),
        field: Field::Value,
        field_code: FieldCode::from(Field::Value),
        strings: lit_node.strings,
        origin,
    })
}

/// Outcome of walking nested annotation parents onto `LocateScratch::pending`.
enum PendingChain<'ast> {
    /// Target resolved directly from cache or failed before descent.
    Immediate(NodeLookup<PyNode<'ast>>),
    /// Pending target stack populated; descend from `base_start` (or `root` when `Main`).
    Ready {
        /// Saved ancestor buffer mark for rollback on failed descent.
        initial_mark: AncestorMark,
        /// Cached enclosing string literal when starting inside a nested sub-AST.
        base_start: NodeLookup<PyNode<'ast>>,
    },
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
        let mut sink = AncestorSink::Ignore;
        match self.collect_pending(annotations, target, &mut sink) {
            PendingChain::Immediate(hit) => hit,
            PendingChain::Ready {
                initial_mark,
                base_start,
            } => self.descend_pending(
                root,
                source_len,
                annotations,
                target,
                initial_mark,
                base_start,
                &mut sink,
            ),
        }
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
        let mut sink = AncestorSink::Record(ancestors);
        match self.collect_pending(annotations, target, &mut sink) {
            PendingChain::Immediate(hit) => hit,
            PendingChain::Ready {
                initial_mark,
                base_start,
            } => self.descend_pending(
                root,
                source_len,
                annotations,
                target,
                initial_mark,
                base_start,
                &mut sink,
            ),
        }
    }

    /// Consult memoized entries and push uncached enclosing string-literal targets onto `pending`.
    fn collect_pending(
        &mut self,
        annotations: &'ast StringAnnotations,
        target: SemanticTarget,
        sink: &mut AncestorSink<'_, 'ast>,
    ) -> PendingChain<'ast> {
        match sink.lookup_cache(self, target) {
            CacheLookup::Absent => return PendingChain::Immediate(NodeLookup::Absent),
            CacheLookup::Found(node) => return PendingChain::Immediate(NodeLookup::Found(node)),
            CacheLookup::Miss => {}
        }
        let initial_mark = sink.mark();
        self.scratch.pending.clear();
        if self.scratch.pending.capacity() > LOCATE_PENDING_SOFT_CAP {
            self.scratch.pending.shrink_to(LOCATE_PENDING_SOFT_CAP);
        }
        self.scratch.pending.push(target);
        let mut cur_target = target;
        let mut base_start = NodeLookup::Absent;
        loop {
            let lit_target = match sub_ast_parent_target(annotations, cur_target.span.origin) {
                ParentTargetStep::Main => break,
                ParentTargetStep::Missing => {
                    sink.rollback(initial_mark);
                    self.scratch
                        .entries
                        .extend([(target, CachedLocateSlot::Absent)]);
                    return PendingChain::Immediate(NodeLookup::Absent);
                }
                ParentTargetStep::Parent(parent) => parent,
            };
            match sink.lookup_cache(self, lit_target) {
                CacheLookup::Absent => {
                    sink.rollback(initial_mark);
                    self.scratch
                        .entries
                        .extend([(target, CachedLocateSlot::Absent)]);
                    return PendingChain::Immediate(NodeLookup::Absent);
                }
                CacheLookup::Found(node) => {
                    base_start = NodeLookup::Found(node);
                    break;
                }
                CacheLookup::Miss => {
                    self.scratch.pending.push(lit_target);
                    cur_target = lit_target;
                }
            }
        }
        PendingChain::Ready {
            initial_mark,
            base_start,
        }
    }

    /// Descend monotonically through `self.scratch.pending` to resolve `target`.
    fn descend_pending(
        &mut self,
        root: PyNode<'ast>,
        source_len: Offset,
        annotations: &'ast StringAnnotations,
        target: SemanticTarget,
        initial_mark: AncestorMark,
        base_start: NodeLookup<PyNode<'ast>>,
        sink: &mut AncestorSink<'_, 'ast>,
    ) -> NodeLookup<PyNode<'ast>> {
        let outcome = 'attempt: {
            let Some(mut step_target) = self.scratch.pending.pop() else {
                break 'attempt base_start;
            };
            let mut cur = match AnnotationOrigin::from(step_target.span.origin) {
                AnnotationOrigin::Main => root,
                origin @ AnnotationOrigin::SubAst(_) => match base_start {
                    NodeLookup::Found(lit_node) => {
                        match enter_sub_ast(lit_node, origin, annotations) {
                            NodeLookup::Found(sub_root) => {
                                sink.push(lit_node);
                                sub_root
                            }
                            NodeLookup::Absent => break 'attempt NodeLookup::Absent,
                        }
                    }
                    NodeLookup::Absent => break 'attempt NodeLookup::Absent,
                },
            };
            loop {
                if cur.origin == AnnotationOrigin::from(step_target.span.origin)
                    && locate_child_index::raw_span(cur, source_len) == step_target.span.span
                    && cur.ast.kind() == step_target.kind
                {
                    let entry = sink.cache_entry(cur, initial_mark, &mut self.node_arena);
                    if !matches!(entry, CachedLocateSlot::Absent) {
                        self.scratch.entries.extend([(step_target, entry)]);
                    }
                    let Some(next_target) = self.scratch.pending.pop() else {
                        break 'attempt NodeLookup::Found(cur);
                    };
                    let next_origin = AnnotationOrigin::from(next_target.span.origin);
                    match enter_sub_ast(cur, next_origin, annotations) {
                        NodeLookup::Found(sub_root) => {
                            sink.push(cur);
                            cur = sub_root;
                            step_target = next_target;
                            continue;
                        }
                        NodeLookup::Absent => break 'attempt NodeLookup::Absent,
                    }
                }
                let mut lookup = ChildIndexLookup {
                    children_by_parent: &mut self.scratch.children_by_parent,
                    node_arena: &mut self.node_arena,
                    source_len,
                };
                match lookup.find_covering_child(cur, step_target) {
                    NodeLookup::Found(next) => {
                        sink.push(cur);
                        cur = next;
                    }
                    NodeLookup::Absent => {
                        self.scratch
                            .entries
                            .extend([(step_target, CachedLocateSlot::Absent)]);
                        break 'attempt NodeLookup::Absent;
                    }
                }
            }
        };
        if matches!(outcome, NodeLookup::Absent) {
            sink.rollback(initial_mark);
            self.scratch
                .entries
                .extend([(target, CachedLocateSlot::Absent)]);
        }
        outcome
    }
}
