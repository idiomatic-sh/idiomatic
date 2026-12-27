//! Lazy pure-Rust intra-file lexical scope and binding resolution pass backed by
//! the shared `LexicalScopeServicePort`.

mod work;

use self::work::{
    PathArgParent, Work, green_child_nodes, push_assign_target, push_bin_expr, push_children_with,
    push_for_expr, push_non_pat_then, push_path_generic_args, push_path_wrapper,
    push_visit_children, push_visit_skipping_name_ref, reverse_from,
};
use super::super::constants::{SELF_SEGMENT, WILDCARD_IDENT};
use super::super::schemas;
use super::super::types::{FrameIdent, GreenView, RaBindingKind, RaBindings, SynthScopeSeq};
use super::binding_syntax::{
    self as syn, DirectName, FoundGreenSpan, FoundIdent, GreenSpan, HoistedItem, PathHead,
    UseRename,
};
use crate::domain::syntax::types::LexemeText;
use ra_ap_syntax::SyntaxKind;
use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};
use ryo_language::walk::concepts::lexical_scope::interface::LexicalScopeServicePort;
use ryo_language::walk::concepts::lexical_scope::schema::{
    DeclOutcome, DeclPlacement, DeclSpec, LexicalScopeId, NamespaceId, RefSpec, SymbolResolution,
};
use ryo_language::walk::concepts::syntax_stream::schema::BindingAccess;
use ryo_language::{ByteSpan, Flag, NameText, Offset};

/// Single lexical namespace for Rust intra-file bindings.
const RUST_NAMESPACE: NamespaceId = NamespaceId(0);

/// Pure Rust intra-file lexical scope walker feeding the shared `LexicalScopeServicePort`.
struct BindingWalker<S> {
    /// Shared arena-backed lexical scope service.
    scope: S,
    /// O(1) lookup from declaration anchor span to exact target `SyntaxKind`.
    anchor_kinds: FxHashMap<ByteSpan, SyntaxKind>,
    /// Spans already bound to a scope frame (prevents collisions on same-span wrappers/root).
    scope_spans: FxHashSet<ByteSpan>,
    /// Counter for unique synthetic scope spans when two scope nodes share one byte span.
    synth_scope: SynthScopeSeq,
    /// Parallel stack of names bound directly in each active scope frame.
    frame_names: Vec<FxHashSet<FrameIdent>>,
}

/// Collect pure-Rust intra-file lexical scopes, bindings, and declaration anchor kinds lazily.
pub(in super::super) fn collect_bindings<S>(
    scope: S,
    root: GreenView<'_>,
    bom: Offset,
) -> RaBindings<S>
where
    S: LexicalScopeServicePort,
{
    let root_span = ByteSpan {
        start: Offset::from(0_u32),
        end: Offset::from(u32::from(bom).saturating_add(u32::from(root.0.text_len()))),
    };
    let mut scope_spans = FxHashSet::with_hasher(FxBuildHasher);
    scope_spans.extend([root_span]);
    let mut walker = BindingWalker {
        scope,
        anchor_kinds: FxHashMap::with_hasher(FxBuildHasher),
        scope_spans,
        synth_scope: SynthScopeSeq(0_u32),
        frame_names: vec![FxHashSet::with_hasher(FxBuildHasher)],
    };
    walker.hoist_container(root, bom);
    let mut stack = Vec::new();
    push_visit_children(root, bom, &mut stack);
    walker.run_worklist(&mut stack);
    RaBindings {
        scope: walker.scope,
        anchor_kinds: walker.anchor_kinds,
    }
}

impl<S> BindingWalker<S>
where
    S: LexicalScopeServicePort,
{
    /// Drain the explicit heap worklist until all scopes, bindings, and references are collected.
    fn run_worklist(&mut self, stack: &mut Vec<Work<'_>>) {
        while let Some(work) = stack.pop() {
            match work {
                Work::Visit(node) => self.step_visit(node, stack),
                Work::BindPat { pat, bind_kind } => self.step_bind_pat(pat, bind_kind, stack),
                Work::FinishLetStmt { stmt_span, pat } => {
                    if self.pat_shadows_current_frame(pat.green) == Flag::Raised {
                        self.push_frame(stmt_span);
                    }
                    stack.push(Work::BindPat {
                        pat,
                        bind_kind: RaBindingKind::Variable,
                    });
                }
                Work::GenericParamList(list) => {
                    push_children_with(list.green, list.span.start, stack, |child, out| {
                        out.push(Work::GenericParam(child));
                    });
                }
                Work::GenericParam(param) => self.step_generic_param(param, stack),
                Work::ParamList(list) => {
                    push_children_with(list.green, list.span.start, stack, |child, out| {
                        out.push(Work::Param(child));
                    });
                }
                Work::Param(param) => self.step_param(param, stack),
                Work::AssignTarget { target, access } => push_assign_target(target, access, stack),
                Work::RecordPath {
                    path,
                    use_span,
                    access,
                } => self.step_record_path(path, use_span, access, stack),
                Work::PathGenericArgs { node, parent } => {
                    push_path_generic_args(node.green, node.span.start, parent, stack);
                }
                Work::EnterForScope { span, pat, body } => {
                    self.step_enter_for_scope(span, pat, body, stack);
                }
                Work::ExitScopeTo(saved) => self.exit_scope_to(saved),
            }
        }
    }

    /// Push a new lexical scope frame anchored at `raw_span` (or a synthetic span on collision).
    fn push_frame(&mut self, raw_span: ByteSpan) {
        let scope_span = if self.scope_spans.insert(raw_span) {
            raw_span
        } else {
            self.synth_scope = SynthScopeSeq(self.synth_scope.0.saturating_add(1_u32));
            ByteSpan {
                start: Offset::from(u32::MAX.saturating_sub(self.synth_scope.0)),
                end: Offset::from(u32::MAX),
            }
        };
        let saved = self.scope.current_scope();
        let pushed = self.scope.push_scope(scope_span);
        debug_assert!(pushed != saved, "pushed scope must differ from parent");
        self.frame_names.push(FxHashSet::with_hasher(FxBuildHasher));
    }

    /// Push a lexical scope frame and return the enclosing scope id to restore later.
    fn enter_scope(&mut self, raw_span: ByteSpan) -> LexicalScopeId {
        let saved = self.scope.current_scope();
        self.push_frame(raw_span);
        saved
    }

    /// Unwind lexical scope frames back to `saved`.
    fn exit_scope_to(&mut self, saved: LexicalScopeId) {
        while self.scope.current_scope() != saved {
            let prev = self.scope.current_scope();
            let restored = self.scope.pop_scope();
            debug_assert!(
                restored != prev || prev.0 == 0_usize,
                "popped frame must restore parent"
            );
            drop(self.frame_names.pop());
        }
    }

    /// Whether `pat` binds any identifier already declared directly in the active frame.
    fn pat_shadows_current_frame(&self, pat: GreenView<'_>) -> Flag {
        match self.frame_names.last() {
            Some(frame) => syn::pat_shadows_frame(pat, frame),
            None => Flag::Lowered,
        }
    }

    /// Declare a symbol in the active scope and record its anchor `SyntaxKind`.
    fn declare(
        &mut self,
        decl_span: ByteSpan,
        node_span: ByteSpan,
        anchor_kind: SyntaxKind,
        name: LexemeText<'_>,
        kind: RaBindingKind,
    ) {
        if name.0.is_empty() || name.0 == WILDCARD_IDENT {
            return;
        }
        match self.scope.declare(DeclSpec {
            namespace: RUST_NAMESPACE,
            name: NameText::from(name.0),
            kind: syn::binding_kind_label(kind),
            decl_span,
            node_span,
            placement: DeclPlacement::CurrentScope,
        }) {
            DeclOutcome::Primary(_) => {
                if let Some(frame) = self.frame_names.last_mut() {
                    frame.extend([FrameIdent(Box::from(name.0))]);
                }
                self.anchor_kinds.extend([(node_span, anchor_kind)]);
            }
            DeclOutcome::Redeclared(_) => {}
        }
    }

    /// Record a reference occurrence at `span` with `access`.
    fn record_use(&mut self, name: LexemeText<'_>, span: ByteSpan, access: BindingAccess) {
        if name.0.is_empty() || name.0 == WILDCARD_IDENT {
            return;
        }
        match self.scope.record_ref(RefSpec {
            namespace: RUST_NAMESPACE,
            name: NameText::from(name.0),
            span,
            access,
            builtin: syn::builtin_status(name),
        }) {
            SymbolResolution::Symbol(_) | SymbolResolution::Builtin | SymbolResolution::Unbound => {
            }
        }
    }

    /// Hoist direct item declarations and `use` imports in a file, module, or block.
    fn hoist_container(&mut self, container: GreenView<'_>, start: Offset) {
        for child in syn::child_nodes(container, start) {
            let kind = schemas::raw_kind(child.green.0.kind().0);
            if kind == SyntaxKind::USE {
                self.hoist_use_item(child.green, child.span.start);
            } else if let HoistedItem::Named(bind_kind) = syn::hoisted_item_kind(kind)
                && let DirectName::Present { name, span } =
                    syn::direct_name_info(child.green, child.span.start)
            {
                self.declare(span, child.span, kind, name, bind_kind);
            } else {
                // Other container children do not hoist bindings.
            }
        }
    }

    /// Hoist all named imports introduced by a `USE` item.
    fn hoist_use_item(&mut self, use_node: GreenView<'_>, start: Offset) {
        for child in syn::child_nodes(use_node, start) {
            if schemas::raw_kind(child.green.0.kind().0) == SyntaxKind::USE_TREE {
                self.hoist_use_tree(child, FoundIdent::Absent);
            }
        }
    }

    /// Iteratively flatten one `USE_TREE` and declare each imported local binding.
    fn hoist_use_tree(&mut self, tree: GreenSpan<'_>, parent_last: FoundIdent<'_>) {
        let mut segs = Vec::new();
        let mut stack = vec![(tree, parent_last)];
        while let Some((cur, inherited)) = stack.pop() {
            let info = syn::inspect_use_tree(cur, inherited, &mut segs);
            if let FoundGreenSpan::Present(list) = info.list_node {
                syn::push_use_tree_list(list, info.last_seg, &mut stack);
                continue;
            }
            if info.is_star == Flag::Raised {
                continue;
            }
            match info.rename {
                UseRename::Discard => {}
                UseRename::Alias { name, span } => {
                    self.declare(
                        span,
                        cur.span,
                        SyntaxKind::USE_TREE,
                        name,
                        RaBindingKind::Import,
                    );
                }
                UseRename::None => {
                    if let FoundIdent::Text(name) = info.last_seg {
                        self.declare(
                            info.last_span,
                            cur.span,
                            SyntaxKind::USE_TREE,
                            name,
                            RaBindingKind::Import,
                        );
                    }
                }
            }
        }
    }

    /// Bind one pattern node and schedule any child patterns or embedded path references.
    fn step_bind_pat<'ast>(
        &mut self,
        pat: GreenSpan<'ast>,
        bind_kind: RaBindingKind,
        stack: &mut Vec<Work<'ast>>,
    ) {
        let kind = schemas::raw_kind(pat.green.0.kind().0);
        if kind == SyntaxKind::PATH_PAT {
            stack.push(Work::Visit(pat));
            return;
        }
        if kind == SyntaxKind::IDENT_PAT
            && let DirectName::Present { name, .. } =
                syn::direct_name_info(pat.green, pat.span.start)
        {
            self.declare(pat.span, pat.span, SyntaxKind::IDENT_PAT, name, bind_kind);
        }
        push_children_with(pat.green, pat.span.start, stack, |child, out| {
            let sub_kind = schemas::raw_kind(child.green.0.kind().0);
            if kind == SyntaxKind::IDENT_PAT {
                if syn::is_pat_kind(sub_kind) == Flag::Raised {
                    out.push(Work::BindPat {
                        pat: child,
                        bind_kind,
                    });
                }
            } else if syn::is_binding_pat_kind(sub_kind) == Flag::Raised
                || sub_kind == SyntaxKind::PATH_PAT
            {
                out.push(Work::BindPat {
                    pat: child,
                    bind_kind,
                });
            } else if sub_kind == SyntaxKind::PATH {
                out.push(Work::RecordPath {
                    path: child,
                    use_span: child.span,
                    access: BindingAccess::Read,
                });
            } else {
                // Literals, wildcards, and field labels introduce no bindings.
            }
        });
    }

    /// Process one direct child of a `GENERIC_PARAM_LIST`.
    fn step_generic_param<'ast>(&mut self, param: GreenSpan<'ast>, stack: &mut Vec<Work<'ast>>) {
        let kind = schemas::raw_kind(param.green.0.kind().0);
        let bind_kind = if kind == SyntaxKind::TYPE_PARAM {
            RaBindingKind::Type
        } else if kind == SyntaxKind::CONST_PARAM {
            RaBindingKind::Const
        } else {
            stack.push(Work::Visit(param));
            return;
        };
        if let DirectName::Present { name, span } =
            syn::direct_name_info(param.green, param.span.start)
        {
            self.declare(span, param.span, kind, name, bind_kind);
        }
        push_visit_children(param.green, param.span.start, stack);
    }

    /// Process one direct child of a `PARAM_LIST`.
    fn step_param<'ast>(&mut self, param: GreenSpan<'ast>, stack: &mut Vec<Work<'ast>>) {
        let kind = schemas::raw_kind(param.green.0.kind().0);
        if kind == SyntaxKind::SELF_PARAM {
            self.declare(
                param.span,
                param.span,
                SyntaxKind::SELF_PARAM,
                LexemeText(SELF_SEGMENT),
                RaBindingKind::Parameter,
            );
        } else if kind == SyntaxKind::PARAM {
            push_non_pat_then(param, stack, |pat| Work::BindPat {
                pat,
                bind_kind: RaBindingKind::Parameter,
            });
        } else {
            stack.push(Work::Visit(param));
        }
    }

    /// Record a lexical path reference and schedule any generic arguments inside `path`.
    fn step_record_path<'ast>(
        &mut self,
        path: GreenSpan<'ast>,
        use_span: ByteSpan,
        access: BindingAccess,
        stack: &mut Vec<Work<'ast>>,
    ) {
        match syn::path_head(path.green, path.span.start) {
            PathHead::Single { name } => self.record_use(name, use_span, access),
            PathHead::QualifiedHead { name, span } => {
                self.record_use(name, span, BindingAccess::Read);
            }
            PathHead::NonLexical => {}
        }
        push_path_generic_args(path.green, path.span.start, PathArgParent::Path, stack);
    }

    /// Enter a `FOR_EXPR` scope after its iterable expression has been visited.
    fn step_enter_for_scope<'ast>(
        &mut self,
        span: ByteSpan,
        pat: FoundGreenSpan<'ast>,
        body: FoundGreenSpan<'ast>,
        stack: &mut Vec<Work<'ast>>,
    ) {
        let saved = self.enter_scope(span);
        stack.push(Work::ExitScopeTo(saved));
        if let FoundGreenSpan::Present(body_node) = body {
            stack.push(Work::Visit(body_node));
        }
        if let FoundGreenSpan::Present(pat_node) = pat {
            stack.push(Work::BindPat {
                pat: pat_node,
                bind_kind: RaBindingKind::Variable,
            });
        }
    }

    /// Schedule an `IF_EXPR`, keeping `if let` bindings scoped strictly to condition and then-branch.
    fn step_if_expr<'ast>(&mut self, node: GreenSpan<'ast>, stack: &mut Vec<Work<'ast>>) {
        let else_offset = syn::else_keyword_offset(node.green, node.span.start);
        let saved = self.enter_scope(node.span);
        let base = stack.len();
        let mut popped = Flag::Lowered;
        for child in green_child_nodes(node.green, node.span.start) {
            if child.span.start >= else_offset && popped == Flag::Lowered {
                stack.push(Work::ExitScopeTo(saved));
                popped = Flag::Raised;
            }
            stack.push(Work::Visit(child));
        }
        if popped == Flag::Lowered {
            stack.push(Work::ExitScopeTo(saved));
        }
        reverse_from(stack, base);
    }

    /// Visit one Rust syntax node, populating scopes, bindings, and references via `stack`.
    fn step_visit<'ast>(&mut self, node: GreenSpan<'ast>, stack: &mut Vec<Work<'ast>>) {
        let kind = schemas::raw_kind(node.green.0.kind().0);
        if matches!(kind, SyntaxKind::USE | SyntaxKind::ATTR) {
            return;
        }
        if matches!(kind, SyntaxKind::STMT_LIST | SyntaxKind::ITEM_LIST) {
            let saved = self.enter_scope(node.span);
            self.hoist_container(node.green, node.span.start);
            stack.push(Work::ExitScopeTo(saved));
            push_visit_children(node.green, node.span.start, stack);
            return;
        }
        if matches!(kind, SyntaxKind::FN | SyntaxKind::CLOSURE_EXPR) {
            let saved = self.enter_scope(node.span);
            stack.push(Work::ExitScopeTo(saved));
            push_children_with(node.green, node.span.start, stack, |child, out| {
                let child_kind = schemas::raw_kind(child.green.0.kind().0);
                if child_kind == SyntaxKind::GENERIC_PARAM_LIST {
                    out.push(Work::GenericParamList(child));
                } else if child_kind == SyntaxKind::PARAM_LIST {
                    out.push(Work::ParamList(child));
                } else {
                    out.push(Work::Visit(child));
                }
            });
            return;
        }
        if kind == SyntaxKind::LET_STMT {
            push_non_pat_then(node, stack, |pat| Work::FinishLetStmt {
                stmt_span: node.span,
                pat,
            });
            return;
        }
        if kind == SyntaxKind::LET_EXPR {
            push_non_pat_then(node, stack, |pat| Work::BindPat {
                pat,
                bind_kind: RaBindingKind::Variable,
            });
            return;
        }
        if kind == SyntaxKind::IF_EXPR {
            self.step_if_expr(node, stack);
            return;
        }
        if kind == SyntaxKind::WHILE_EXPR {
            let saved = self.enter_scope(node.span);
            stack.push(Work::ExitScopeTo(saved));
            push_visit_children(node.green, node.span.start, stack);
            return;
        }
        if kind == SyntaxKind::FOR_EXPR {
            push_for_expr(node, stack);
            return;
        }
        if kind == SyntaxKind::MATCH_ARM {
            let saved = self.enter_scope(node.span);
            stack.push(Work::ExitScopeTo(saved));
            push_children_with(node.green, node.span.start, stack, |child, out| {
                if syn::is_pat_kind(schemas::raw_kind(child.green.0.kind().0)) == Flag::Raised {
                    out.push(Work::BindPat {
                        pat: child,
                        bind_kind: RaBindingKind::Variable,
                    });
                } else {
                    out.push(Work::Visit(child));
                }
            });
            return;
        }
        if syn::has_same_span_child(node.green, node.span) == Flag::Lowered
            && !self.scope_spans.contains(&node.span)
        {
            self.scope.record_node_scope(node.span);
        }
        self.step_expr_or_item(node, kind, stack);
    }

    /// Schedule non-control-flow expressions, field/record accesses, and generic item declarations.
    fn step_expr_or_item<'ast>(
        &mut self,
        node: GreenSpan<'ast>,
        kind: SyntaxKind,
        stack: &mut Vec<Work<'ast>>,
    ) {
        if kind == SyntaxKind::PATH_EXPR {
            push_path_wrapper(node, BindingAccess::Read, stack);
        } else if kind == SyntaxKind::PATH_TYPE {
            push_path_wrapper(node, BindingAccess::Type, stack);
        } else if kind == SyntaxKind::BIN_EXPR {
            push_bin_expr(node, stack);
        } else if matches!(kind, SyntaxKind::FIELD_EXPR | SyntaxKind::METHOD_CALL_EXPR) {
            push_visit_skipping_name_ref(node.green, node.span.start, stack);
        } else if kind == SyntaxKind::RECORD_EXPR_FIELD {
            if syn::has_direct_colon(node.green) == Flag::Raised {
                push_visit_skipping_name_ref(node.green, node.span.start, stack);
            } else {
                push_visit_children(node.green, node.span.start, stack);
            }
        } else if kind == SyntaxKind::RECORD_EXPR {
            push_children_with(node.green, node.span.start, stack, |child, out| {
                if schemas::raw_kind(child.green.0.kind().0) == SyntaxKind::PATH {
                    out.push(Work::RecordPath {
                        path: child,
                        use_span: child.span,
                        access: BindingAccess::Read,
                    });
                } else {
                    out.push(Work::Visit(child));
                }
            });
        } else if matches!(
            kind,
            SyntaxKind::STRUCT
                | SyntaxKind::ENUM
                | SyntaxKind::TRAIT
                | SyntaxKind::IMPL
                | SyntaxKind::TYPE_ALIAS
        ) {
            let saved = self.enter_scope(node.span);
            stack.push(Work::ExitScopeTo(saved));
            push_children_with(node.green, node.span.start, stack, |child, out| {
                if schemas::raw_kind(child.green.0.kind().0) == SyntaxKind::GENERIC_PARAM_LIST {
                    out.push(Work::GenericParamList(child));
                } else {
                    out.push(Work::Visit(child));
                }
            });
        } else {
            push_visit_children(node.green, node.span.start, stack);
        }
    }
}
