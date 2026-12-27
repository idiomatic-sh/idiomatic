//! Monotonic span-descent node locator with per-file cache for O(1) repeated semantic edge lookups.

use super::super::types::{
    AnnotationOrigin, PackedOrigin, ParentNode, PyNode, ScopedSpan, SpanKey, StringAnnotations,
    StringContext,
};
use super::children;
use super::semantic_types::SemanticTarget;
use crate::domain::labels::types::Field;
use ruff_python_ast::{AnyNodeRef, NodeKind as RuffNodeKind};
use ruff_text_size::Ranged as _;
use rustc_hash::FxHashMap;
use ryo_language::walk::concepts::syntax_tree::schema::NodeLookup;
use ryo_language::{FieldCode, Flag, Offset};

/// Cached outcome of resolving one `SemanticTarget` in a parsed Python module.
enum CachedLocate<'ast> {
    /// Target identity does not map to a tree `PyNode`.
    Absent,
    /// Target `PyNode` resolved without storing its ancestor chain.
    NodeOnly(PyNode<'ast>),
    /// Target `PyNode` and its full ancestor chain from root.
    WithAncestors(PyNode<'ast>, Box<[PyNode<'ast>]>),
}

/// Collision-free identity of a parent `PyNode` for caching projected child lists.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct ParentCacheKey {
    /// Owning main module or stringized annotation sub-AST.
    origin: AnnotationOrigin,
    /// Native Ruff AST node discriminant.
    kind: RuffNodeKind,
    /// Raw byte span within `origin`.
    span: SpanKey,
    /// Incoming ASDL field under its parent.
    field: Field,
    /// Active string interpolation context.
    strings: StringContext,
}

/// Cached sorted direct children of one visited parent node.
struct CachedChildren<'ast> {
    /// Direct children sorted by `(start, Reverse(end))`.
    nodes: Box<[PyNode<'ast>]>,
    /// Raised when consecutive children have non-overlapping spans (enabling pure O(log k) search).
    disjoint: Flag,
}

/// Per-file cache and per-parent sorted child index for O(log N) semantic edge resolution.
pub(in super::super) struct LocateCache<'ast> {
    /// Memoized `SemanticTarget -> CachedLocate` entries for the current file.
    entries: FxHashMap<SemanticTarget, CachedLocate<'ast>>,
    /// Memoized sorted direct children per visited parent (avoids O(N²) wide-node rematerialization).
    children_by_parent: FxHashMap<ParentCacheKey, CachedChildren<'ast>>,
    /// Reusable direct-child slab used only on first visit of a parent node.
    kids: Vec<PyNode<'ast>>,
}

impl LocateCache<'_> {
    /// Allocate an empty per-file semantic-edge location cache.
    pub(in super::super) fn empty() -> Self {
        Self {
            entries: FxHashMap::default(),
            children_by_parent: FxHashMap::default(),
            kids: Vec::new(),
        }
    }
}

/// Raw byte span of a `PyNode` within its owning source buffer.
#[inline]
fn raw_span(node: PyNode<'_>, source_len: Offset) -> SpanKey {
    match node.parent {
        ParentNode::Root => SpanKey {
            start: Offset::from(0),
            end: source_len,
        },
        ParentNode::Node(_) => SpanKey::from(node.ast.range()),
    }
}

/// Extract a collision-free `ParentCacheKey` for `node`.
#[inline]
fn parent_cache_key(node: PyNode<'_>, source_len: Offset) -> ParentCacheKey {
    ParentCacheKey {
        origin: node.origin,
        kind: node.ast.kind(),
        span: raw_span(node, source_len),
        field: node.field,
        strings: node.strings,
    }
}

/// Borrow or lazily materialize and cache the sorted direct children of `parent`.
fn cached_children<'cache, 'ast>(
    parent: PyNode<'ast>,
    source_len: Offset,
    cache: &'cache mut LocateCache<'ast>,
) -> &'cache CachedChildren<'ast> {
    let key = parent_cache_key(parent, source_len);
    let kids = &mut cache.kids;
    cache.children_by_parent.entry(key).or_insert_with(|| {
        kids.clear();
        children::push_children(parent, kids);
        let mut sorted = Flag::Raised;
        let mut prev_start = Offset::from(0);
        for &child in kids.iter() {
            let child_start = raw_span(child, source_len).start;
            if child_start < prev_start {
                sorted = Flag::Lowered;
                break;
            }
            prev_start = child_start;
        }
        if sorted == Flag::Lowered && kids.len() > 1 {
            kids.sort_unstable_by_key(|child| {
                let sp = raw_span(*child, source_len);
                (sp.start, core::cmp::Reverse(sp.end))
            });
        }
        let mut disjoint = Flag::Raised;
        let mut max_end = Offset::from(0);
        for &child in kids.iter() {
            let sp = raw_span(child, source_len);
            if sp.start < max_end {
                disjoint = Flag::Lowered;
                break;
            }
            max_end = sp.end;
        }
        CachedChildren {
            nodes: kids.as_slice().into(),
            disjoint,
        }
    })
}

/// Ancestor recording sink specialized for node-only vs ancestor-tracking semantic lookups.
trait AncestorSink<'ast> {
    /// Check the cache for `target`, appending cached ancestors when tracking is enabled.
    fn lookup_cache(
        &mut self,
        cache: &LocateCache<'ast>,
        target: SemanticTarget,
    ) -> CacheLookup<'ast>;

    /// Record the current ancestor buffer length before descending into one target.
    fn mark(&self) -> usize;

    /// Push one traversed ancestor node.
    fn push(&mut self, node: PyNode<'ast>);

    /// Truncate back to `mark` on a failed descent.
    fn truncate(&mut self, mark: usize);

    /// Build the cache entry to store for a resolved `node` starting at `mark`.
    fn cache_entry(&self, node: PyNode<'ast>, mark: usize) -> CachedLocate<'ast>;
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

/// Zero-sized sink that discards ancestor chains during descent.
struct IgnoreAncestors;

impl<'ast> AncestorSink<'ast> for IgnoreAncestors {
    #[inline]
    fn lookup_cache(
        &mut self,
        cache: &LocateCache<'ast>,
        target: SemanticTarget,
    ) -> CacheLookup<'ast> {
        match cache.entries.get(&target) {
            Some(CachedLocate::Absent) => CacheLookup::Absent,
            Some(CachedLocate::NodeOnly(node) | CachedLocate::WithAncestors(node, _)) => {
                CacheLookup::Found(*node)
            }
            None => CacheLookup::Miss,
        }
    }

    #[inline]
    fn mark(&self) -> usize {
        0
    }

    #[inline]
    fn push(&mut self, _: PyNode<'ast>) {}

    #[inline]
    fn truncate(&mut self, _: usize) {}

    #[inline]
    fn cache_entry(&self, node: PyNode<'ast>, _: usize) -> CachedLocate<'ast> {
        CachedLocate::NodeOnly(node)
    }
}

/// Sink that records every traversed ancestor into a caller-supplied vector.
struct RecordAncestors<'buf, 'ast>(&'buf mut Vec<PyNode<'ast>>);

impl<'ast> AncestorSink<'ast> for RecordAncestors<'_, 'ast> {
    #[inline]
    fn lookup_cache(
        &mut self,
        cache: &LocateCache<'ast>,
        target: SemanticTarget,
    ) -> CacheLookup<'ast> {
        match cache.entries.get(&target) {
            Some(CachedLocate::Absent) => CacheLookup::Absent,
            Some(CachedLocate::WithAncestors(node, chain)) => {
                self.0.extend_from_slice(chain);
                CacheLookup::Found(*node)
            }
            Some(CachedLocate::NodeOnly(_)) | None => CacheLookup::Miss,
        }
    }

    #[inline]
    fn mark(&self) -> usize {
        self.0.len()
    }

    #[inline]
    fn push(&mut self, node: PyNode<'ast>) {
        self.0.push(node);
    }

    #[inline]
    fn truncate(&mut self, mark: usize) {
        self.0.truncate(mark);
    }

    #[inline]
    fn cache_entry(&self, node: PyNode<'ast>, mark: usize) -> CachedLocate<'ast> {
        CachedLocate::WithAncestors(node, self.0.get(mark..).unwrap_or_default().into())
    }
}

/// Descend from `start_node` within `target.span.origin` to find the exact node matching `target`.
fn descend_in_origin<'ast, S>(
    start_node: PyNode<'ast>,
    source_len: Offset,
    target: SemanticTarget,
    sink: &mut S,
    cache: &mut LocateCache<'ast>,
) -> NodeLookup<PyNode<'ast>>
where
    S: AncestorSink<'ast>,
{
    let mut cur = start_node;
    let want_origin = target.span.origin.unpack();
    loop {
        let cur_span = raw_span(cur, source_len);
        if cur.origin == want_origin
            && cur_span == target.span.span
            && cur.ast.kind() == target.kind
        {
            return NodeLookup::Found(cur);
        }
        let next_node = {
            let kids = cached_children(cur, source_len, cache);
            find_covering_child(kids, source_len, target)
        };
        let NodeLookup::Found(next) = next_node else {
            return NodeLookup::Absent;
        };
        sink.push(cur);
        cur = next;
    }
}

/// Find the direct child in `kids` covering `target.span` (preferring an exact kind match on ties).
fn find_covering_child<'ast>(
    kids: &CachedChildren<'ast>,
    source_len: Offset,
    target: SemanticTarget,
) -> NodeLookup<PyNode<'ast>> {
    let want_origin = target.span.origin.unpack();
    let want_start = target.span.span.start;
    let want_end = target.span.span.end;
    let nodes = kids.nodes.as_ref();
    let bound = nodes.partition_point(|ch| raw_span(*ch, source_len).start <= want_start);
    let Some(last) = bound.checked_sub(1).and_then(|idx| nodes.get(idx)) else {
        return NodeLookup::Absent;
    };
    let last_start = raw_span(*last, source_len).start;
    let mut fallback = NodeLookup::Absent;
    let mut idx = bound;
    while idx > 0 {
        idx -= 1;
        if let Some(&ch) = nodes.get(idx) {
            let child_span = raw_span(ch, source_len);
            if kids.disjoint == Flag::Raised && child_span.start < last_start {
                break;
            }
            if ch.origin == want_origin
                && child_span.start <= want_start
                && want_end <= child_span.end
            {
                if child_span == target.span.span && ch.ast.kind() == target.kind {
                    return NodeLookup::Found(ch);
                }
                if matches!(fallback, NodeLookup::Absent) {
                    fallback = NodeLookup::Found(ch);
                }
            }
        }
    }
    fallback
}

/// Locate the canonical `PyNode` for `target` without recording ancestors.
pub(in super::super) fn locate_node<'ast>(
    root: PyNode<'ast>,
    source_len: Offset,
    annotations: &'ast StringAnnotations,
    target: SemanticTarget,
    cache: &mut LocateCache<'ast>,
) -> NodeLookup<PyNode<'ast>> {
    let mut sink = IgnoreAncestors;
    locate_with_sink(root, source_len, annotations, target, &mut sink, cache)
}

/// Locate the canonical `PyNode` for `target` and append its root-to-parent ancestors into `ancestors`.
pub(in super::super) fn locate_node_with_ancestors<'ast>(
    root: PyNode<'ast>,
    source_len: Offset,
    annotations: &'ast StringAnnotations,
    target: SemanticTarget,
    ancestors: &mut Vec<PyNode<'ast>>,
    cache: &mut LocateCache<'ast>,
) -> NodeLookup<PyNode<'ast>> {
    let mut sink = RecordAncestors(ancestors);
    locate_with_sink(root, source_len, annotations, target, &mut sink, cache)
}

/// Iteratively resolve `target` across any nested stringized annotation sub-ASTs using `sink`.
fn locate_with_sink<'ast, S>(
    root: PyNode<'ast>,
    source_len: Offset,
    annotations: &'ast StringAnnotations,
    target: SemanticTarget,
    sink: &mut S,
    cache: &mut LocateCache<'ast>,
) -> NodeLookup<PyNode<'ast>>
where
    S: AncestorSink<'ast>,
{
    let mut pending = vec![target];
    let mut cur_target = target;
    let mut base_start = NodeLookup::Absent;
    let initial_mark = sink.mark();

    loop {
        match sink.lookup_cache(cache, cur_target) {
            CacheLookup::Absent => {
                sink.truncate(initial_mark);
                drop(cache.entries.insert(target, CachedLocate::Absent));
                return NodeLookup::Absent;
            }
            CacheLookup::Found(node) => {
                if pending.len() == 1 {
                    return NodeLookup::Found(node);
                }
                base_start = NodeLookup::Found(node);
                let popped = pending.pop();
                debug_assert!(popped.is_some(), "pending target stack is non-empty");
                break;
            }
            CacheLookup::Miss => {}
        }
        match cur_target.span.origin.unpack() {
            AnnotationOrigin::Main => break,
            AnnotationOrigin::SubAst(idx) => {
                let Some(entry) = annotations.entries.get(idx.0) else {
                    sink.truncate(initial_mark);
                    drop(cache.entries.insert(target, CachedLocate::Absent));
                    return NodeLookup::Absent;
                };
                let lit_target = SemanticTarget {
                    span: ScopedSpan {
                        origin: PackedOrigin::from_origin(entry.parent_origin),
                        span: SpanKey::from(entry.parent_span),
                    },
                    kind: RuffNodeKind::ExprStringLiteral,
                };
                pending.push(lit_target);
                cur_target = lit_target;
            }
        }
    }

    let mut resolved = base_start;
    while let Some(step_target) = pending.pop() {
        let start_node = match step_target.span.origin.unpack() {
            AnnotationOrigin::Main => root,
            AnnotationOrigin::SubAst(idx) => {
                let NodeLookup::Found(lit_node) = resolved else {
                    sink.truncate(initial_mark);
                    drop(cache.entries.insert(target, CachedLocate::Absent));
                    return NodeLookup::Absent;
                };
                let Some(entry) = annotations.entries.get(idx.0) else {
                    sink.truncate(initial_mark);
                    drop(cache.entries.insert(target, CachedLocate::Absent));
                    return NodeLookup::Absent;
                };
                sink.push(lit_node);
                PyNode {
                    ast: AnyNodeRef::from(entry.parsed.expr()),
                    parent: ParentNode::Node(lit_node.ast),
                    field: Field::Value,
                    field_code: FieldCode::from(Field::Value),
                    strings: lit_node.strings,
                    origin: AnnotationOrigin::SubAst(idx),
                }
            }
        };
        let NodeLookup::Found(node) =
            descend_in_origin(start_node, source_len, step_target, sink, cache)
        else {
            sink.truncate(initial_mark);
            drop(cache.entries.insert(step_target, CachedLocate::Absent));
            drop(cache.entries.insert(target, CachedLocate::Absent));
            return NodeLookup::Absent;
        };
        let entry = sink.cache_entry(node, initial_mark);
        drop(cache.entries.insert(step_target, entry));
        resolved = NodeLookup::Found(node);
    }

    resolved
}
