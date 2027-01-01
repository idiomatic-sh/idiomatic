//! Lazy pure-Rust intra-file lexical scope and binding event collection pass.

use super::super::constants::{SELF_SEGMENT, WILDCARD_IDENT};
use super::super::schemas;
use super::super::types::{
    BindingNodeFacts, GreenView, RaBindingIndex, RaBindingKind, RaNode, RaStackMark, ScopeDepth,
    SynthScopeSeq,
};
use super::binding_syntax::{
    self as syn, DirectName, FoundGreenSpan, FoundIdent, GreenSpan, HoistedItem, PathHead, PathSeg,
    UseRename,
};
use super::bindings_work::{self as work, Work};
use crate::domain::syntax::types::LexemeText;
use ra_ap_syntax::SyntaxKind;
use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};
use ryo_language::walk::concepts::lexical_scope::schema::{
    AnchorSpan, DeclPlacement, DeclSpec, NamespaceId, RefSpec,
};
use ryo_language::walk::concepts::syntax_stream::schema::{
    BindingAccess, BindingState, SyntaxValue,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    BindingNodeFilter, SEMANTIC_SUMMARY_EMPTY, SEMANTIC_SUMMARY_HAS_ALT_DECL_BINDING,
    SEMANTIC_SUMMARY_HAS_SHADOWED_BINDING, SEMANTIC_SUMMARY_HAS_SINGLE_READ_BINDING,
    SEMANTIC_SUMMARY_HAS_UNBOUND_NAME, SEMANTIC_SUMMARY_HAS_WRITE_WITHOUT_READ,
    SEMANTIC_SUMMARY_HAS_ZERO_READ_BINDING, SEMANTIC_SUMMARY_HAS_ZERO_VALUE_READ_BINDING,
};
use ryo_language::{ByteSpan, Flag, NameText, Offset};

/// Single lexical namespace for Rust intra-file bindings.
const RUST_NAMESPACE: NamespaceId = NamespaceId(0);

/// Pure-data lexical scope event emitted by `collect_binding_events` for replay into a scope table.
pub(in super::super) enum BindingEvent<'ast> {
    /// Push a new lexical scope frame anchored at `scope_span`.
    PushScope(ByteSpan),
    /// Pop the active lexical scope frame.
    PopScope,
    /// Declare a symbol in the active lexical scope.
    Declare {
        /// Byte span of the declared identifier name.
        decl_span: ByteSpan,
        /// Byte span of the enclosing AST declaration node.
        node_span: ByteSpan,
        /// Exact `SyntaxKind` of the enclosing declaration anchor node.
        anchor_kind: SyntaxKind,
        /// Identifier spelling.
        name: LexemeText<'ast>,
        /// Lexical binding category.
        kind: RaBindingKind,
    },
    /// Record a symbol reference in the active lexical scope.
    RecordRef {
        /// Referenced identifier spelling.
        name: LexemeText<'ast>,
        /// Source byte span of the reference.
        span: ByteSpan,
        /// Read, write, read-write, or type access classification.
        access: BindingAccess,
    },
    /// Associate a non-scope AST node span with the active lexical scope.
    RecordNodeScope(ByteSpan),
}

/// Saved offset into [`BindingWalker::frame_undo`] for an open lexical scope frame.
#[derive(Clone, Copy)]
#[repr(transparent)]
struct FrameUndoMark(usize);

/// Prior scope depth restored when an inner Rust lexical frame exits.
#[derive(Clone, Copy)]
enum PrevFrameDepth {
    /// Identifier was not declared in any enclosing scope.
    Absent,
    /// Identifier was previously declared directly at this enclosing scope depth.
    Outer(ScopeDepth),
}

/// Undo entry restoring one identifier in [`BindingWalker::frame_depth`] on scope pop.
#[derive(Clone, Copy)]
struct FrameUndo<'ast> {
    /// Declared identifier spelling borrowed from the Rowan green tree.
    name: LexemeText<'ast>,
    /// Previous scope depth prior to the inner frame's declaration.
    prev: PrevFrameDepth,
}

/// Pure Rust intra-file lexical scope walker emitting flat [`BindingEvent`] streams.
struct BindingWalker<'ast> {
    /// Spans already bound to a scope frame (prevents collisions on same-span wrappers/root).
    scope_spans: FxHashSet<ByteSpan>,
    /// Counter for unique synthetic scope spans when two scope nodes share one byte span.
    synth_scope: SynthScopeSeq,
    /// Active innermost declaration depth for each currently-in-scope identifier (O(1) lookup).
    frame_depth: FxHashMap<LexemeText<'ast>, ScopeDepth>,
    /// Flat undo log restoring `frame_depth` on lexical scope pop.
    frame_undo: Vec<FrameUndo<'ast>>,
    /// Saved `frame_undo.len()` marks per active scope frame (`len()` is current scope depth).
    frame_marks: Vec<FrameUndoMark>,
    /// Reusable scratch buffer for `USE_TREE` path segments.
    use_segs: Vec<PathSeg<'ast>>,
    /// Emitted pure-data scope and binding events in exact traversal order.
    events: Vec<BindingEvent<'ast>>,
}

/// Collect pure-Rust intra-file lexical scope events lazily without touching any service port.
pub(in super::super) fn collect_binding_events(
    root: GreenView<'_>,
    bom: Offset,
) -> Vec<BindingEvent<'_>> {
    let root_span = ByteSpan {
        start: Offset::from(0_u32),
        end: Offset::from(u32::from(bom).saturating_add(u32::from(root.0.text_len()))),
    };
    let mut scope_spans = FxHashSet::with_hasher(FxBuildHasher);
    scope_spans.extend([root_span]);
    let mut walker = BindingWalker {
        scope_spans,
        synth_scope: SynthScopeSeq(0_u32),
        frame_depth: FxHashMap::with_hasher(FxBuildHasher),
        frame_undo: Vec::with_capacity(32_usize),
        frame_marks: vec![FrameUndoMark(0_usize)],
        use_segs: Vec::with_capacity(8_usize),
        events: Vec::with_capacity(64_usize),
    };
    let mut stack = Vec::with_capacity(64_usize);
    work::push_visit_children(root, bom, &mut stack);
    stack.push(Work::HoistContainer {
        green: root,
        start: bom,
    });
    while let Some(item) = stack.pop() {
        match item {
            Work::Visit(node) => walker.step_visit(node, &mut stack),
            Work::HoistContainer { green, start } => {
                walker.step_hoist_container(green, start, &mut stack);
            }
            Work::HoistUse(u) => work::push_use_trees(u, &mut stack),
            Work::HoistUseTree { tree, inherited } => {
                walker.step_hoist_use_tree(tree, inherited, &mut stack);
            }
            Work::BindPat { pat, bind_kind } => walker.step_bind_pat(pat, bind_kind, &mut stack),
            Work::FinishLetStmt { stmt_span, pat } => {
                if walker.pat_shadows_current_frame(pat.green) == Flag::Raised {
                    let saved = walker.enter_scope(stmt_span);
                    debug_assert!(walker.frame_marks.len() > saved.0);
                }
                stack.push(Work::BindPat {
                    pat,
                    bind_kind: RaBindingKind::Variable,
                });
            }
            Work::GenericParamList(l) => work::push_generic_params(l, &mut stack),
            Work::GenericParam(param) => walker.step_generic_param(param, &mut stack),
            Work::ParamList(l) => work::push_params(l, &mut stack),
            Work::Param(param) => walker.step_param(param, &mut stack),
            Work::AssignTarget { target, access } => {
                work::push_assign_target(target, access, &mut stack);
            }
            Work::RecordPath {
                path,
                use_span,
                access,
            } => {
                walker.step_record_path(path, use_span, access, &mut stack);
            }
            Work::PathGenericArgs(node) => {
                work::push_path_generic_args(node.green, node.span.start, &mut stack);
            }
            Work::SegmentGenericArgs(node) => {
                work::push_segment_generic_args(node.green, node.span.start, &mut stack);
            }
            Work::EnterForScope { span, pat, body } => {
                walker.step_enter_for_scope(span, pat, body, &mut stack);
            }
            Work::ExitScopeTo(saved) => {
                if walker.frame_marks.len() > saved.0 {
                    walker.events.push(BindingEvent::PopScope);
                    walker.pop_frame();
                    stack.push(Work::ExitScopeTo(saved));
                }
            }
        }
    }
    walker.events
}

/// Construct an empty [`RaBindingIndex`] with all buckets and summary flags cleared.
pub(in super::super) const fn empty_index<'ast>() -> RaBindingIndex<'ast> {
    RaBindingIndex {
        summary: SEMANTIC_SUMMARY_EMPTY,
        all_bindings: Vec::new(),
        zero_read: Vec::new(),
        single_read: Vec::new(),
        unbound: Vec::new(),
        alt_decl: Vec::new(),
        shadowed: Vec::new(),
        write_without_read: Vec::new(),
    }
}

/// Build a [`DeclSpec`] in the Rust lexical namespace for one declaration event.
#[inline]
pub(in super::super) const fn decl_spec<'a>(
    name: LexemeText<'a>,
    kind: RaBindingKind,
    decl_span: ByteSpan,
    node_span: ByteSpan,
) -> DeclSpec<'a> {
    DeclSpec {
        namespace: RUST_NAMESPACE,
        name: NameText(name.0),
        kind: syn::binding_kind_label(kind),
        decl_span,
        node_span,
        placement: DeclPlacement::CurrentScope,
    }
}

/// Build a [`RefSpec`] in the Rust lexical namespace for one reference event.
#[inline]
pub(in super::super) fn ref_spec<'a>(
    name: LexemeText<'a>,
    span: ByteSpan,
    access: BindingAccess,
) -> RefSpec<'a> {
    RefSpec {
        namespace: RUST_NAMESPACE,
        name: NameText(name.0),
        span,
        access,
        builtin: syn::builtin_status(name),
    }
}

/// Whether sorted `recorded` spans contain at least one span starting within `[span.start, span.end)`.
#[inline]
pub(in super::super) fn span_contains_recorded(recorded: &[ByteSpan], span: ByteSpan) -> Flag {
    let first = recorded.partition_point(|cand| cand.start < span.start);
    if recorded
        .get(first)
        .is_some_and(|cand| cand.start < span.end)
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Whether sorted `recorded` spans contain the exact `span`.
#[inline]
pub(in super::super) fn span_is_recorded(recorded: &[ByteSpan], span: ByteSpan) -> Flag {
    if recorded
        .binary_search_by_key(&(span.start, span.end), |cand| (cand.start, cand.end))
        .is_ok()
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Record one binding/reference AST node into every matching [`RaBindingIndex`] bucket.
pub(in super::super) fn record_binding_node<'ast>(
    index: &mut RaBindingIndex<'ast>,
    node: RaNode<'ast>,
    facts: BindingNodeFacts,
) {
    index.all_bindings.push(node);
    match facts.reads {
        SyntaxValue::Number(reads) => {
            let count = i64::from(reads);
            if count == 0_i64 {
                index.zero_read.push(node);
                index.summary = index.summary
                    | SEMANTIC_SUMMARY_HAS_ZERO_READ_BINDING
                    | SEMANTIC_SUMMARY_HAS_ZERO_VALUE_READ_BINDING;
                if let SyntaxValue::Number(writes) = facts.writes
                    && i64::from(writes) > 0_i64
                {
                    index.write_without_read.push(node);
                    index.summary = index.summary | SEMANTIC_SUMMARY_HAS_WRITE_WITHOUT_READ;
                }
            } else if count == 1_i64 {
                index.single_read.push(node);
                index.summary = index.summary | SEMANTIC_SUMMARY_HAS_SINGLE_READ_BINDING;
            } else {
                // Two or more reads.
            }
        }
        SyntaxValue::Absent
        | SyntaxValue::Text(_)
        | SyntaxValue::PatternStatus(_)
        | SyntaxValue::BindingState(_)
        | SyntaxValue::BindingAccess(_)
        | SyntaxValue::Expression(_)
        | SyntaxValue::FloatOrder { .. }
        | SyntaxValue::Items(_) => {}
    }
    match facts.state {
        SyntaxValue::BindingState(BindingState::Unbound) => {
            index.unbound.push(node);
            index.summary = index.summary | SEMANTIC_SUMMARY_HAS_UNBOUND_NAME;
        }
        SyntaxValue::BindingState(BindingState::AlternativeDeclarations) => {
            index.alt_decl.push(node);
            index.summary = index.summary | SEMANTIC_SUMMARY_HAS_ALT_DECL_BINDING;
        }
        SyntaxValue::Absent
        | SyntaxValue::Text(_)
        | SyntaxValue::Number(_)
        | SyntaxValue::PatternStatus(_)
        | SyntaxValue::BindingState(BindingState::UniqueDeclaration | BindingState::Builtin)
        | SyntaxValue::BindingAccess(_)
        | SyntaxValue::Expression(_)
        | SyntaxValue::FloatOrder { .. }
        | SyntaxValue::Items(_) => {}
    }
    if facts.is_shadowed == Flag::Raised {
        index.shadowed.push(node);
        index.summary = index.summary | SEMANTIC_SUMMARY_HAS_SHADOWED_BINDING;
    }
}

/// Append indexed binding nodes matching `filter` in deterministic preorder order in `O(matching)` time.
#[inline]
pub(in super::super) fn binding_nodes<'ast>(
    index: &RaBindingIndex<'ast>,
    filter: BindingNodeFilter,
    out: &mut Vec<RaNode<'ast>>,
) {
    out.clear();
    let slice = match filter {
        BindingNodeFilter::ZeroRead | BindingNodeFilter::ZeroValueRead => &index.zero_read,
        BindingNodeFilter::SingleRead => &index.single_read,
        BindingNodeFilter::Unbound => &index.unbound,
        BindingNodeFilter::AlternativeDeclarations => &index.alt_decl,
        BindingNodeFilter::Shadowed => &index.shadowed,
        BindingNodeFilter::WriteWithoutRead => &index.write_without_read,
        BindingNodeFilter::AllBindings => &index.all_bindings,
    };
    out.extend_from_slice(slice);
}

impl<'ast> BindingWalker<'ast> {
    /// Push a lexical scope frame and return the enclosing scope depth to restore later.
    fn enter_scope(&mut self, raw_span: ByteSpan) -> ScopeDepth {
        let saved = ScopeDepth(self.frame_marks.len());
        let scope_span = if self.scope_spans.insert(raw_span) {
            raw_span
        } else {
            self.synth_scope = SynthScopeSeq(self.synth_scope.0.saturating_add(1_u32));
            ByteSpan {
                start: Offset::from(u32::MAX.saturating_sub(self.synth_scope.0)),
                end: Offset::from(u32::MAX),
            }
        };
        self.events.push(BindingEvent::PushScope(scope_span));
        self.frame_marks.push(FrameUndoMark(self.frame_undo.len()));
        saved
    }

    /// Pop the innermost lexical scope frame and restore `frame_depth` via `frame_undo`.
    fn pop_frame(&mut self) {
        let Some(mark) = self.frame_marks.pop() else {
            return;
        };
        for undo in self.frame_undo.drain(mark.0..).rev() {
            match undo.prev {
                PrevFrameDepth::Absent => {
                    let removed = self.frame_depth.remove(&undo.name);
                    debug_assert!(removed.is_some(), "popped binding should exist");
                }
                PrevFrameDepth::Outer(prev_depth) => {
                    let prev = self.frame_depth.insert(undo.name, prev_depth);
                    debug_assert!(prev.is_some(), "restored binding should replace inner");
                }
            }
        }
    }

    /// Whether `pat` binds any identifier already declared directly in the active frame.
    fn pat_shadows_current_frame(&self, pat: GreenView<'_>) -> Flag {
        if self.frame_marks.is_empty() {
            Flag::Lowered
        } else {
            syn::pat_shadows_frame(pat, &self.frame_depth, ScopeDepth(self.frame_marks.len()))
        }
    }

    /// Record a symbol declaration in the active scope frame.
    fn declare(
        &mut self,
        decl_span: ByteSpan,
        node_span: ByteSpan,
        anchor_kind: SyntaxKind,
        name: LexemeText<'ast>,
        kind: RaBindingKind,
    ) {
        if name.0.is_empty() || name.0 == WILDCARD_IDENT {
            return;
        }
        if !self.frame_marks.is_empty() {
            let cur_depth = ScopeDepth(self.frame_marks.len());
            if self.frame_depth.get(&name).copied() != Some(cur_depth) {
                let prev = match self.frame_depth.insert(name, cur_depth) {
                    Some(outer) => PrevFrameDepth::Outer(outer),
                    None => PrevFrameDepth::Absent,
                };
                self.frame_undo.push(FrameUndo { name, prev });
            }
        }
        self.events.push(BindingEvent::Declare {
            decl_span,
            node_span,
            anchor_kind,
            name,
            kind,
        });
    }

    /// Record a reference occurrence at `span` with `access`.
    fn record_use(&mut self, name: LexemeText<'ast>, span: ByteSpan, access: BindingAccess) {
        if name.0.is_empty() || name.0 == WILDCARD_IDENT {
            return;
        }
        self.events
            .push(BindingEvent::RecordRef { name, span, access });
    }

    /// Hoist direct item declarations and enqueue `USE_TREE` imports in a file, module, or block.
    fn step_hoist_container(
        &mut self,
        container: GreenView<'ast>,
        start: Offset,
        stack: &mut Vec<Work<'ast>>,
    ) {
        let base = RaStackMark(stack.len());
        for child in work::green_child_nodes(container, start) {
            let kind = schemas::raw_kind(child.green.0.kind().0);
            if kind == SyntaxKind::USE {
                stack.push(Work::HoistUse(child));
            } else if let HoistedItem::Named(bind_kind) = syn::hoisted_item_kind(kind)
                && let DirectName::Present { name, span } =
                    syn::direct_name_info(child.green, child.span.start)
            {
                self.declare(span, child.span, kind, name, bind_kind);
            } else {
                // Other container children do not hoist bindings.
            }
        }
        work::reverse_from(stack, base);
    }

    /// Process one `USE_TREE` work item, declaring leaf imports or pushing nested list trees.
    fn step_hoist_use_tree(
        &mut self,
        tree: GreenSpan<'ast>,
        inherited: FoundIdent<'ast>,
        stack: &mut Vec<Work<'ast>>,
    ) {
        let info = syn::inspect_use_tree(tree, inherited, &mut self.use_segs);
        if let FoundGreenSpan::Present(list) = info.list_node {
            let base = RaStackMark(stack.len());
            for child in work::green_child_nodes(list.green, list.span.start) {
                if schemas::raw_kind(child.green.0.kind().0) == SyntaxKind::USE_TREE {
                    stack.push(Work::HoistUseTree {
                        tree: child,
                        inherited: info.last_seg,
                    });
                }
            }
            work::reverse_from(stack, base);
            return;
        }
        if info.is_star == Flag::Raised {
            return;
        }
        match info.rename {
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
                if let FoundIdent::Text(name) = info.last_seg {
                    self.declare(
                        info.last_span,
                        tree.span,
                        SyntaxKind::USE_TREE,
                        name,
                        RaBindingKind::Import,
                    );
                }
            }
        }
    }

    /// Bind one pattern node and schedule any child patterns or embedded path references.
    fn step_bind_pat(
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
        work::push_bind_pat_children(pat, kind, bind_kind, stack);
    }

    /// Process one direct child of a `GENERIC_PARAM_LIST`.
    fn step_generic_param(&mut self, param: GreenSpan<'ast>, stack: &mut Vec<Work<'ast>>) {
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
        work::push_visit_children(param.green, param.span.start, stack);
    }

    /// Process one direct child of a `PARAM_LIST`.
    fn step_param(&mut self, param: GreenSpan<'ast>, stack: &mut Vec<Work<'ast>>) {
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
            work::push_pat_owner(param, RaBindingKind::Parameter, stack);
        } else {
            stack.push(Work::Visit(param));
        }
    }

    /// Record a lexical path reference and schedule any generic arguments inside `path`.
    fn step_record_path(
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
        work::push_path_generic_args(path.green, path.span.start, stack);
    }

    /// Enter a `FOR_EXPR` scope after its iterable expression has been visited.
    fn step_enter_for_scope(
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

    /// Push `IF_EXPR` children onto `stack`, popping `saved` immediately before any `else` branch.
    fn push_if_children(node: GreenSpan<'ast>, saved: ScopeDepth, stack: &mut Vec<Work<'ast>>) {
        let else_offset = syn::else_keyword_offset(node.green, node.span.start);
        let base = RaStackMark(stack.len());
        let mut popped = Flag::Lowered;
        for child in work::green_child_nodes(node.green, node.span.start) {
            if child.span.start >= else_offset && popped == Flag::Lowered {
                stack.push(Work::ExitScopeTo(saved));
                popped = Flag::Raised;
            }
            stack.push(Work::Visit(child));
        }
        if popped == Flag::Lowered {
            stack.push(Work::ExitScopeTo(saved));
        }
        work::reverse_from(stack, base);
    }

    /// Push expression-level reference/field/record visits onto `stack`.
    fn push_expr_visit(kind: SyntaxKind, node: GreenSpan<'ast>, stack: &mut Vec<Work<'ast>>) {
        if kind == SyntaxKind::PATH_EXPR {
            work::push_path_wrapper(node, BindingAccess::Read, stack);
        } else if kind == SyntaxKind::PATH_TYPE {
            work::push_path_wrapper(node, BindingAccess::Type, stack);
        } else if kind == SyntaxKind::BIN_EXPR {
            work::push_bin_expr(node, stack);
        } else if matches!(kind, SyntaxKind::FIELD_EXPR | SyntaxKind::METHOD_CALL_EXPR) {
            work::push_visit_skipping_name_ref(node.green, node.span.start, stack);
        } else if kind == SyntaxKind::RECORD_EXPR_FIELD {
            if syn::has_direct_colon(node.green) == Flag::Raised {
                work::push_visit_skipping_name_ref(node.green, node.span.start, stack);
            } else {
                work::push_visit_children(node.green, node.span.start, stack);
            }
        } else if kind == SyntaxKind::RECORD_EXPR {
            work::push_record_expr_children(node, stack);
        } else {
            work::push_visit_children(node.green, node.span.start, stack);
        }
    }

    /// Visit one Rust syntax node, populating scopes, bindings, and references via `stack`.
    fn step_visit(&mut self, node: GreenSpan<'ast>, stack: &mut Vec<Work<'ast>>) {
        let kind = schemas::raw_kind(node.green.0.kind().0);
        if matches!(kind, SyntaxKind::USE | SyntaxKind::ATTR) {
            return;
        }
        if matches!(kind, SyntaxKind::STMT_LIST | SyntaxKind::ITEM_LIST) {
            let saved = self.enter_scope(node.span);
            stack.push(Work::ExitScopeTo(saved));
            work::push_visit_children(node.green, node.span.start, stack);
            stack.push(Work::HoistContainer {
                green: node.green,
                start: node.span.start,
            });
            return;
        }
        if matches!(kind, SyntaxKind::FN | SyntaxKind::CLOSURE_EXPR) {
            let saved = self.enter_scope(node.span);
            stack.push(Work::ExitScopeTo(saved));
            work::push_fn_children(node, stack);
            return;
        }
        if kind == SyntaxKind::LET_STMT {
            work::push_let_stmt(node, stack);
            return;
        }
        if kind == SyntaxKind::LET_EXPR {
            work::push_pat_owner(node, RaBindingKind::Variable, stack);
            return;
        }
        if kind == SyntaxKind::IF_EXPR {
            let saved = self.enter_scope(node.span);
            Self::push_if_children(node, saved, stack);
            return;
        }
        if kind == SyntaxKind::WHILE_EXPR {
            let saved = self.enter_scope(node.span);
            stack.push(Work::ExitScopeTo(saved));
            work::push_visit_children(node.green, node.span.start, stack);
            return;
        }
        if kind == SyntaxKind::FOR_EXPR {
            work::push_for_expr(node, stack);
            return;
        }
        if kind == SyntaxKind::MATCH_ARM {
            let saved = self.enter_scope(node.span);
            stack.push(Work::ExitScopeTo(saved));
            work::push_match_arm_children(node, stack);
            return;
        }
        if syn::has_same_span_child(node.green, node.span) == Flag::Lowered
            && !self.scope_spans.contains(&node.span)
        {
            self.events.push(BindingEvent::RecordNodeScope(node.span));
        }
        if matches!(
            kind,
            SyntaxKind::STRUCT
                | SyntaxKind::ENUM
                | SyntaxKind::TRAIT
                | SyntaxKind::IMPL
                | SyntaxKind::TYPE_ALIAS
        ) {
            let saved = self.enter_scope(node.span);
            stack.push(Work::ExitScopeTo(saved));
            work::push_generic_item_children(node, stack);
        } else {
            Self::push_expr_visit(kind, node, stack);
        }
    }
}

/// Extract sorted, deduplicated declaration and reference spans from collected `BindingEvent`s.
pub(in super::super) fn collect_recorded_spans(events: &[BindingEvent<'_>]) -> Vec<ByteSpan> {
    let mut recorded = Vec::with_capacity(32_usize);
    for event in events {
        match event {
            BindingEvent::Declare { decl_span, .. } => recorded.push(*decl_span),
            BindingEvent::RecordRef { span, .. } => recorded.push(*span),
            BindingEvent::PushScope(_)
            | BindingEvent::PopScope
            | BindingEvent::RecordNodeScope(_) => {}
        }
    }
    recorded.sort_unstable_by_key(|span| (span.start, span.end));
    recorded.dedup();
    recorded
}

/// Whether a resolved shadowed anchor span exists in `anchor_kinds`.
#[inline]
pub(in super::super) fn is_shadowed_anchor(
    anchor: AnchorSpan,
    anchor_kinds: &FxHashMap<ByteSpan, SyntaxKind>,
) -> Flag {
    if let AnchorSpan::Found(target_span) = anchor
        && anchor_kinds.contains_key(&target_span)
    {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}
