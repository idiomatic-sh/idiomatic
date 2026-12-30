//! Lazy per-parent sorted child index for O(log k) span-covering child lookup.

use super::super::types::{AnnotationOrigin, ParentNode, PyNode, SpanKey, StringContext};
use super::children;
use super::semantic_types::SemanticTarget;
use crate::domain::labels::types::Field;
use core::cmp::Reverse;
use ruff_python_ast::NodeKind as RuffNodeKind;
use ruff_text_size::Ranged as _;
use rustc_hash::FxHashMap;
use ryo_language::walk::concepts::syntax_tree::schema::NodeLookup;
use ryo_language::{Flag, Offset};

/// Start index of a cached parent's direct child slice inside `LocateCache::node_arena`.
#[derive(Clone, Copy, Debug)]
#[repr(transparent)]
struct ChildSliceStart(u32);

/// Length of a cached parent's direct child slice inside `LocateCache::node_arena`.
#[derive(Clone, Copy, Debug)]
#[repr(transparent)]
struct ChildSliceLen(u32);

/// Collision-free identity of a parent `PyNode` for caching projected child lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct ParentCacheKey {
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

/// Contiguous slice range inside `LocateCache::node_arena` for one visited parent node.
#[derive(Clone, Copy, Debug)]
pub(super) struct CachedChildren {
    /// Start index in `LocateCache::node_arena`.
    start: ChildSliceStart,
    /// Number of direct children stored at `start..start + len`.
    len: ChildSliceLen,
    /// Raised when consecutive children have non-overlapping spans (enabling pure O(log k) search).
    disjoint: Flag,
}

/// Borrowed sorted child slice paired with its disjoint-span flag.
struct ChildSlice<'arena, 'ast> {
    /// Direct children of the queried parent sorted by `(start, Reverse(end))`.
    nodes: &'arena [PyNode<'ast>],
    /// Raised when consecutive children have non-overlapping spans.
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

/// Cohesive per-parent child index view supporting lazy materialization and O(log k) span lookup.
pub(super) struct ChildIndexLookup<'cache, 'ast> {
    /// Memoized sorted direct-child ranges per visited parent.
    pub(super) children_by_parent: &'cache mut FxHashMap<ParentCacheKey, CachedChildren>,
    /// Flat per-file arena storing cached direct child slices.
    pub(super) node_arena: &'cache mut Vec<PyNode<'ast>>,
    /// Source byte length for resolving the module root span.
    pub(super) source_len: Offset,
}

impl<'ast> ChildIndexLookup<'_, 'ast> {
    /// Borrow or lazily materialize and cache the sorted direct children of `parent`.
    fn cached_children(&mut self, parent: PyNode<'ast>) -> ChildSlice<'_, 'ast> {
        let source_len = self.source_len;
        let key = ParentCacheKey {
            origin: parent.origin,
            kind: parent.ast.kind(),
            span: raw_span(parent, source_len),
            field: parent.field,
            strings: parent.strings,
        };
        if let Some(&cached) = self.children_by_parent.get(&key) {
            let (Ok(start), Ok(len)) = (
                usize::try_from(cached.start.0),
                usize::try_from(cached.len.0),
            ) else {
                return ChildSlice {
                    nodes: &[],
                    disjoint: Flag::Raised,
                };
            };
            let nodes = match self.node_arena.get(start..start.saturating_add(len)) {
                Some(slice) => slice,
                None => &[],
            };
            return ChildSlice {
                nodes,
                disjoint: cached.disjoint,
            };
        }
        let start = self.node_arena.len();
        children::push_children(parent, self.node_arena);
        let end = self.node_arena.len();
        let mut disjoint = Flag::Raised;
        if let Some(slice) = self.node_arena.get_mut(start..end) {
            let mut sorted = Flag::Raised;
            let mut prev_start = Offset::from(0_u32);
            for &child in slice.iter() {
                let child_start = raw_span(child, source_len).start;
                if child_start < prev_start {
                    sorted = Flag::Lowered;
                    break;
                }
                prev_start = child_start;
            }
            if sorted == Flag::Lowered && slice.len() > 1_usize {
                slice.sort_unstable_by_key(|child| {
                    let sp = raw_span(*child, source_len);
                    (sp.start, Reverse(sp.end))
                });
            }
            let mut max_end = Offset::from(0_u32);
            for &child in slice.iter() {
                let sp = raw_span(child, source_len);
                if sp.start < max_end {
                    disjoint = Flag::Lowered;
                    break;
                }
                max_end = sp.end;
            }
        }
        let len = end.saturating_sub(start);
        if let (Ok(start_u32), Ok(len_u32)) = (u32::try_from(start), u32::try_from(len)) {
            self.children_by_parent.extend([(
                key,
                CachedChildren {
                    start: ChildSliceStart(start_u32),
                    len: ChildSliceLen(len_u32),
                    disjoint,
                },
            )]);
            let nodes = match self.node_arena.get(start..end) {
                Some(slice) => slice,
                None => &[],
            };
            ChildSlice { nodes, disjoint }
        } else {
            self.node_arena.truncate(start);
            ChildSlice {
                nodes: &[],
                disjoint: Flag::Raised,
            }
        }
    }

    /// Find the direct child of `parent` covering `target.span` (preferring an exact kind match on ties).
    pub(super) fn find_covering_child(
        &mut self,
        parent: PyNode<'ast>,
        target: SemanticTarget,
    ) -> NodeLookup<PyNode<'ast>> {
        let source_len = self.source_len;
        let ChildSlice { nodes, disjoint } = self.cached_children(parent);
        let want_origin = AnnotationOrigin::from(target.span.origin);
        let want_start = target.span.span.start;
        let want_end = target.span.span.end;
        let bound = nodes.partition_point(|ch| raw_span(*ch, source_len).start <= want_start);
        let Some(last) = bound.checked_sub(1_usize).and_then(|idx| nodes.get(idx)) else {
            return NodeLookup::Absent;
        };
        let last_start = raw_span(*last, source_len).start;
        let mut fallback = NodeLookup::Absent;
        if let Some(prefix) = nodes.get(..bound) {
            for &ch in prefix.iter().rev() {
                let child_span = raw_span(ch, source_len);
                if disjoint == Flag::Raised && child_span.start < last_start {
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
