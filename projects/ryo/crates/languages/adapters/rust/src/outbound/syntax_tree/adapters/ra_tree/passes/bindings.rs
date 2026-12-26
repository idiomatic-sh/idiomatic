//! Lazy pure-Rust intra-file lexical scope and binding resolution pass backed by
//! the shared `LexicalScopeServicePort`.

use super::super::constants::{SELF_SEGMENT, WILDCARD_IDENT};
use super::super::schemas;
use super::super::types::{FrameIdent, GreenView, RaBindingKind, RaBindings, SynthScopeSeq};
use super::binding_syntax::{
    self as syn, AssignMode, DirectName, FoundGreenSpan, FoundIdent, GreenSpan, HoistedItem,
    PathHead, UseRename,
};
use crate::domain::syntax::types::LexemeText;
use ra_ap_syntax::{NodeOrToken, SyntaxKind};
use ryo_language::walk::concepts::lexical_scope::interface::LexicalScopeServicePort;
use ryo_language::walk::concepts::lexical_scope::schema::{
    DeclOutcome, DeclPlacement, DeclSpec, LexicalScopeId, NamespaceId, RefSpec, SymbolResolution,
};
use ryo_language::walk::concepts::syntax_stream::schema::BindingAccess;
use ryo_language::{ByteSpan, Flag, NameText, Offset};
use std::collections::{HashMap, HashSet};

/// Single lexical namespace for Rust intra-file bindings.
const RUST_NAMESPACE: NamespaceId = NamespaceId(0);

/// Pure Rust intra-file lexical scope walker feeding the shared `LexicalScopeServicePort`.
struct BindingWalker<S> {
    /// Shared arena-backed lexical scope service.
    scope: S,
    /// O(1) lookup from declaration anchor span to exact target `SyntaxKind`.
    anchor_kinds: HashMap<ByteSpan, SyntaxKind>,
    /// Spans already bound to a scope frame (prevents collisions on same-span wrappers/root).
    scope_spans: HashSet<ByteSpan>,
    /// Counter for unique synthetic scope spans when two scope nodes share one byte span.
    synth_scope: SynthScopeSeq,
    /// Parallel stack of names bound directly in each active scope frame.
    frame_names: Vec<HashSet<FrameIdent>>,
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
    let mut scope_spans = HashSet::new();
    scope_spans.extend([root_span]);
    let mut walker = BindingWalker {
        scope,
        anchor_kinds: HashMap::new(),
        scope_spans,
        synth_scope: SynthScopeSeq(0_u32),
        frame_names: vec![HashSet::new()],
    };
    walker.hoist_container(root, bom);
    walker.visit_children(root, bom);
    RaBindings {
        scope: walker.scope,
        anchor_kinds: walker.anchor_kinds,
    }
}

impl<S> BindingWalker<S>
where
    S: LexicalScopeServicePort,
{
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
        self.frame_names.push(HashSet::new());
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

    /// Recursively flatten one `USE_TREE` and declare each imported local binding.
    fn hoist_use_tree(&mut self, tree: GreenSpan<'_>, parent_last: FoundIdent<'_>) {
        let mut rename = UseRename::None;
        let mut last_seg = parent_last;
        let mut last_span = tree.span;
        let mut is_star = Flag::Lowered;
        let mut list_node = FoundGreenSpan::Absent;

        for tok in tree.green.0.children() {
            if let NodeOrToken::Token(leaf) = tok
                && schemas::raw_kind(leaf.kind().0) == SyntaxKind::STAR
            {
                is_star = Flag::Raised;
            }
        }
        for child in syn::child_nodes(tree.green, tree.span.start) {
            let kind = schemas::raw_kind(child.green.0.kind().0);
            if kind == SyntaxKind::PATH {
                let mut segs = Vec::new();
                let mut leading_colon2 = Flag::Lowered;
                syn::collect_path_segments(
                    child.green,
                    child.span.start,
                    &mut segs,
                    &mut leading_colon2,
                );
                if let Some(&seg) = segs.last() {
                    if seg.name.0 != SELF_SEGMENT {
                        last_seg = FoundIdent::Text(seg.name);
                    }
                    last_span = seg.span;
                }
            } else if kind == SyntaxKind::RENAME {
                rename = syn::parse_use_rename(child.green, child.span.start);
            } else if kind == SyntaxKind::USE_TREE_LIST {
                list_node = FoundGreenSpan::Present(child);
            } else {
                // Other USE_TREE children introduce no bindings.
            }
        }

        if let FoundGreenSpan::Present(list) = list_node {
            for sub in syn::child_nodes(list.green, list.span.start) {
                if schemas::raw_kind(sub.green.0.kind().0) == SyntaxKind::USE_TREE {
                    self.hoist_use_tree(sub, last_seg);
                }
            }
            return;
        }
        if is_star == Flag::Raised {
            return;
        }
        match rename {
            UseRename::Discard => {}
            UseRename::Alias { name, span } => {
                self.declare(
                    span,
                    tree.span,
                    SyntaxKind::USE_TREE,
                    name,
                    RaBindingKind::Import,
                );
            }
            UseRename::None => {
                if let FoundIdent::Text(name) = last_seg {
                    self.declare(
                        last_span,
                        tree.span,
                        SyntaxKind::USE_TREE,
                        name,
                        RaBindingKind::Import,
                    );
                }
            }
        }
    }

    /// Recursively bind all `IDENT_PAT` identifiers inside `pat`.
    fn bind_pat(&mut self, pat: GreenSpan<'_>, bind_kind: RaBindingKind) {
        let kind = schemas::raw_kind(pat.green.0.kind().0);
        if kind == SyntaxKind::IDENT_PAT {
            if let DirectName::Present { name, .. } =
                syn::direct_name_info(pat.green, pat.span.start)
            {
                self.declare(pat.span, pat.span, SyntaxKind::IDENT_PAT, name, bind_kind);
            }
            for child in syn::child_nodes(pat.green, pat.span.start) {
                if syn::is_pat_kind(schemas::raw_kind(child.green.0.kind().0)) == Flag::Raised {
                    self.bind_pat(child, bind_kind);
                }
            }
            return;
        }
        if kind == SyntaxKind::PATH_PAT {
            self.visit(pat);
            return;
        }
        for child in syn::child_nodes(pat.green, pat.span.start) {
            let sub_kind = schemas::raw_kind(child.green.0.kind().0);
            if syn::is_binding_pat_kind(sub_kind) == Flag::Raised
                || sub_kind == SyntaxKind::PATH_PAT
            {
                self.bind_pat(child, bind_kind);
            } else if sub_kind == SyntaxKind::PATH {
                self.record_path_node(child, BindingAccess::Read);
            } else {
                // Literals, wildcards, and field labels introduce no bindings.
            }
        }
    }

    /// Visit all direct child productions of `parent` starting at byte `start`.
    fn visit_children(&mut self, parent: GreenView<'_>, start: Offset) {
        for child in syn::child_nodes(parent, start) {
            self.visit(child);
        }
    }

    /// Visit a `FN` or `CLOSURE_EXPR` with its parameter/generic scope.
    fn visit_callable(&mut self, node: GreenSpan<'_>) {
        let saved = self.enter_scope(node.span);
        for child in syn::child_nodes(node.green, node.span.start) {
            let kind = schemas::raw_kind(child.green.0.kind().0);
            if kind == SyntaxKind::GENERIC_PARAM_LIST {
                self.visit_generic_params(child.green, child.span.start);
            } else if kind == SyntaxKind::PARAM_LIST {
                self.visit_param_list(child.green, child.span.start);
            } else {
                self.visit(child);
            }
        }
        self.exit_scope_to(saved);
    }

    /// Declare type and const parameters in a `GENERIC_PARAM_LIST`.
    fn visit_generic_params(&mut self, list: GreenView<'_>, start: Offset) {
        for param in syn::child_nodes(list, start) {
            let kind = schemas::raw_kind(param.green.0.kind().0);
            if kind == SyntaxKind::TYPE_PARAM {
                if let DirectName::Present { name, span } =
                    syn::direct_name_info(param.green, param.span.start)
                {
                    self.declare(span, param.span, kind, name, RaBindingKind::Type);
                }
                self.visit_children(param.green, param.span.start);
            } else if kind == SyntaxKind::CONST_PARAM {
                if let DirectName::Present { name, span } =
                    syn::direct_name_info(param.green, param.span.start)
                {
                    self.declare(span, param.span, kind, name, RaBindingKind::Const);
                }
                self.visit_children(param.green, param.span.start);
            } else {
                self.visit(param);
            }
        }
    }

    /// Visit parameter types and bind `SELF_PARAM` and `PARAM` patterns in a `PARAM_LIST`.
    fn visit_param_list(&mut self, list: GreenView<'_>, start: Offset) {
        for param in syn::child_nodes(list, start) {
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
                let mut pat_node = FoundGreenSpan::Absent;
                for child in syn::child_nodes(param.green, param.span.start) {
                    if syn::is_pat_kind(schemas::raw_kind(child.green.0.kind().0)) == Flag::Raised
                        && matches!(pat_node, FoundGreenSpan::Absent)
                    {
                        pat_node = FoundGreenSpan::Present(child);
                    } else {
                        self.visit(child);
                    }
                }
                if let FoundGreenSpan::Present(pat) = pat_node {
                    self.bind_pat(pat, RaBindingKind::Parameter);
                }
            } else {
                self.visit(param);
            }
        }
    }

    /// Visit a `LET_STMT` or `LET_EXPR`: evaluate initializer/else before binding the pattern.
    fn visit_let(&mut self, node: GreenSpan<'_>, allow_same_block_shadow: Flag) {
        let mut pat_node = FoundGreenSpan::Absent;
        for child in syn::child_nodes(node.green, node.span.start) {
            if syn::is_pat_kind(schemas::raw_kind(child.green.0.kind().0)) == Flag::Raised
                && matches!(pat_node, FoundGreenSpan::Absent)
            {
                pat_node = FoundGreenSpan::Present(child);
            } else {
                self.visit(child);
            }
        }
        if let FoundGreenSpan::Present(pat) = pat_node {
            if allow_same_block_shadow == Flag::Raised
                && self.pat_shadows_current_frame(pat.green) == Flag::Raised
            {
                self.push_frame(node.span);
            }
            self.bind_pat(pat, RaBindingKind::Variable);
        }
    }

    /// Visit an `IF_EXPR`, keeping `if let` bindings scoped strictly to condition and then-branch.
    fn visit_if_expr(&mut self, node: GreenSpan<'_>) {
        let else_offset = syn::else_keyword_offset(node.green, node.span.start);
        let saved = self.enter_scope(node.span);
        let mut popped = Flag::Lowered;
        for child in syn::child_nodes(node.green, node.span.start) {
            if child.span.start >= else_offset && popped == Flag::Lowered {
                self.exit_scope_to(saved);
                popped = Flag::Raised;
            }
            self.visit(child);
        }
        if popped == Flag::Lowered {
            self.exit_scope_to(saved);
        }
    }

    /// Visit a `FOR_EXPR`, evaluating its iterable in outer scope before binding the loop pattern.
    fn visit_for_expr(&mut self, node: GreenSpan<'_>) {
        let mut pat_node = FoundGreenSpan::Absent;
        let mut body_node = FoundGreenSpan::Absent;
        for child in syn::child_nodes(node.green, node.span.start) {
            let kind = schemas::raw_kind(child.green.0.kind().0);
            if syn::is_pat_kind(kind) == Flag::Raised && matches!(pat_node, FoundGreenSpan::Absent)
            {
                pat_node = FoundGreenSpan::Present(child);
            } else if kind == SyntaxKind::BLOCK_EXPR {
                body_node = FoundGreenSpan::Present(child);
            } else {
                self.visit(child);
            }
        }
        let saved = self.enter_scope(node.span);
        if let FoundGreenSpan::Present(pat) = pat_node {
            self.bind_pat(pat, RaBindingKind::Variable);
        }
        if let FoundGreenSpan::Present(body) = body_node {
            self.visit(body);
        }
        self.exit_scope_to(saved);
    }

    /// Visit a `MATCH_ARM` inside its own pattern-binding scope frame.
    fn visit_match_arm(&mut self, node: GreenSpan<'_>) {
        let saved = self.enter_scope(node.span);
        for child in syn::child_nodes(node.green, node.span.start) {
            if syn::is_pat_kind(schemas::raw_kind(child.green.0.kind().0)) == Flag::Raised {
                self.bind_pat(child, RaBindingKind::Variable);
            } else {
                self.visit(child);
            }
        }
        self.exit_scope_to(saved);
    }

    /// Visit an assignment target expression (`x = 1`, `(a, b) = (1, 2)`, `a[i] = 1`).
    fn visit_assign_target(&mut self, target: GreenSpan<'_>, access: BindingAccess) {
        let kind = schemas::raw_kind(target.green.0.kind().0);
        if kind == SyntaxKind::PATH_EXPR {
            self.visit_path_wrapper(target, access);
        } else if matches!(kind, SyntaxKind::PAREN_EXPR | SyntaxKind::TUPLE_EXPR) {
            for child in syn::child_nodes(target.green, target.span.start) {
                self.visit_assign_target(child, access);
            }
        } else {
            self.visit(target);
        }
    }

    /// Record a lexical reference for a `PATH_EXPR` or `PATH_TYPE` wrapper and visit generic args.
    fn visit_path_wrapper(&mut self, wrapper: GreenSpan<'_>, access: BindingAccess) {
        for child in syn::child_nodes(wrapper.green, wrapper.span.start) {
            if schemas::raw_kind(child.green.0.kind().0) == SyntaxKind::PATH {
                match syn::path_head(child.green, child.span.start) {
                    PathHead::Single { name } => self.record_use(name, wrapper.span, access),
                    PathHead::QualifiedHead { name, span } => {
                        self.record_use(name, span, BindingAccess::Read);
                    }
                    PathHead::NonLexical => {}
                }
                self.visit_path_generic_args(child.green, child.span.start);
            } else {
                self.visit(child);
            }
        }
    }

    /// Record a bare `PATH` node (e.g. inside `RECORD_EXPR` or `RECORD_PAT`) and visit generic args.
    fn record_path_node(&mut self, path: GreenSpan<'_>, access: BindingAccess) {
        match syn::path_head(path.green, path.span.start) {
            PathHead::Single { name } => self.record_use(name, path.span, access),
            PathHead::QualifiedHead { name, span: head } => {
                self.record_use(name, head, BindingAccess::Read);
            }
            PathHead::NonLexical => {}
        }
        self.visit_path_generic_args(path.green, path.span.start);
    }

    /// Visit any `GENERIC_ARG_LIST` descendants inside a `PATH`.
    fn visit_path_generic_args(&mut self, path: GreenView<'_>, start: Offset) {
        for child in syn::child_nodes(path, start) {
            let kind = schemas::raw_kind(child.green.0.kind().0);
            if kind == SyntaxKind::PATH {
                self.visit_path_generic_args(child.green, child.span.start);
            } else if kind == SyntaxKind::PATH_SEGMENT {
                for arg in syn::child_nodes(child.green, child.span.start) {
                    if schemas::raw_kind(arg.green.0.kind().0) == SyntaxKind::GENERIC_ARG_LIST {
                        self.visit(arg);
                    }
                }
            } else {
                // Other PATH children carry no generic argument expressions/types.
            }
        }
    }

    /// Recursively visit a Rust syntax node, populating scopes, bindings, and references.
    fn visit(&mut self, node: GreenSpan<'_>) {
        let kind = schemas::raw_kind(node.green.0.kind().0);
        if matches!(kind, SyntaxKind::USE | SyntaxKind::ATTR) {
            return;
        }
        if matches!(kind, SyntaxKind::STMT_LIST | SyntaxKind::ITEM_LIST) {
            let saved = self.enter_scope(node.span);
            self.hoist_container(node.green, node.span.start);
            self.visit_children(node.green, node.span.start);
            self.exit_scope_to(saved);
            return;
        }
        if matches!(kind, SyntaxKind::FN | SyntaxKind::CLOSURE_EXPR) {
            self.visit_callable(node);
            return;
        }
        if kind == SyntaxKind::LET_STMT {
            self.visit_let(node, Flag::Raised);
            return;
        }
        if kind == SyntaxKind::LET_EXPR {
            self.visit_let(node, Flag::Lowered);
            return;
        }
        if kind == SyntaxKind::IF_EXPR {
            self.visit_if_expr(node);
            return;
        }
        if kind == SyntaxKind::WHILE_EXPR {
            let saved = self.enter_scope(node.span);
            self.visit_children(node.green, node.span.start);
            self.exit_scope_to(saved);
            return;
        }
        if kind == SyntaxKind::FOR_EXPR {
            self.visit_for_expr(node);
            return;
        }
        if kind == SyntaxKind::MATCH_ARM {
            self.visit_match_arm(node);
            return;
        }
        if syn::has_same_span_child(node.green, node.span) == Flag::Lowered
            && !self.scope_spans.contains(&node.span)
        {
            self.scope.record_node_scope(node.span);
        }
        self.visit_expr_or_item(node, kind);
    }

    /// Visit non-control-flow expressions, field/record accesses, and generic item declarations.
    fn visit_expr_or_item(&mut self, node: GreenSpan<'_>, kind: SyntaxKind) {
        if kind == SyntaxKind::PATH_EXPR {
            self.visit_path_wrapper(node, BindingAccess::Read);
        } else if kind == SyntaxKind::PATH_TYPE {
            self.visit_path_wrapper(node, BindingAccess::Type);
        } else if kind == SyntaxKind::BIN_EXPR {
            self.visit_bin_expr(node);
        } else if matches!(kind, SyntaxKind::FIELD_EXPR | SyntaxKind::METHOD_CALL_EXPR) {
            self.visit_skipping_name_ref(node.green, node.span.start);
        } else if kind == SyntaxKind::RECORD_EXPR_FIELD {
            if syn::has_direct_colon(node.green) == Flag::Raised {
                self.visit_skipping_name_ref(node.green, node.span.start);
            } else {
                self.visit_children(node.green, node.span.start);
            }
        } else if kind == SyntaxKind::RECORD_EXPR {
            for child in syn::child_nodes(node.green, node.span.start) {
                if schemas::raw_kind(child.green.0.kind().0) == SyntaxKind::PATH {
                    self.record_path_node(child, BindingAccess::Read);
                } else {
                    self.visit(child);
                }
            }
        } else if matches!(
            kind,
            SyntaxKind::STRUCT
                | SyntaxKind::ENUM
                | SyntaxKind::TRAIT
                | SyntaxKind::IMPL
                | SyntaxKind::TYPE_ALIAS
        ) {
            let saved = self.enter_scope(node.span);
            for child in syn::child_nodes(node.green, node.span.start) {
                if schemas::raw_kind(child.green.0.kind().0) == SyntaxKind::GENERIC_PARAM_LIST {
                    self.visit_generic_params(child.green, child.span.start);
                } else {
                    self.visit(child);
                }
            }
            self.exit_scope_to(saved);
        } else {
            self.visit_children(node.green, node.span.start);
        }
    }

    /// Visit direct children of `node` while skipping direct `NAME_REF` field/method labels.
    fn visit_skipping_name_ref(&mut self, node: GreenView<'_>, start: Offset) {
        for child in syn::child_nodes(node, start) {
            if schemas::raw_kind(child.green.0.kind().0) != SyntaxKind::NAME_REF {
                self.visit(child);
            }
        }
    }

    /// Visit a `BIN_EXPR`, distinguishing plain/compound assignments from ordinary reads.
    fn visit_bin_expr(&mut self, node: GreenSpan<'_>) {
        let mode = syn::bin_assign_mode(node.green);
        if matches!(mode, AssignMode::ReadOnly) {
            self.visit_children(node.green, node.span.start);
            return;
        }
        let access = match mode {
            AssignMode::Write => BindingAccess::Write,
            AssignMode::ReadWrite => BindingAccess::ReadWrite,
            AssignMode::ReadOnly => BindingAccess::Read,
        };
        let mut lhs = FoundGreenSpan::Absent;
        for child in syn::child_nodes(node.green, node.span.start) {
            if matches!(lhs, FoundGreenSpan::Absent) {
                lhs = FoundGreenSpan::Present(child);
            } else {
                self.visit(child);
            }
        }
        if let FoundGreenSpan::Present(target) = lhs {
            self.visit_assign_target(target, access);
        }
    }
}
