//! Monotonic span-descent node locator with per-file cache for O(1) repeated semantic edge lookups.

mod child_index;

use super::super::types::{
    AnnotationOrigin, PackedOrigin, ParentNode, PyNode, ScopedSpan, SpanKey, StringAnnotations,
};
use super::semantic_types::SemanticTarget;
use crate::domain::labels::types::Field;
use child_index::ChildIndex;
use ruff_python_ast::{AnyNodeRef, NodeKind as RuffNodeKind};
use rustc_hash::FxHashMap;
use ryo_language::walk::concepts::syntax_tree::schema::NodeLookup;
use ryo_language::{FieldCode, Offset};

/// High-water capacity cap for caller-supplied ancestor chains after failed-descent truncation.
const ANCESTORS_RETAIN_CAP: usize = 256_usize;

/// Cached outcome of resolving one `SemanticTarget` in a parsed Python module.
enum CachedLocate<'ast> {
    /// Target identity does not map to a tree `PyNode`.
    Absent,
    /// Target `PyNode` resolved without storing its ancestor chain.
    NodeOnly(PyNode<'ast>),
    /// Target `PyNode` and its full ancestor chain from root.
    WithAncestors(PyNode<'ast>, Box<[PyNode<'ast>]>),
}

/// Per-file cache and per-parent sorted child index for O(log N) semantic edge resolution.
pub(in super::super) struct LocateCache<'ast> {
    /// Memoized `SemanticTarget -> CachedLocate` entries for the current file.
    entries: FxHashMap<SemanticTarget, CachedLocate<'ast>>,
    /// Memoized sorted direct children per visited parent.
    child_index: ChildIndex<'ast>,
}

impl<'ast> LocateCache<'ast> {
    /// Allocate an empty per-file semantic-edge location cache.
    pub(in super::super) fn empty() -> Self {
        Self {
            entries: FxHashMap::default(),
            child_index: ChildIndex::empty(),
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
            sink: IgnoreAncestors,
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
            sink: RecordAncestors(ancestors),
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

    /// Roll back recorded ancestors to `mark` on a failed descent.
    fn rollback(&mut self, mark: usize);

    /// Build the cache entry to store for a resolved `node` starting at `mark`.
    fn cache_entry(&self, node: PyNode<'ast>, mark: usize) -> CachedLocate<'ast>;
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
        0_usize
    }

    #[inline]
    fn push(&mut self, _: PyNode<'ast>) {}

    #[inline]
    fn rollback(&mut self, _: usize) {}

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
    fn rollback(&mut self, mark: usize) {
        self.0.truncate(mark);
        if self.0.capacity() > ANCESTORS_RETAIN_CAP {
            self.0.shrink_to(ANCESTORS_RETAIN_CAP);
        }
    }

    #[inline]
    fn cache_entry(&self, node: PyNode<'ast>, mark: usize) -> CachedLocate<'ast> {
        let chain: Box<[PyNode<'ast>]> = match self.0.get(mark..) {
            Some(slice) => slice.into(),
            None => Box::new([]),
        };
        CachedLocate::WithAncestors(node, chain)
    }
}

/// Cohesive span-descent runner pairing a mutable cache borrow with an [`AncestorSink`].
struct Locator<'cache, 'ast, S> {
    /// Per-file target memoization table and child index.
    cache: &'cache mut LocateCache<'ast>,
    /// Ancestor recording or discarding sink.
    sink: S,
}

impl<'ast, S: AncestorSink<'ast>> Locator<'_, 'ast, S> {
    /// Roll back recorded ancestors and memoize a negative lookup for `target`.
    fn abort(&mut self, target: SemanticTarget, initial_mark: usize) -> NodeLookup<PyNode<'ast>> {
        self.sink.rollback(initial_mark);
        drop(self.cache.entries.insert(target, CachedLocate::Absent));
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
        NodeLookup::Found(PyNode {
            ast: AnyNodeRef::from(entry.parsed.expr()),
            parent: ParentNode::Node(lit_node.ast),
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
        let mut pending = Vec::with_capacity(4_usize);
        pending.push(target);
        let mut cur_target = target;
        let mut base_start = NodeLookup::Absent;
        let initial_mark = self.sink.mark();

        loop {
            match self.sink.lookup_cache(self.cache, cur_target) {
                CacheLookup::Absent => return self.abort(target, initial_mark),
                CacheLookup::Found(node) => {
                    if pending.len() == 1_usize {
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
                        return self.abort(target, initial_mark);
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

        let Some(mut step_target) = pending.pop() else {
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
                let entry = self.sink.cache_entry(cur, initial_mark);
                drop(self.cache.entries.insert(step_target, entry));
                let Some(next_target) = pending.pop() else {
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
            let NodeLookup::Found(next) =
                self.cache
                    .child_index
                    .find_covering_child(cur, source_len, step_target)
            else {
                drop(self.cache.entries.insert(step_target, CachedLocate::Absent));
                return self.abort(target, initial_mark);
            };
            self.sink.push(cur);
            cur = next;
        }
    }
}
