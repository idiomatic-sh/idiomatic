//! Grammar closure row schemas and standard `From` conversions.

use super::types::KindRange;
use crate::{GrammarClosure, KindBits};

/// Inputs describing one non-leaf `GrammarClosure` row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClosureRowSpec<'a> {
    /// Root AST production kind code.
    pub root: KindBits,
    /// Direct child AST production kind codes.
    pub children: &'a [KindBits],
    /// Transitive descendant AST production kind codes.
    pub descendants: &'a [KindBits],
    /// Shared contiguous lexical kind range (`[start, end)`).
    pub lexical: KindRange,
}

/// Inputs describing one leaf `GrammarClosure` row whose only permitted children are lexical kinds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LeafClosureSpec {
    /// Leaf AST production kind code.
    pub root: KindBits,
    /// Shared contiguous lexical kind range (`[start, end)`).
    pub lexical: KindRange,
}

/// Constructed `GrammarClosure` row converted from [`ClosureRowSpec`] or [`LeafClosureSpec`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuiltGrammarClosure(pub GrammarClosure);

impl From<ClosureRowSpec<'_>> for BuiltGrammarClosure {
    fn from(spec: ClosureRowSpec<'_>) -> Self {
        let start = u16::from(spec.lexical.start);
        let end = u16::from(spec.lexical.end);
        let lexical_len = usize::from(end.saturating_sub(start));
        let mut children = Vec::with_capacity(spec.children.len().saturating_add(lexical_len));
        children.extend(spec.children.iter().copied().map(u16::from));
        children.extend(start..end);
        let mut descendants =
            Vec::with_capacity(spec.descendants.len().saturating_add(lexical_len));
        descendants.extend(spec.descendants.iter().copied().map(u16::from));
        descendants.extend(start..end);
        Self(GrammarClosure {
            root: u16::from(spec.root),
            children,
            descendants,
        })
    }
}

/// Inputs describing one non-leaf `GrammarClosure` row mapped via `map_kind`.
#[derive(Clone, Copy, Debug)]
pub struct MappedClosureRowSpec<'a, N, F> {
    /// Root AST production kind code.
    pub root: KindBits,
    /// Direct child AST production kinds.
    pub children: &'a [N],
    /// Transitive descendant AST production kinds.
    pub descendants: &'a [N],
    /// Shared contiguous lexical kind range (`[start, end)`).
    pub lexical: KindRange,
    /// Pure dense kind encoder mapping `N` to `KindBits`.
    pub map_kind: F,
}

/// Inputs describing a batch of leaf `GrammarClosure` rows mapped via `map_kind`.
#[derive(Clone, Copy, Debug)]
pub struct LeafClosureBatchSpec<'a, N, F> {
    /// Leaf AST production kinds whose only permitted children are lexical kinds.
    pub roots: &'a [N],
    /// Shared contiguous lexical kind range (`[start, end)`).
    pub lexical: KindRange,
    /// Pure dense kind encoder mapping `N` to `KindBits`.
    pub map_kind: F,
}

/// Batch of constructed `GrammarClosure` rows converted from [`LeafClosureBatchSpec`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuiltGrammarClosures(pub Vec<GrammarClosure>);

impl<N, F> From<MappedClosureRowSpec<'_, N, F>> for BuiltGrammarClosure
where
    N: Copy,
    F: Fn(N) -> KindBits,
{
    fn from(spec: MappedClosureRowSpec<'_, N, F>) -> Self {
        let start = u16::from(spec.lexical.start);
        let end = u16::from(spec.lexical.end);
        let lexical_len = usize::from(end.saturating_sub(start));
        let mut children = Vec::with_capacity(spec.children.len().saturating_add(lexical_len));
        children.extend(
            spec.children
                .iter()
                .copied()
                .map(|node| u16::from((spec.map_kind)(node))),
        );
        children.extend(start..end);
        let mut descendants =
            Vec::with_capacity(spec.descendants.len().saturating_add(lexical_len));
        descendants.extend(
            spec.descendants
                .iter()
                .copied()
                .map(|node| u16::from((spec.map_kind)(node))),
        );
        descendants.extend(start..end);
        Self(GrammarClosure {
            root: u16::from(spec.root),
            children,
            descendants,
        })
    }
}

impl<N, F> From<LeafClosureBatchSpec<'_, N, F>> for BuiltGrammarClosures
where
    N: Copy,
    F: Fn(N) -> KindBits,
{
    fn from(spec: LeafClosureBatchSpec<'_, N, F>) -> Self {
        let lexical = spec.lexical;
        let map_kind = &spec.map_kind;
        Self(
            spec.roots
                .iter()
                .copied()
                .map(|node| {
                    BuiltGrammarClosure::from(LeafClosureSpec {
                        root: map_kind(node),
                        lexical,
                    })
                    .0
                })
                .collect(),
        )
    }
}

impl From<LeafClosureSpec> for BuiltGrammarClosure {
    fn from(spec: LeafClosureSpec) -> Self {
        let start = u16::from(spec.lexical.start);
        let end = u16::from(spec.lexical.end);
        let lexical_len = usize::from(end.saturating_sub(start));
        let mut children = Vec::with_capacity(lexical_len);
        children.extend(start..end);
        let mut descendants = Vec::with_capacity(lexical_len);
        descendants.extend(start..end);
        Self(GrammarClosure {
            root: u16::from(spec.root),
            children,
            descendants,
        })
    }
}
