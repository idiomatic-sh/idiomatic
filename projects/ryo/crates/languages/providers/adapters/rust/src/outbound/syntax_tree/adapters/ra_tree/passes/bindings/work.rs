//! Explicit worklist items and pure green-tree child scheduling helpers for Rust binding collection.

use super::super::super::schemas::{self, GreenChild};
use super::super::super::types::{GreenView, RaBindingKind};
use super::super::binding_syntax::{
    self as syn, AssignMode, FoundGreenSpan, FoundIdent, GreenSpan,
};
use ra_ap_syntax::SyntaxKind;
use ryo_language::walk::concepts::lexical_scope::schema::LexicalScopeId;
use ryo_language::walk::concepts::syntax_stream::schema::BindingAccess;
use ryo_language::{ByteSpan, Flag, Offset};

/// Parent node category on the iterative generic-argument worklist inside a `PATH`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum PathArgParent {
    /// Inside a `PATH` node looking for nested `PATH` or `PATH_SEGMENT` children.
    Path,
    /// Inside a `PATH_SEGMENT` node looking for `GENERIC_ARG_LIST` children.
    Segment,
}

/// Explicit heap worklist item replacing direct and mutual recursion in `BindingWalker`.
pub(super) enum Work<'ast> {
    /// Visit a general Rust syntax node.
    Visit(GreenSpan<'ast>),
    /// Bind all `IDENT_PAT` identifiers inside `pat` and visit embedded path patterns.
    BindPat {
        /// Pattern node being bound.
        pat: GreenSpan<'ast>,
        /// Binding category applied to declared identifiers.
        bind_kind: RaBindingKind,
    },
    /// Finish a `LET_STMT` after its initializer: push a shadow frame if needed, then bind `pat`.
    FinishLetStmt {
        /// Span of the enclosing `LET_STMT` for shadowing scope creation.
        stmt_span: ByteSpan,
        /// Pattern node to bind.
        pat: GreenSpan<'ast>,
    },
    /// Schedule direct entries of a `GENERIC_PARAM_LIST` in source order.
    GenericParamList(GreenSpan<'ast>),
    /// Process one direct child of a `GENERIC_PARAM_LIST`.
    GenericParam(GreenSpan<'ast>),
    /// Schedule direct entries of a `PARAM_LIST` in source order.
    ParamList(GreenSpan<'ast>),
    /// Process one direct child of a `PARAM_LIST`.
    Param(GreenSpan<'ast>),
    /// Visit an assignment target expression (`x = 1`, `(a, b) = (1, 2)`, `a[i] = 1`).
    AssignTarget {
        /// Target expression node.
        target: GreenSpan<'ast>,
        /// Write or read-write access mode.
        access: BindingAccess,
    },
    /// Record a lexical path head reference and schedule any nested generic arguments.
    RecordPath {
        /// `PATH` green node.
        path: GreenSpan<'ast>,
        /// Reference span used when the path has a single lexical segment.
        use_span: ByteSpan,
        /// Lexical access kind for single-segment paths.
        access: BindingAccess,
    },
    /// Descend a `PATH` or `PATH_SEGMENT` looking for `GENERIC_ARG_LIST` descendants.
    PathGenericArgs {
        /// Current `PATH` or `PATH_SEGMENT` node.
        node: GreenSpan<'ast>,
        /// Whether `node` is a `PATH` or a `PATH_SEGMENT`.
        parent: PathArgParent,
    },
    /// Enter a `FOR_EXPR` loop scope after its iterable has been visited in outer scope.
    EnterForScope {
        /// Span of the enclosing `FOR_EXPR`.
        span: ByteSpan,
        /// Optional loop pattern to bind inside the new scope.
        pat: FoundGreenSpan<'ast>,
        /// Optional loop body block to visit inside the new scope.
        body: FoundGreenSpan<'ast>,
    },
    /// Hoist direct item declarations and `use` imports in a file, module, or block.
    HoistContainer {
        /// Container green node (`SOURCE_FILE`, `STMT_LIST`, or `ITEM_LIST`).
        green: GreenView<'ast>,
        /// Inclusive start byte offset of the container.
        start: Offset,
    },
    /// Enqueue direct `USE_TREE` children of one `USE` item.
    HoistUse(GreenSpan<'ast>),
    /// Flatten one `USE_TREE` node and declare its imported local bindings.
    HoistUseTree {
        /// `USE_TREE` green node with its byte span.
        tree: GreenSpan<'ast>,
        /// Last segment inherited from any enclosing `USE_TREE`.
        inherited: FoundIdent<'ast>,
    },
    /// Unwind lexical scope frames back to the saved enclosing scope.
    ExitScopeTo(LexicalScopeId),
}

/// Yield direct child green nodes of `parent` paired with their exact source byte spans.
pub(super) fn green_child_nodes(
    parent: GreenView<'_>,
    start: Offset,
) -> impl Iterator<Item = GreenSpan<'_>> {
    let mut cursor = u32::from(start);
    schemas::green_children(parent).filter_map(move |child| {
        let len = child.len();
        let child_start = Offset::from(cursor);
        cursor = cursor.saturating_add(u32::from(len));
        match child {
            GreenChild::Node { green, .. } => Some(GreenSpan {
                green,
                span: ByteSpan {
                    start: child_start,
                    end: Offset::from(cursor),
                },
            }),
            GreenChild::Token { .. } => None,
        }
    })
}

/// Reverse the slice pushed onto `stack` starting at `base` so LIFO pops preserve source order.
pub(super) fn reverse_from<T>(stack: &mut [T], base: usize) {
    if let Some(added) = stack.get_mut(base..) {
        added.reverse();
    }
}

/// Map direct child nodes of `parent` onto `stack` in source-order pop sequence.
pub(super) fn push_children_with<'ast>(
    parent: GreenView<'ast>,
    start: Offset,
    stack: &mut Vec<Work<'ast>>,
    mut map: impl FnMut(GreenSpan<'ast>, &mut Vec<Work<'ast>>),
) {
    let base = stack.len();
    for child in green_child_nodes(parent, start) {
        map(child, stack);
    }
    reverse_from(stack, base);
}

/// Push `Work::Visit` for every direct child green node of `parent` in source-order pop sequence.
pub(super) fn push_visit_children<'ast>(
    parent: GreenView<'ast>,
    start: Offset,
    stack: &mut Vec<Work<'ast>>,
) {
    push_children_with(parent, start, stack, |child, out| {
        out.push(Work::Visit(child));
    });
}

/// Push `Work::Visit` for direct children of `node` while skipping direct `NAME_REF` labels.
pub(super) fn push_visit_skipping_name_ref<'ast>(
    node: GreenView<'ast>,
    start: Offset,
    stack: &mut Vec<Work<'ast>>,
) {
    push_children_with(node, start, stack, |child, out| {
        if schemas::raw_kind(child.green.0.kind().0) != SyntaxKind::NAME_REF {
            out.push(Work::Visit(child));
        }
    });
}

/// Push direct children of a `PATH_EXPR` or `PATH_TYPE` wrapper onto `stack`.
pub(super) fn push_path_wrapper<'ast>(
    wrapper: GreenSpan<'ast>,
    access: BindingAccess,
    stack: &mut Vec<Work<'ast>>,
) {
    push_children_with(wrapper.green, wrapper.span.start, stack, |child, out| {
        if schemas::raw_kind(child.green.0.kind().0) == SyntaxKind::PATH {
            out.push(Work::RecordPath {
                path: child,
                use_span: wrapper.span,
                access,
            });
        } else {
            out.push(Work::Visit(child));
        }
    });
}

/// Push direct children of a `PATH` or `PATH_SEGMENT` onto `stack` to locate `GENERIC_ARG_LIST`s.
pub(super) fn push_path_generic_args<'ast>(
    node: GreenView<'ast>,
    start: Offset,
    parent: PathArgParent,
    stack: &mut Vec<Work<'ast>>,
) {
    push_children_with(node, start, stack, |child, out| {
        let kind = schemas::raw_kind(child.green.0.kind().0);
        match parent {
            PathArgParent::Path if kind == SyntaxKind::PATH => {
                out.push(Work::PathGenericArgs {
                    node: child,
                    parent: PathArgParent::Path,
                });
            }
            PathArgParent::Path if kind == SyntaxKind::PATH_SEGMENT => {
                out.push(Work::PathGenericArgs {
                    node: child,
                    parent: PathArgParent::Segment,
                });
            }
            PathArgParent::Segment if kind == SyntaxKind::GENERIC_ARG_LIST => {
                out.push(Work::Visit(child));
            }
            PathArgParent::Path | PathArgParent::Segment => {}
        }
    });
}

/// Visit non-pattern children of `node`, then run `on_pat` on its first pattern child.
pub(super) fn push_non_pat_then<'ast>(
    node: GreenSpan<'ast>,
    stack: &mut Vec<Work<'ast>>,
    on_pat: impl FnOnce(GreenSpan<'ast>) -> Work<'ast>,
) {
    let base = stack.len();
    let mut pat_node = FoundGreenSpan::Absent;
    for child in green_child_nodes(node.green, node.span.start) {
        if syn::is_pat_kind(schemas::raw_kind(child.green.0.kind().0)) == Flag::Raised
            && matches!(pat_node, FoundGreenSpan::Absent)
        {
            pat_node = FoundGreenSpan::Present(child);
        } else {
            stack.push(Work::Visit(child));
        }
    }
    if let FoundGreenSpan::Present(pat) = pat_node {
        stack.push(on_pat(pat));
    }
    reverse_from(stack, base);
}

/// Process one assignment target node on the explicit worklist.
pub(super) fn push_assign_target<'ast>(
    target: GreenSpan<'ast>,
    access: BindingAccess,
    stack: &mut Vec<Work<'ast>>,
) {
    let kind = schemas::raw_kind(target.green.0.kind().0);
    if kind == SyntaxKind::PATH_EXPR {
        push_path_wrapper(target, access, stack);
    } else if matches!(kind, SyntaxKind::PAREN_EXPR | SyntaxKind::TUPLE_EXPR) {
        push_children_with(target.green, target.span.start, stack, |child, out| {
            out.push(Work::AssignTarget {
                target: child,
                access,
            });
        });
    } else {
        stack.push(Work::Visit(target));
    }
}

/// Schedule a `FOR_EXPR`, evaluating its iterable in outer scope before entering the loop scope.
pub(super) fn push_for_expr<'ast>(node: GreenSpan<'ast>, stack: &mut Vec<Work<'ast>>) {
    let base = stack.len();
    let mut pat_node = FoundGreenSpan::Absent;
    let mut body_node = FoundGreenSpan::Absent;
    for child in green_child_nodes(node.green, node.span.start) {
        let sub_kind = schemas::raw_kind(child.green.0.kind().0);
        if syn::is_pat_kind(sub_kind) == Flag::Raised && matches!(pat_node, FoundGreenSpan::Absent)
        {
            pat_node = FoundGreenSpan::Present(child);
        } else if sub_kind == SyntaxKind::BLOCK_EXPR {
            body_node = FoundGreenSpan::Present(child);
        } else {
            stack.push(Work::Visit(child));
        }
    }
    stack.push(Work::EnterForScope {
        span: node.span,
        pat: pat_node,
        body: body_node,
    });
    reverse_from(stack, base);
}

/// Schedule a `BIN_EXPR`, distinguishing plain/compound assignments from ordinary reads.
pub(super) fn push_bin_expr<'ast>(node: GreenSpan<'ast>, stack: &mut Vec<Work<'ast>>) {
    let mode = syn::bin_assign_mode(node.green);
    if matches!(mode, AssignMode::ReadOnly) {
        push_visit_children(node.green, node.span.start, stack);
        return;
    }
    let access = match mode {
        AssignMode::Write => BindingAccess::Write,
        AssignMode::ReadWrite => BindingAccess::ReadWrite,
        AssignMode::ReadOnly => BindingAccess::Read,
    };
    let base = stack.len();
    let mut lhs = FoundGreenSpan::Absent;
    for child in green_child_nodes(node.green, node.span.start) {
        if matches!(lhs, FoundGreenSpan::Absent) {
            lhs = FoundGreenSpan::Present(child);
        } else {
            stack.push(Work::Visit(child));
        }
    }
    if let FoundGreenSpan::Present(target) = lhs {
        stack.push(Work::AssignTarget { target, access });
    }
    reverse_from(stack, base);
}

/// Enqueue direct `USE_TREE` children of one `USE` item in source order.
pub(super) fn push_use_trees<'ast>(use_node: GreenSpan<'ast>, stack: &mut Vec<Work<'ast>>) {
    push_children_with(use_node.green, use_node.span.start, stack, |ch, out| {
        if schemas::raw_kind(ch.green.0.kind().0) == SyntaxKind::USE_TREE {
            out.push(Work::HoistUseTree {
                tree: ch,
                inherited: FoundIdent::Absent,
            });
        }
    });
}
