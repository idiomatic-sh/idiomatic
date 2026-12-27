//! Scope-aware Rust `SyntaxProperty::QualifiedName` resolution over a borrowed Rowan green tree.

mod resolve;

use self::resolve::{
    FoundGreen, RaNamespace, RaScope, RaScopeKind, ResolvedPath, bind_ra_pat,
    precollect_container_bindings, resolve_ra_path, resolve_ra_path_expr,
};
use super::super::schemas::{self, GreenChild};
use super::super::types::{GreenView, QualifiedSpanKey, QualifiedText};
use super::binding_syntax as syn;
use ra_ap_syntax::SyntaxKind;
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::{Flag, Offset};

/// Optional located block body inside a `for` expression.
enum FoundBlock<'ast> {
    /// Loop body block has not been seen yet.
    Absent,
    /// Loop body block with its source span.
    Block {
        /// Borrowed block green node.
        body: GreenView<'ast>,
        /// Block start byte offset.
        start: Offset,
        /// Block end byte offset.
        end: Offset,
    },
}

/// Explicit heap worklist item replacing mutual recursion in Rust qualified-name traversal.
enum QualWork<'ast> {
    /// Visit one Rust syntax node at `span`.
    Visit {
        /// Borrowed green node.
        node: GreenView<'ast>,
        /// Exact source span key.
        span: QualifiedSpanKey,
    },
    /// Visit children of a `PARAM_LIST`, then bind all parameter pattern names.
    ParamList {
        /// Borrowed `PARAM_LIST` green node.
        node: GreenView<'ast>,
        /// Start byte offset of the `PARAM_LIST`.
        start: Offset,
    },
    /// Bind all identifier pattern names inside `pat` as `RaBinding::Local`.
    BindPat(GreenView<'ast>),
    /// Enter an isolated module `ITEM_LIST` scope.
    EnterModuleItems {
        /// Borrowed `ITEM_LIST` green node inside a `MODULE`.
        node: GreenView<'ast>,
        /// Start byte offset of the `ITEM_LIST`.
        start: Offset,
    },
    /// Exit an isolated module scope and restore the enclosing module base index.
    ExitModule {
        /// Prior `scope_base` index to restore.
        saved_base: usize,
    },
    /// Enter a `FOR_EXPR` loop scope after its iterable has been visited.
    EnterForScope {
        /// Optional loop pattern to bind.
        pat: FoundGreen<'ast>,
        /// Optional loop body block to visit.
        block: FoundBlock<'ast>,
    },
    /// Pop the active lexical scope frame.
    PopScope,
}

/// Iterative walker collecting scope-aware Rust `SyntaxProperty::QualifiedName` values.
struct QualWalker {
    /// Active stack of lexical scopes across nested blocks and inline modules.
    scopes: Vec<RaScope>,
    /// Starting index in `scopes` for the active inline module boundary.
    scope_base: usize,
    /// Output map from span key to resolved qualified path text.
    out: FxHashMap<QualifiedSpanKey, QualifiedText>,
}

/// Collect scope-aware Rust `SyntaxProperty::QualifiedName` keyed by `QualifiedSpanKey`.
pub(in super::super) fn collect_qualified_names(
    root: GreenView<'_>,
    bom: Offset,
) -> FxHashMap<QualifiedSpanKey, QualifiedText> {
    let mut walker = QualWalker {
        scopes: vec![RaScope::block()],
        scope_base: 0_usize,
        out: FxHashMap::with_hasher(FxBuildHasher),
    };
    precollect_container_bindings(root, &mut walker.scopes);
    let mut stack = Vec::new();
    push_ra_children(root, bom, &mut stack);
    walker.run_worklist(&mut stack);
    walker.out
}

/// Yield direct child green nodes of `parent` paired with their exact `QualifiedSpanKey`.
fn green_child_spans(
    parent: GreenView<'_>,
    start: Offset,
) -> impl Iterator<Item = (GreenView<'_>, QualifiedSpanKey)> {
    let mut cursor = u32::from(start);
    schemas::green_children(parent).filter_map(move |child| {
        let len = child.len();
        let child_start = Offset::from(cursor);
        cursor = cursor.saturating_add(u32::from(len));
        match child {
            GreenChild::Node { green, .. } => Some((
                green,
                QualifiedSpanKey {
                    start: child_start,
                    end: Offset::from(cursor),
                },
            )),
            GreenChild::Token { .. } => None,
        }
    })
}

/// Reverse the slice pushed onto `stack` starting at `base` so LIFO pops preserve source order.
fn reverse_from<T>(stack: &mut [T], base: usize) {
    if let Some(added) = stack.get_mut(base..) {
        added.reverse();
    }
}

/// Map direct child nodes of `parent` onto `stack` in source-order pop sequence.
fn push_children_with<'ast>(
    parent: GreenView<'ast>,
    start: Offset,
    stack: &mut Vec<QualWork<'ast>>,
    mut map: impl FnMut(GreenView<'ast>, QualifiedSpanKey, &mut Vec<QualWork<'ast>>),
) {
    let base = stack.len();
    for (node, span) in green_child_spans(parent, start) {
        map(node, span, stack);
    }
    reverse_from(stack, base);
}

/// Push `QualWork::Visit` for direct child green nodes of `parent` in source-order pop sequence.
fn push_ra_children<'ast>(parent: GreenView<'ast>, start: Offset, stack: &mut Vec<QualWork<'ast>>) {
    push_children_with(parent, start, stack, |node, span, out| {
        out.push(QualWork::Visit { node, span });
    });
}

impl QualWalker {
    /// Borrow the lexical scopes visible inside the current inline module boundary.
    fn active_scopes(&self) -> &[RaScope] {
        self.scopes.get(self.scope_base..).unwrap_or(&[])
    }

    /// Drain the explicit heap worklist until all qualified names have been collected.
    fn run_worklist(&mut self, stack: &mut Vec<QualWork<'_>>) {
        while let Some(work) = stack.pop() {
            match work {
                QualWork::Visit { node, span } => self.step_visit(node, span, stack),
                QualWork::ParamList { node, start } => {
                    stack.push(QualWork::BindPat(node));
                    push_ra_children(node, start, stack);
                }
                QualWork::BindPat(pat) => bind_ra_pat(pat, &mut self.scopes),
                QualWork::EnterModuleItems { node, start } => {
                    let saved_base = self.scope_base;
                    self.scope_base = self.scopes.len();
                    self.scopes.push(RaScope::block());
                    precollect_container_bindings(node, &mut self.scopes);
                    stack.push(QualWork::ExitModule { saved_base });
                    push_ra_children(node, start, stack);
                }
                QualWork::ExitModule { saved_base } => {
                    drop(self.scopes.pop());
                    self.scope_base = saved_base;
                }
                QualWork::EnterForScope { pat, block } => {
                    self.scopes.push(RaScope::block());
                    if let FoundGreen::Node(pat_node) = pat {
                        bind_ra_pat(pat_node, &mut self.scopes);
                    }
                    stack.push(QualWork::PopScope);
                    if let FoundBlock::Block { body, start, end } = block {
                        stack.push(QualWork::Visit {
                            node: body,
                            span: QualifiedSpanKey { start, end },
                        });
                    }
                }
                QualWork::PopScope => drop(self.scopes.pop()),
            }
        }
    }

    /// Schedule a Rust `FN` or `CLOSURE_EXPR` node with its parameter-binding scope frame.
    fn step_param_scope<'ast>(
        &mut self,
        node: GreenView<'ast>,
        start: Offset,
        stack: &mut Vec<QualWork<'ast>>,
    ) {
        let scope_kind = if schemas::raw_kind(node.0.kind().0) == SyntaxKind::FN {
            RaScopeKind::Function
        } else {
            RaScopeKind::Block
        };
        self.scopes.push(RaScope::with_kind(scope_kind));
        stack.push(QualWork::PopScope);
        push_children_with(node, start, stack, |green, child_span, out| {
            if schemas::raw_kind(green.0.kind().0) == SyntaxKind::PARAM_LIST {
                out.push(QualWork::ParamList {
                    node: green,
                    start: child_span.start,
                });
            } else {
                out.push(QualWork::Visit {
                    node: green,
                    span: child_span,
                });
            }
        });
    }

    /// Schedule a Rust `LET_STMT` or `LET_EXPR`, visiting initializer/type before binding `pat`.
    fn step_let_binding<'ast>(
        node: GreenView<'ast>,
        start: Offset,
        stack: &mut Vec<QualWork<'ast>>,
    ) {
        let base = stack.len();
        let mut pat_node = FoundGreen::Absent;
        for (green, span) in green_child_spans(node, start) {
            if syn::is_pat_kind(schemas::raw_kind(green.0.kind().0)) == Flag::Raised
                && matches!(pat_node, FoundGreen::Absent)
            {
                pat_node = FoundGreen::Node(green);
            } else {
                stack.push(QualWork::Visit { node: green, span });
            }
        }
        if let FoundGreen::Node(pat) = pat_node {
            stack.push(QualWork::BindPat(pat));
        }
        reverse_from(stack, base);
    }

    /// Schedule a Rust `IF_EXPR`, scoping `if let` bindings strictly to condition and then-branch.
    fn step_if_expr<'ast>(
        &mut self,
        node: GreenView<'ast>,
        start: Offset,
        stack: &mut Vec<QualWork<'ast>>,
    ) {
        self.scopes.push(RaScope::block());
        let base = stack.len();
        let mut popped = Flag::Lowered;
        let mut cursor = u32::from(start);
        for child in schemas::green_children(node) {
            let len = child.len();
            let child_start = Offset::from(cursor);
            cursor = cursor.saturating_add(u32::from(len));
            match child {
                GreenChild::Token {
                    kind: SyntaxKind::ELSE_KW,
                    ..
                } if popped == Flag::Lowered => {
                    stack.push(QualWork::PopScope);
                    popped = Flag::Raised;
                }
                GreenChild::Node { green, .. } => {
                    stack.push(QualWork::Visit {
                        node: green,
                        span: QualifiedSpanKey {
                            start: child_start,
                            end: Offset::from(cursor),
                        },
                    });
                }
                GreenChild::Token { .. } => {}
            }
        }
        if popped == Flag::Lowered {
            stack.push(QualWork::PopScope);
        }
        reverse_from(stack, base);
    }

    /// Schedule a Rust `FOR_EXPR`, evaluating its iterable in outer scope before binding `pat`.
    fn step_for_expr<'ast>(node: GreenView<'ast>, start: Offset, stack: &mut Vec<QualWork<'ast>>) {
        let base = stack.len();
        let mut pat_node = FoundGreen::Absent;
        let mut block = FoundBlock::Absent;
        for (green, span) in green_child_spans(node, start) {
            let sub_kind = schemas::raw_kind(green.0.kind().0);
            if syn::is_pat_kind(sub_kind) == Flag::Raised && matches!(pat_node, FoundGreen::Absent)
            {
                pat_node = FoundGreen::Node(green);
            } else if sub_kind == SyntaxKind::BLOCK_EXPR {
                block = FoundBlock::Block {
                    body: green,
                    start: span.start,
                    end: span.end,
                };
            } else {
                stack.push(QualWork::Visit { node: green, span });
            }
        }
        stack.push(QualWork::EnterForScope {
            pat: pat_node,
            block,
        });
        reverse_from(stack, base);
    }

    /// Schedule a Rust `MATCH_ARM` inside its own pattern-binding scope frame.
    fn step_match_arm<'ast>(
        &mut self,
        node: GreenView<'ast>,
        start: Offset,
        stack: &mut Vec<QualWork<'ast>>,
    ) {
        self.scopes.push(RaScope::block());
        stack.push(QualWork::PopScope);
        push_children_with(node, start, stack, |green, child_span, out| {
            if syn::is_pat_kind(schemas::raw_kind(green.0.kind().0)) == Flag::Raised {
                out.push(QualWork::BindPat(green));
            } else {
                out.push(QualWork::Visit {
                    node: green,
                    span: child_span,
                });
            }
        });
    }

    /// Visit one Rust green node recording lexically scoped qualified names onto `stack`.
    fn step_visit<'ast>(
        &mut self,
        node: GreenView<'ast>,
        span: QualifiedSpanKey,
        stack: &mut Vec<QualWork<'ast>>,
    ) {
        let kind = schemas::raw_kind(node.0.kind().0);
        if matches!(kind, SyntaxKind::USE | SyntaxKind::ATTR) {
            return;
        }
        if matches!(kind, SyntaxKind::PATH_EXPR | SyntaxKind::PATH_TYPE) {
            let ns = if kind == SyntaxKind::PATH_EXPR {
                RaNamespace::Value
            } else {
                RaNamespace::Type
            };
            if let ResolvedPath::Text(resolved) =
                resolve_ra_path_expr(node, self.active_scopes(), ns)
            {
                drop(self.out.insert(span, resolved));
            }
            push_ra_children(node, span.start, stack);
            return;
        }
        if kind == SyntaxKind::PATH {
            if let ResolvedPath::Text(resolved) =
                resolve_ra_path(node, self.active_scopes(), RaNamespace::Value)
                && !self.out.contains_key(&span)
            {
                drop(self.out.insert(span, resolved));
            }
            push_ra_children(node, span.start, stack);
            return;
        }
        if kind == SyntaxKind::MODULE {
            push_children_with(node, span.start, stack, |green, child_span, out| {
                if schemas::raw_kind(green.0.kind().0) == SyntaxKind::ITEM_LIST {
                    out.push(QualWork::EnterModuleItems {
                        node: green,
                        start: child_span.start,
                    });
                }
            });
            return;
        }
        if matches!(kind, SyntaxKind::STMT_LIST | SyntaxKind::ITEM_LIST) {
            self.scopes.push(RaScope::block());
            precollect_container_bindings(node, &mut self.scopes);
            stack.push(QualWork::PopScope);
            push_ra_children(node, span.start, stack);
            return;
        }
        if matches!(kind, SyntaxKind::FN | SyntaxKind::CLOSURE_EXPR) {
            self.step_param_scope(node, span.start, stack);
            return;
        }
        if matches!(kind, SyntaxKind::LET_STMT | SyntaxKind::LET_EXPR) {
            Self::step_let_binding(node, span.start, stack);
            return;
        }
        if kind == SyntaxKind::IF_EXPR {
            self.step_if_expr(node, span.start, stack);
            return;
        }
        if kind == SyntaxKind::WHILE_EXPR {
            self.scopes.push(RaScope::block());
            stack.push(QualWork::PopScope);
            push_ra_children(node, span.start, stack);
            return;
        }
        if kind == SyntaxKind::FOR_EXPR {
            Self::step_for_expr(node, span.start, stack);
            return;
        }
        if kind == SyntaxKind::MATCH_ARM {
            self.step_match_arm(node, span.start, stack);
            return;
        }
        push_ra_children(node, span.start, stack);
    }
}
