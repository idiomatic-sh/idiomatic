//! Filtered binding-node collection in deterministic preorder order over `Scoping`.

use super::super::types::{
    AccessCounts, NativeLookup, OxcNode, SemanticEdgeQuery, SourceText, SymbolLookup,
};
use super::semantics::AccessCountKind;
use super::semantics_locate::LocateCache;
use super::{child_stmt, children, semantics};
use oxc_ast::AstKind;
use oxc_semantic::{Scoping, SymbolId};
use ryo_language::walk::concepts::syntax_tree::schema::{
    BindingNodeFilter, NodeLookup, SemanticEdge,
};
use ryo_language::{Flag, Offset};

/// Initial explicit worklist stack capacity for binding-node preorder traversal.
const BINDING_STACK_INIT_CAP: usize = 64_usize;

/// Transient filter-matching context for [`collect_binding_nodes`].
pub(in super::super) struct BindingFilterCtx<'a, 'ast> {
    /// Borrowed Oxc lexical scoping model.
    pub scoping: &'a Scoping,
    /// Root AST node for lazy `Shadowed` edge resolution.
    pub root: OxcNode<'ast>,
    /// Source byte length for lazy `Shadowed` edge resolution.
    pub source_len: Offset,
    /// Memoized per-symbol read/write access counts.
    pub counts: &'a mut AccessCounts,
    /// Lazy target-location cache (only touched for `BindingNodeFilter::Shadowed`).
    pub locate_cache: &'a mut LocateCache<'ast>,
}

impl<'ast> BindingFilterCtx<'_, 'ast> {
    /// Check whether one resolved identifier node matches the single requested [`BindingNodeFilter`].
    #[inline]
    fn matches_filter(
        &mut self,
        native: AstKind<'ast>,
        symbol: SymbolLookup,
        filter: BindingNodeFilter,
        ignored: &mut Vec<OxcNode<'ast>>,
    ) -> Flag {
        match filter {
            BindingNodeFilter::AllBindings => Flag::Raised,
            BindingNodeFilter::Unbound => {
                if matches!(symbol, SymbolLookup::Unbound)
                    && let AstKind::IdentifierReference(ident) = native
                    && semantics::is_builtin_name(SourceText(ident.name.as_str())) == Flag::Lowered
                {
                    Flag::Raised
                } else {
                    Flag::Lowered
                }
            }
            BindingNodeFilter::ZeroRead
            | BindingNodeFilter::ZeroValueRead
            | BindingNodeFilter::SingleRead
            | BindingNodeFilter::AlternativeDeclarations
            | BindingNodeFilter::Shadowed
            | BindingNodeFilter::WriteWithoutRead => {
                let SymbolLookup::Bound(sym) = symbol else {
                    return Flag::Lowered;
                };
                self.matches_bound_filter(native, sym, filter, ignored)
            }
        }
    }

    /// Check whether one bound symbol occurrence satisfies a symbol-specific [`BindingNodeFilter`].
    #[inline]
    fn matches_bound_filter(
        &mut self,
        native: AstKind<'ast>,
        sym: SymbolId,
        filter: BindingNodeFilter,
        ignored: &mut Vec<OxcNode<'ast>>,
    ) -> Flag {
        match filter {
            BindingNodeFilter::ZeroRead => {
                if self
                    .counts
                    .cached_access_count(self.scoping, sym, AccessCountKind::Reads)
                    .0
                    == 0_i64
                {
                    Flag::Raised
                } else {
                    Flag::Lowered
                }
            }
            BindingNodeFilter::ZeroValueRead => {
                if semantics::symbol_has_value_read(self.scoping, sym) == Flag::Raised {
                    Flag::Lowered
                } else {
                    Flag::Raised
                }
            }
            BindingNodeFilter::SingleRead => {
                if self
                    .counts
                    .cached_access_count(self.scoping, sym, AccessCountKind::Reads)
                    .0
                    == 1_i64
                {
                    Flag::Raised
                } else {
                    Flag::Lowered
                }
            }
            BindingNodeFilter::AlternativeDeclarations => {
                if self.scoping.symbol_redeclarations(sym).is_empty() {
                    Flag::Lowered
                } else {
                    Flag::Raised
                }
            }
            BindingNodeFilter::WriteWithoutRead => {
                if self
                    .counts
                    .cached_access_count(self.scoping, sym, AccessCountKind::Reads)
                    .0
                    == 0_i64
                    && self
                        .counts
                        .cached_access_count(self.scoping, sym, AccessCountKind::Writes)
                        .0
                        > 0_i64
                {
                    Flag::Raised
                } else {
                    Flag::Lowered
                }
            }
            BindingNodeFilter::Shadowed => {
                match self.locate_cache.resolve_and_locate_edge(
                    self.scoping,
                    SemanticEdgeQuery {
                        root: self.root,
                        source_len: self.source_len,
                        edge: SemanticEdge::Shadowed,
                        track_ancestors: Flag::Lowered,
                    },
                    native,
                    ignored,
                ) {
                    NodeLookup::Found(_) => Flag::Raised,
                    NodeLookup::Absent => Flag::Lowered,
                }
            }
            BindingNodeFilter::Unbound | BindingNodeFilter::AllBindings => Flag::Lowered,
        }
    }

    /// Collect binding nodes matching `filter` directly into `out` in deterministic preorder order.
    pub(in super::super) fn collect(
        &mut self,
        filter: BindingNodeFilter,
        out: &mut Vec<OxcNode<'ast>>,
    ) {
        out.clear();
        let mut ignored = Vec::new();
        let mut stack = Vec::with_capacity(BINDING_STACK_INIT_CAP);
        stack.push(self.root);
        while let Some(node) = stack.pop() {
            if let NativeLookup::Native(native) = child_stmt::native_kind(node.kind)
                && matches!(
                    native,
                    AstKind::IdentifierReference(_) | AstKind::BindingIdentifier(_)
                )
                && let Ok(info) = semantics::symbol_access(self.scoping, native)
                && self.matches_filter(native, info.symbol, filter, &mut ignored) == Flag::Raised
            {
                out.push(node);
            }
            if node.leaf == Flag::Lowered {
                let base = stack.len();
                children::push_children(node, self.source_len, &mut stack);
                if let Some(pushed) = stack.get_mut(base..) {
                    pushed.reverse();
                }
            }
        }
    }
}
