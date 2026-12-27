//! Lazy per-parent sorted child index for O(log k) span-covering child lookup.

use super::super::super::types::{AnnotationOrigin, ParentNode, PyNode, SpanKey, StringContext};
use super::super::children;
use super::super::semantic_types::SemanticTarget;
use crate::domain::labels::types::Field;
use ruff_python_ast::NodeKind as RuffNodeKind;
use ruff_text_size::Ranged as _;
use rustc_hash::FxHashMap;
use ryo_language::walk::concepts::syntax_tree::schema::NodeLookup;
use ryo_language::{Flag, Offset};

/// High-water capacity cap for the reusable direct-child scratch slab.
const KIDS_RETAIN_CAP: usize = 64_usize;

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

/// Raw byte span of a `PyNode` within its owning source buffer.
#[inline]
pub(super) fn raw_span(node: PyNode<'_>, source_len: Offset) -> SpanKey {
    match node.parent {
        ParentNode::Root => SpanKey {
            start: Offset::from(0_u32),
            end: source_len,
        },
        ParentNode::Node(_) => SpanKey::from(node.ast.range()),
    }
}

/// Per-parent sorted child cache avoiding O(N²) rematerialization on wide AST nodes.
pub(super) struct ChildIndex<'ast> {
    /// Memoized sorted direct children per visited parent.
    children_by_parent: FxHashMap<ParentCacheKey, CachedChildren<'ast>>,
    /// Reusable direct-child slab used only on first visit of a parent node.
    kids: Vec<PyNode<'ast>>,
}

impl<'ast> ChildIndex<'ast> {
    /// Allocate an empty per-parent child index.
    pub(super) fn empty() -> Self {
        Self {
            children_by_parent: FxHashMap::default(),
            kids: Vec::new(),
        }
    }

    /// Find the direct child of `parent` covering `target.span` (preferring an exact kind match on ties).
    pub(super) fn find_covering_child(
        &mut self,
        parent: PyNode<'ast>,
        source_len: Offset,
        target: SemanticTarget,
    ) -> NodeLookup<PyNode<'ast>> {
        let key = ParentCacheKey {
            origin: parent.origin,
            kind: parent.ast.kind(),
            span: raw_span(parent, source_len),
            field: parent.field,
            strings: parent.strings,
        };
        let kids_buf = &mut self.kids;
        let cached = self.children_by_parent.entry(key).or_insert_with(|| {
            kids_buf.clear();
            if kids_buf.capacity() > KIDS_RETAIN_CAP {
                kids_buf.shrink_to(KIDS_RETAIN_CAP);
            }
            children::push_children(parent, kids_buf);
            let mut sorted = Flag::Raised;
            let mut prev_start = Offset::from(0_u32);
            for &child in kids_buf.iter() {
                let child_start = raw_span(child, source_len).start;
                if child_start < prev_start {
                    sorted = Flag::Lowered;
                    break;
                }
                prev_start = child_start;
            }
            if sorted == Flag::Lowered && kids_buf.len() > 1_usize {
                kids_buf.sort_unstable_by_key(|child| {
                    let sp = raw_span(*child, source_len);
                    (sp.start, core::cmp::Reverse(sp.end))
                });
            }
            let mut disjoint = Flag::Raised;
            let mut max_end = Offset::from(0_u32);
            for &child in kids_buf.iter() {
                let sp = raw_span(child, source_len);
                if sp.start < max_end {
                    disjoint = Flag::Lowered;
                    break;
                }
                max_end = sp.end;
            }
            CachedChildren {
                nodes: kids_buf.as_slice().into(),
                disjoint,
            }
        });
        let want_origin = target.span.origin.unpack();
        let want_start = target.span.span.start;
        let want_end = target.span.span.end;
        let nodes = cached.nodes.as_ref();
        let bound = nodes.partition_point(|ch| raw_span(*ch, source_len).start <= want_start);
        let Some(last) = bound.checked_sub(1_usize).and_then(|idx| nodes.get(idx)) else {
            return NodeLookup::Absent;
        };
        let last_start = raw_span(*last, source_len).start;
        let mut fallback = NodeLookup::Absent;
        if let Some(prefix) = nodes.get(..bound) {
            for &ch in prefix.iter().rev() {
                let child_span = raw_span(ch, source_len);
                if cached.disjoint == Flag::Raised && child_span.start < last_start {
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
}
