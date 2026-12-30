//! Memoized sorted direct-child index for O(log N) span-guided AST descent.

use super::super::types::{OxcKind, OxcNode};
use super::children;
use core::cmp::Reverse;
use oxc_allocator::{Address, GetAddress as _};
use oxc_ast::{AstKind, AstType};
use oxc_semantic::SymbolId;
use oxc_span::Span;
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::walk::concepts::syntax_tree::schema::NodeLookup;
use ryo_language::{ByteSpan, Flag, Offset};

/// Dense start index inside `ChildIndex::nodes`.
#[derive(Clone, Copy)]
#[repr(transparent)]
struct ChildStart(u32);

/// Child count stored in `ChildIndex::nodes`.
#[derive(Clone, Copy)]
#[repr(transparent)]
struct ChildLen(u32);

/// Contiguous slice range inside `ChildIndex::nodes` for one cached parent node.
#[derive(Clone, Copy)]
struct ChildRange {
    /// Start index in `ChildIndex::nodes`.
    start: ChildStart,
    /// Number of direct children stored at `start..start + len`.
    len: ChildLen,
}

/// Unique hashable identity of a parent `OxcNode` for caching projected child slices.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum ParentCacheKey {
    /// Native Oxc arena node `(AstType, Address)`.
    Native(AstType, Address),
    /// Synthetic `TSParameterProperty` wrapping a `FormalParameter`.
    ParameterProperty(Span),
    /// Synthetic `AssignmentPattern` wrapping a defaulted `FormalParameter`.
    ParameterDefault(Span),
    /// Synthetic `AssignmentPattern` wrapping a shorthand destructuring default.
    AssignTargetDefault(Span),
    /// Annotated `FormalParameter` carrying inline decorators.
    AnnotatedParam(Span),
    /// Annotated `FormalParameter` whose decorators sit on an outer wrapper.
    AnnotatedParamBare(Span),
    /// Annotated `FormalParameterRest`.
    AnnotatedRest(Span),
    /// Annotated `CatchParameter`.
    AnnotatedCatch(Span),
    /// Annotated `VariableDeclarator` binding.
    AnnotatedVarDecl(Span),
    /// Synthetic identifier (`import`/`meta`, `new`/`target`, `global`).
    SyntheticIdentifier(Span),
}

/// Extract a stable collision-free `ParentCacheKey` for `node`.
#[inline]
fn parent_cache_key(node: OxcNode<'_>) -> ParentCacheKey {
    match node.kind {
        OxcKind::Native(kind) => ParentCacheKey::Native(kind.ty(), kind.address()),
        OxcKind::ParameterProperty(param) => ParentCacheKey::ParameterProperty(param.span),
        OxcKind::ParameterDefault(param) => ParentCacheKey::ParameterDefault(param.span),
        OxcKind::AssignTargetDefault(prop) => ParentCacheKey::AssignTargetDefault(prop.span),
        OxcKind::AnnotatedParam(param) => ParentCacheKey::AnnotatedParam(param.span),
        OxcKind::AnnotatedParamBare(param) => ParentCacheKey::AnnotatedParamBare(param.span),
        OxcKind::AnnotatedRest(rest) => ParentCacheKey::AnnotatedRest(rest.span),
        OxcKind::AnnotatedCatch(catch) => ParentCacheKey::AnnotatedCatch(catch.span),
        OxcKind::AnnotatedVarDecl(decl) => ParentCacheKey::AnnotatedVarDecl(decl.span),
        OxcKind::SyntheticIdentifier(span) => ParentCacheKey::SyntheticIdentifier(span),
    }
}

/// Memoized sorted projected child cache avoiding O(N²) wide-node rematerialization.
pub(super) struct ChildIndex<'ast> {
    /// Memoized `(start, len)` ranges into `nodes` per visited parent.
    children_by_parent: FxHashMap<ParentCacheKey, ChildRange>,
    /// Single flat contiguous arena holding all cached direct children across parents.
    nodes: Vec<OxcNode<'ast>>,
}

impl<'ast> ChildIndex<'ast> {
    /// Allocate an empty child index with zero heap allocations.
    pub(super) fn empty() -> Self {
        Self {
            children_by_parent: FxHashMap::with_hasher(FxBuildHasher),
            nodes: Vec::new(),
        }
    }

    /// Borrow or lazily materialize and cache the sorted direct children of `parent`.
    fn cached_children(&mut self, parent: OxcNode<'ast>, source_len: Offset) -> &[OxcNode<'ast>] {
        let key = parent_cache_key(parent);
        if let Some(&range) = self.children_by_parent.get(&key) {
            let (Ok(start), Ok(len)) =
                (usize::try_from(range.start.0), usize::try_from(range.len.0))
            else {
                return &[];
            };
            return match self.nodes.get(start..start.saturating_add(len)) {
                Some(slice) => slice,
                None => &[],
            };
        }
        let start = self.nodes.len();
        children::push_children(parent, source_len, &mut self.nodes);
        let end = self.nodes.len();
        if let Some(slice) = self.nodes.get_mut(start..end) {
            let mut sorted = Flag::Raised;
            let mut prev_start = Offset::from(0);
            for &child in slice.iter() {
                if child.span.start < prev_start {
                    sorted = Flag::Lowered;
                    break;
                }
                prev_start = child.span.start;
            }
            if sorted == Flag::Lowered && slice.len() > 1 {
                slice.sort_unstable_by_key(|child| (child.span.start, Reverse(child.span.end)));
            }
        }
        let len = end.saturating_sub(start);
        if let (Ok(start_u32), Ok(len_u32)) = (u32::try_from(start), u32::try_from(len)) {
            self.children_by_parent.extend([(
                key,
                ChildRange {
                    start: ChildStart(start_u32),
                    len: ChildLen(len_u32),
                },
            )]);
            match self.nodes.get(start..end) {
                Some(slice) => slice,
                None => &[],
            }
        } else {
            self.nodes.truncate(start);
            &[]
        }
    }

    /// Find the direct child of `cur` containing `target` via binary search over cached sorted children.
    ///
    /// When multiple equal-span children cover `target` (e.g. shorthand `ImportSpecifier` or `BindingProperty`),
    /// prefers a child carrying `BindingIdentifier` matching `target_sym`.
    pub(super) fn find_containing_child(
        &mut self,
        cur: OxcNode<'ast>,
        source_len: Offset,
        target: ByteSpan,
        target_sym: SymbolId,
    ) -> NodeLookup<OxcNode<'ast>> {
        let kids = self.cached_children(cur, source_len);
        let bound = kids.partition_point(|ch| ch.span.start <= target.start);
        let Some(last) = bound.checked_sub(1).and_then(|idx| kids.get(idx)) else {
            return NodeLookup::Absent;
        };
        let last_start = last.span.start;
        let lo = kids.partition_point(|ch| ch.span.start < last_start);
        let Some(window) = kids.get(lo..bound) else {
            return NodeLookup::Absent;
        };
        let mut best = NodeLookup::Absent;
        for &ch in window.iter().rev() {
            if ch.span.start <= target.start && target.end <= ch.span.end {
                let exact_binding = matches!(
                    ch.kind,
                    OxcKind::Native(AstKind::BindingIdentifier(ident))
                        if ident.symbol_id.get() == Some(target_sym)
                );
                if exact_binding {
                    return NodeLookup::Found(ch);
                }
                if matches!(best, NodeLookup::Absent) {
                    best = NodeLookup::Found(ch);
                }
            }
        }
        best
    }
}
