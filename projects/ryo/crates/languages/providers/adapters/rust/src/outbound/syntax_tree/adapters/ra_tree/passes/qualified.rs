//! Scope-aware Rust `SyntaxProperty::QualifiedName` resolution over a borrowed Rowan green tree.

use super::super::schemas;
use super::super::types::{GreenChild, GreenView, QualifiedSpanKey, QualifiedText, ScopeBase};
use super::binding_syntax as syn;
use super::qualified_resolve::{
    self as resolve, FoundGreen, RaNamespace, RaScope, RaScopeKind, ResolvedPath,
};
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
        saved_base: ScopeBase,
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
struct QualWalker<'ast> {
    /// Active stack of lexical scopes across nested blocks and inline modules.
    scopes: Vec<RaScope>,
    /// Starting index in `scopes` for the active inline module boundary.
    scope_base: ScopeBase,
    /// Output map from span key to resolved qualified path text.
    out: FxHashMap<QualifiedSpanKey, QualifiedText>,
    /// Explicit LIFO traversal worklist.
    stack: Vec<QualWork<'ast>>,
}

/// Collect scope-aware Rust `SyntaxProperty::QualifiedName` keyed by `QualifiedSpanKey`.
pub(in super::super) fn collect_qualified_names(
    root: GreenView<'_>,
    bom: Offset,
) -> FxHashMap<QualifiedSpanKey, QualifiedText> {
    let mut walker = QualWalker {
        scopes: vec![RaScope::block()],
        scope_base: ScopeBase(0_usize),
        out: FxHashMap::with_hasher(FxBuildHasher),
        stack: Vec::with_capacity(64_usize),
    };
    resolve::precollect_container_bindings(root, &mut walker.scopes);
    walker.push_ra_children(root, bom);
    while let Some(work) = walker.stack.pop() {
        match work {
            QualWork::Visit { node, span } => walker.step_visit(node, span),
            QualWork::ParamList { node, start } => {
                walker.stack.push(QualWork::BindPat(node));
                walker.push_ra_children(node, start);
            }
            QualWork::BindPat(pat) => resolve::bind_ra_pat(pat, &mut walker.scopes),
            QualWork::EnterModuleItems { node, start } => {
                let saved_base = walker.scope_base;
                walker.scope_base = ScopeBase(walker.scopes.len());
                walker.scopes.push(RaScope::block());
                resolve::precollect_container_bindings(node, &mut walker.scopes);
                walker.stack.push(QualWork::ExitModule { saved_base });
                walker.push_ra_children(node, start);
            }
            QualWork::ExitModule { saved_base } => {
                drop(walker.scopes.pop());
                walker.scope_base = saved_base;
            }
            QualWork::EnterForScope { pat, block } => {
                walker.scopes.push(RaScope::block());
                if let FoundGreen::Node(pat_node) = pat {
                    resolve::bind_ra_pat(pat_node, &mut walker.scopes);
                }
                walker.stack.push(QualWork::PopScope);
                if let FoundBlock::Block { body, start, end } = block {
                    walker.stack.push(QualWork::Visit {
                        node: body,
                        span: QualifiedSpanKey { start, end },
                    });
                }
            }
            QualWork::PopScope => drop(walker.scopes.pop()),
        }
    }
    walker.out
}

impl<'ast> QualWalker<'ast> {
    /// Borrow the lexical scopes visible inside the current inline module boundary.
    fn active_scopes(&self) -> &[RaScope] {
        let mut active: &[RaScope] = &[];
        if let Some(slice) = self.scopes.get(self.scope_base.0..) {
            active = slice;
        }
        active
    }

    /// Push `QualWork::Visit` for direct child green nodes of `parent` in source-order pop sequence.
    fn push_ra_children(&mut self, parent: GreenView<'ast>, start: Offset) {
        let base = self.stack.len();
        let mut cursor = u32::from(start);
        for child in schemas::green_children(parent) {
            let len = schemas::green_child_len(child);
            let child_start = Offset::from(cursor);
            cursor = cursor.saturating_add(u32::from(len));
            if let GreenChild::Node { green, .. } = child {
                self.stack.push(QualWork::Visit {
                    node: green,
                    span: QualifiedSpanKey {
                        start: child_start,
                        end: Offset::from(cursor),
                    },
                });
            }
        }
        if let Some(added) = self.stack.get_mut(base..) {
            added.reverse();
        }
    }

    /// Push `ITEM_LIST` children of an inline `MODULE` onto `self.stack`.
    fn push_module_items(&mut self, parent: GreenView<'ast>, start: Offset) {
        let base = self.stack.len();
        let mut cursor = u32::from(start);
        for child in schemas::green_children(parent) {
            let len = schemas::green_child_len(child);
            let child_start = Offset::from(cursor);
            cursor = cursor.saturating_add(u32::from(len));
            if let GreenChild::Node { green, .. } = child
                && schemas::raw_kind(green.0.kind().0) == SyntaxKind::ITEM_LIST
            {
                self.stack.push(QualWork::EnterModuleItems {
                    node: green,
                    start: child_start,
                });
            }
        }
        if let Some(added) = self.stack.get_mut(base..) {
            added.reverse();
        }
    }

    /// Push `PARAM_LIST` and body children of a `FN` or `CLOSURE_EXPR` onto `self.stack`.
    fn push_fn_children(&mut self, parent: GreenView<'ast>, start: Offset) {
        let base = self.stack.len();
        let mut cursor = u32::from(start);
        for child in schemas::green_children(parent) {
            let len = schemas::green_child_len(child);
            let child_start = Offset::from(cursor);
            cursor = cursor.saturating_add(u32::from(len));
            if let GreenChild::Node { green, .. } = child {
                let child_span = QualifiedSpanKey {
                    start: child_start,
                    end: Offset::from(cursor),
                };
                if schemas::raw_kind(green.0.kind().0) == SyntaxKind::PARAM_LIST {
                    self.stack.push(QualWork::ParamList {
                        node: green,
                        start: child_span.start,
                    });
                } else {
                    self.stack.push(QualWork::Visit {
                        node: green,
                        span: child_span,
                    });
                }
            }
        }
        if let Some(added) = self.stack.get_mut(base..) {
            added.reverse();
        }
    }

    /// Push pattern and guard/body children of a `MATCH_ARM` onto `self.stack`.
    fn push_match_arm_children(&mut self, parent: GreenView<'ast>, start: Offset) {
        let base = self.stack.len();
        let mut cursor = u32::from(start);
        for child in schemas::green_children(parent) {
            let len = schemas::green_child_len(child);
            let child_start = Offset::from(cursor);
            cursor = cursor.saturating_add(u32::from(len));
            if let GreenChild::Node { green, .. } = child {
                let child_span = QualifiedSpanKey {
                    start: child_start,
                    end: Offset::from(cursor),
                };
                if syn::is_pat_kind(schemas::raw_kind(green.0.kind().0)) == Flag::Raised {
                    self.stack.push(QualWork::BindPat(green));
                } else {
                    self.stack.push(QualWork::Visit {
                        node: green,
                        span: child_span,
                    });
                }
            }
        }
        if let Some(added) = self.stack.get_mut(base..) {
            added.reverse();
        }
    }

    /// Push initializer children and trailing pattern bind for `LET_STMT` / `LET_EXPR`.
    fn push_let_work(&mut self, node: GreenView<'ast>, start: Offset) {
        let base = self.stack.len();
        let mut pat_node = FoundGreen::Absent;
        let mut cursor = u32::from(start);
        for child in schemas::green_children(node) {
            let len = schemas::green_child_len(child);
            let child_start = Offset::from(cursor);
            cursor = cursor.saturating_add(u32::from(len));
            if let GreenChild::Node { green, .. } = child {
                if syn::is_pat_kind(schemas::raw_kind(green.0.kind().0)) == Flag::Raised
                    && matches!(pat_node, FoundGreen::Absent)
                {
                    pat_node = FoundGreen::Node(green);
                } else {
                    self.stack.push(QualWork::Visit {
                        node: green,
                        span: QualifiedSpanKey {
                            start: child_start,
                            end: Offset::from(cursor),
                        },
                    });
                }
            }
        }
        if let FoundGreen::Node(pat) = pat_node {
            self.stack.push(QualWork::BindPat(pat));
        }
        if let Some(added) = self.stack.get_mut(base..) {
            added.reverse();
        }
    }

    /// Push scoped condition/then/else visits for `IF_EXPR`.
    fn push_if_work(&mut self, node: GreenView<'ast>, start: Offset) {
        self.scopes.push(RaScope::block());
        let base = self.stack.len();
        let mut popped = Flag::Lowered;
        let mut cursor = u32::from(start);
        for child in schemas::green_children(node) {
            let len = schemas::green_child_len(child);
            let child_start = Offset::from(cursor);
            cursor = cursor.saturating_add(u32::from(len));
            match child {
                GreenChild::Token {
                    kind: SyntaxKind::ELSE_KW,
                    ..
                } if popped == Flag::Lowered => {
                    self.stack.push(QualWork::PopScope);
                    popped = Flag::Raised;
                }
                GreenChild::Node { green, .. } => {
                    self.stack.push(QualWork::Visit {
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
            self.stack.push(QualWork::PopScope);
        }
        if let Some(added) = self.stack.get_mut(base..) {
            added.reverse();
        }
    }

    /// Push iterable visits and scoped loop body work for `FOR_EXPR`.
    fn push_for_work(&mut self, node: GreenView<'ast>, start: Offset) {
        let base = self.stack.len();
        let mut pat_node = FoundGreen::Absent;
        let mut block = FoundBlock::Absent;
        let mut cursor = u32::from(start);
        for child in schemas::green_children(node) {
            let len = schemas::green_child_len(child);
            let child_start = Offset::from(cursor);
            cursor = cursor.saturating_add(u32::from(len));
            if let GreenChild::Node { green, .. } = child {
                let sub_kind = schemas::raw_kind(green.0.kind().0);
                if syn::is_pat_kind(sub_kind) == Flag::Raised
                    && matches!(pat_node, FoundGreen::Absent)
                {
                    pat_node = FoundGreen::Node(green);
                } else if sub_kind == SyntaxKind::BLOCK_EXPR {
                    block = FoundBlock::Block {
                        body: green,
                        start: child_start,
                        end: Offset::from(cursor),
                    };
                } else {
                    self.stack.push(QualWork::Visit {
                        node: green,
                        span: QualifiedSpanKey {
                            start: child_start,
                            end: Offset::from(cursor),
                        },
                    });
                }
            }
        }
        self.stack.push(QualWork::EnterForScope {
            pat: pat_node,
            block,
        });
        if let Some(added) = self.stack.get_mut(base..) {
            added.reverse();
        }
    }

    /// Visit one Rust green node recording lexically scoped qualified names onto `self.stack`.
    fn step_visit(&mut self, node: GreenView<'ast>, span: QualifiedSpanKey) {
        let kind = schemas::raw_kind(node.0.kind().0);
        if matches!(kind, SyntaxKind::USE | SyntaxKind::ATTR) {
            return;
        }
        if matches!(
            kind,
            SyntaxKind::PATH_EXPR | SyntaxKind::PATH_TYPE | SyntaxKind::PATH
        ) {
            let resolved = if kind == SyntaxKind::PATH {
                if self.out.contains_key(&span) {
                    ResolvedPath::Absent
                } else {
                    resolve::resolve_ra_path(node, self.active_scopes(), RaNamespace::Value)
                }
            } else if kind == SyntaxKind::PATH_EXPR {
                resolve::resolve_ra_path_expr(node, self.active_scopes(), RaNamespace::Value)
            } else {
                resolve::resolve_ra_path_expr(node, self.active_scopes(), RaNamespace::Type)
            };
            if let ResolvedPath::Text(text) = resolved {
                drop(self.out.insert(span, text));
            }
            self.push_ra_children(node, span.start);
            return;
        }
        if kind == SyntaxKind::MODULE {
            self.push_module_items(node, span.start);
            return;
        }
        if matches!(kind, SyntaxKind::STMT_LIST | SyntaxKind::ITEM_LIST) {
            self.scopes.push(RaScope::block());
            resolve::precollect_container_bindings(node, &mut self.scopes);
            self.stack.push(QualWork::PopScope);
            self.push_ra_children(node, span.start);
            return;
        }
        if matches!(kind, SyntaxKind::FN | SyntaxKind::CLOSURE_EXPR) {
            let scope_kind = if kind == SyntaxKind::FN {
                RaScopeKind::Function
            } else {
                RaScopeKind::Block
            };
            self.scopes.push(RaScope::with_kind(scope_kind));
            self.stack.push(QualWork::PopScope);
            self.push_fn_children(node, span.start);
            return;
        }
        if matches!(kind, SyntaxKind::LET_STMT | SyntaxKind::LET_EXPR) {
            self.push_let_work(node, span.start);
            return;
        }
        if kind == SyntaxKind::IF_EXPR {
            self.push_if_work(node, span.start);
            return;
        }
        if kind == SyntaxKind::WHILE_EXPR {
            self.scopes.push(RaScope::block());
            self.stack.push(QualWork::PopScope);
            self.push_ra_children(node, span.start);
            return;
        }
        if kind == SyntaxKind::FOR_EXPR {
            self.push_for_work(node, span.start);
            return;
        }
        if kind == SyntaxKind::MATCH_ARM {
            self.scopes.push(RaScope::block());
            self.stack.push(QualWork::PopScope);
            self.push_match_arm_children(node, span.start);
            return;
        }
        self.push_ra_children(node, span.start);
    }
}
