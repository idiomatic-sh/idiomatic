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
