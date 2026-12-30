//! Explicit worklist items and pure green-tree child scheduling helpers for Rust binding collection.

use super::super::schemas;
use super::super::types::{GreenChild, GreenView, RaBindingKind, RaStackMark, ScopeDepth};
use super::binding_syntax::{self as syn, AssignMode, FoundGreenSpan, FoundIdent, GreenSpan};
use ra_ap_syntax::SyntaxKind;
use ryo_language::walk::concepts::syntax_stream::schema::BindingAccess;
use ryo_language::{ByteSpan, Flag, Offset};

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
    /// Descend a `PATH` node looking for nested `PATH` or `PATH_SEGMENT` children.
    PathGenericArgs(GreenSpan<'ast>),
    /// Descend a `PATH_SEGMENT` node looking for `GENERIC_ARG_LIST` children.
    SegmentGenericArgs(GreenSpan<'ast>),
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
    /// Unwind lexical scope frames back to the saved enclosing scope depth.
    ExitScopeTo(ScopeDepth),
}

/// Yield direct child green nodes of `parent` paired with their exact source byte spans.
pub(super) fn green_child_nodes(
    parent: GreenView<'_>,
    start: Offset,
) -> impl Iterator<Item = GreenSpan<'_>> {
    let mut cursor = u32::from(start);
    schemas::green_children(parent).filter_map(move |child| {
        let len = schemas::green_child_len(child);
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
pub(super) fn reverse_from<T>(stack: &mut [T], base: RaStackMark) {
    if let Some(added) = stack.get_mut(base.0..) {
        added.reverse();
    }
}

/// Push `Work::Visit` for every direct child green node of `parent` in source order.
pub(super) fn push_visit_children<'ast>(
    parent: GreenView<'ast>,
    start: Offset,
    stack: &mut Vec<Work<'ast>>,
) {
    let base = RaStackMark(stack.len());
    for child in green_child_nodes(parent, start) {
        stack.push(Work::Visit(child));
    }
    reverse_from(stack, base);
}

/// Push `Work::GenericParam` for every direct child of a `GENERIC_PARAM_LIST` in source order.
pub(super) fn push_generic_params<'ast>(list: GreenSpan<'ast>, stack: &mut Vec<Work<'ast>>) {
    let base = RaStackMark(stack.len());
    for child in green_child_nodes(list.green, list.span.start) {
        stack.push(Work::GenericParam(child));
    }
    reverse_from(stack, base);
}

/// Push `Work::Param` for every direct child of a `PARAM_LIST` in source order.
pub(super) fn push_params<'ast>(list: GreenSpan<'ast>, stack: &mut Vec<Work<'ast>>) {
    let base = RaStackMark(stack.len());
    for child in green_child_nodes(list.green, list.span.start) {
        stack.push(Work::Param(child));
    }
    reverse_from(stack, base);
}

/// Push `Work::Visit` for direct children of `node`, skipping direct `NAME_REF` labels.
pub(super) fn push_visit_skipping_name_ref<'ast>(
    node: GreenView<'ast>,
    start: Offset,
    stack: &mut Vec<Work<'ast>>,
) {
    let base = RaStackMark(stack.len());
    for child in green_child_nodes(node, start) {
        if schemas::raw_kind(child.green.0.kind().0) != SyntaxKind::NAME_REF {
            stack.push(Work::Visit(child));
        }
    }
    reverse_from(stack, base);
}

/// Push direct children of a `PATH_EXPR` or `PATH_TYPE` wrapper onto `stack`.
pub(super) fn push_path_wrapper<'ast>(
    wrapper: GreenSpan<'ast>,
    access: BindingAccess,
    stack: &mut Vec<Work<'ast>>,
) {
    let base = RaStackMark(stack.len());
    for child in green_child_nodes(wrapper.green, wrapper.span.start) {
        if schemas::raw_kind(child.green.0.kind().0) == SyntaxKind::PATH {
            stack.push(Work::RecordPath {
                path: child,
                use_span: wrapper.span,
                access,
            });
        } else {
            stack.push(Work::Visit(child));
        }
    }
    reverse_from(stack, base);
}

/// Push nested `PATH` and `PATH_SEGMENT` children inside a `PATH` to locate `GENERIC_ARG_LIST`s.
pub(super) fn push_path_generic_args<'ast>(
    node: GreenView<'ast>,
    start: Offset,
    stack: &mut Vec<Work<'ast>>,
) {
    let base = RaStackMark(stack.len());
    for child in green_child_nodes(node, start) {
        let kind = schemas::raw_kind(child.green.0.kind().0);
        if kind == SyntaxKind::PATH {
            stack.push(Work::PathGenericArgs(child));
        } else if kind == SyntaxKind::PATH_SEGMENT {
            stack.push(Work::SegmentGenericArgs(child));
        } else {
            // Non-segment children carry no generic argument lists.
        }
    }
    reverse_from(stack, base);
}

/// Push `GENERIC_ARG_LIST` children inside one `PATH_SEGMENT`.
pub(super) fn push_segment_generic_args<'ast>(
    node: GreenView<'ast>,
    start: Offset,
    stack: &mut Vec<Work<'ast>>,
) {
    let base = RaStackMark(stack.len());
    for child in green_child_nodes(node, start) {
        if schemas::raw_kind(child.green.0.kind().0) == SyntaxKind::GENERIC_ARG_LIST {
            stack.push(Work::Visit(child));
        }
    }
    reverse_from(stack, base);
}

/// Push child patterns and embedded path references inside a pattern node being bound.
pub(super) fn push_bind_pat_children<'ast>(
    pat: GreenSpan<'ast>,
    parent_kind: SyntaxKind,
    bind_kind: RaBindingKind,
    stack: &mut Vec<Work<'ast>>,
) {
    let base = RaStackMark(stack.len());
    for child in green_child_nodes(pat.green, pat.span.start) {
        let sub_kind = schemas::raw_kind(child.green.0.kind().0);
        if parent_kind == SyntaxKind::IDENT_PAT {
            if syn::is_pat_kind(sub_kind) == Flag::Raised {
                stack.push(Work::BindPat {
                    pat: child,
                    bind_kind,
                });
            }
        } else if syn::is_binding_pat_kind(sub_kind) == Flag::Raised
            || sub_kind == SyntaxKind::PATH_PAT
        {
            stack.push(Work::BindPat {
                pat: child,
                bind_kind,
            });
        } else if sub_kind == SyntaxKind::PATH {
            stack.push(Work::RecordPath {
                path: child,
                use_span: child.span,
                access: BindingAccess::Read,
            });
        } else {
            // Literals, wildcards, and field labels introduce no bindings.
        }
    }
    reverse_from(stack, base);
}

/// Push direct children of a `RECORD_EXPR` (`PATH` as read reference, others visited).
pub(super) fn push_record_expr_children<'ast>(node: GreenSpan<'ast>, stack: &mut Vec<Work<'ast>>) {
    let base = RaStackMark(stack.len());
    for child in green_child_nodes(node.green, node.span.start) {
        if schemas::raw_kind(child.green.0.kind().0) == SyntaxKind::PATH {
            stack.push(Work::RecordPath {
                path: child,
                use_span: child.span,
                access: BindingAccess::Read,
            });
        } else {
            stack.push(Work::Visit(child));
        }
    }
    reverse_from(stack, base);
}

/// Push direct children of a `FN` or `CLOSURE_EXPR` (generics, params, body).
pub(super) fn push_fn_children<'ast>(node: GreenSpan<'ast>, stack: &mut Vec<Work<'ast>>) {
    let base = RaStackMark(stack.len());
    for child in green_child_nodes(node.green, node.span.start) {
        let kind = schemas::raw_kind(child.green.0.kind().0);
        if kind == SyntaxKind::GENERIC_PARAM_LIST {
            stack.push(Work::GenericParamList(child));
        } else if kind == SyntaxKind::PARAM_LIST {
            stack.push(Work::ParamList(child));
        } else {
            stack.push(Work::Visit(child));
        }
    }
    reverse_from(stack, base);
}

/// Push direct children of a `MATCH_ARM` (patterns bound as variables, guard/body visited).
pub(super) fn push_match_arm_children<'ast>(node: GreenSpan<'ast>, stack: &mut Vec<Work<'ast>>) {
    let base = RaStackMark(stack.len());
    for child in green_child_nodes(node.green, node.span.start) {
        if syn::is_pat_kind(schemas::raw_kind(child.green.0.kind().0)) == Flag::Raised {
            stack.push(Work::BindPat {
                pat: child,
                bind_kind: RaBindingKind::Variable,
            });
        } else {
            stack.push(Work::Visit(child));
        }
    }
    reverse_from(stack, base);
}

/// Push direct children of a generic item declaration (`STRUCT`, `ENUM`, `TRAIT`, `IMPL`, `TYPE_ALIAS`).
pub(super) fn push_generic_item_children<'ast>(node: GreenSpan<'ast>, stack: &mut Vec<Work<'ast>>) {
    let base = RaStackMark(stack.len());
    for child in green_child_nodes(node.green, node.span.start) {
        if schemas::raw_kind(child.green.0.kind().0) == SyntaxKind::GENERIC_PARAM_LIST {
            stack.push(Work::GenericParamList(child));
        } else {
            stack.push(Work::Visit(child));
        }
    }
    reverse_from(stack, base);
}

/// Enqueue direct `USE_TREE` children of one `USE` item in source order.
pub(super) fn push_use_trees<'ast>(use_node: GreenSpan<'ast>, stack: &mut Vec<Work<'ast>>) {
    let base = RaStackMark(stack.len());
    for child in green_child_nodes(use_node.green, use_node.span.start) {
        if schemas::raw_kind(child.green.0.kind().0) == SyntaxKind::USE_TREE {
            stack.push(Work::HoistUseTree {
                tree: child,
                inherited: FoundIdent::Absent,
            });
        }
    }
    reverse_from(stack, base);
}

/// Visit non-pattern children of a `LET_STMT`, then finish binding its first pattern child.
pub(super) fn push_let_stmt<'ast>(node: GreenSpan<'ast>, stack: &mut Vec<Work<'ast>>) {
    let base = RaStackMark(stack.len());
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
        stack.push(Work::FinishLetStmt {
            stmt_span: node.span,
            pat,
        });
    }
    reverse_from(stack, base);
}

/// Visit non-pattern children of a `LET_EXPR` or `PARAM`, then bind its first pattern child.
pub(super) fn push_pat_owner<'ast>(
    node: GreenSpan<'ast>,
    bind_kind: RaBindingKind,
    stack: &mut Vec<Work<'ast>>,
) {
    let base = RaStackMark(stack.len());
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
        stack.push(Work::BindPat { pat, bind_kind });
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
        let base = RaStackMark(stack.len());
        for child in green_child_nodes(target.green, target.span.start) {
            stack.push(Work::AssignTarget {
                target: child,
                access,
            });
        }
        reverse_from(stack, base);
    } else {
        stack.push(Work::Visit(target));
    }
}

/// Schedule a `FOR_EXPR`, evaluating its iterable in outer scope before entering the loop scope.
pub(super) fn push_for_expr<'ast>(node: GreenSpan<'ast>, stack: &mut Vec<Work<'ast>>) {
    let base = RaStackMark(stack.len());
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
    let base = RaStackMark(stack.len());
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
