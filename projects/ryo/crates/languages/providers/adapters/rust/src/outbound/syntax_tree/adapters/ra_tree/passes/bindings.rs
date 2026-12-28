//! Lazy pure-Rust intra-file lexical scope and binding resolution pass backed by
//! the shared `LexicalScopeServicePort`.

mod work;

use self::work::{
    PathArgParent, Work, green_child_nodes, push_assign_target, push_bin_expr, push_children_with,
    push_for_expr, push_non_pat_then, push_path_generic_args, push_path_wrapper, push_use_trees,
    push_visit_children, push_visit_skipping_name_ref, reverse_from,
};
use super::super::constants::{SELF_SEGMENT, WILDCARD_IDENT};
use super::super::schemas;
use super::super::types::{
    FrameIdent, GreenView, RaBindingIndex, RaBindingKind, RaBindings, RaNode, SynthScopeSeq,
};
use super::binding_syntax::{
    self as syn, DirectName, FoundGreenSpan, FoundIdent, GreenSpan, HoistedItem, PathHead, PathSeg,
    UseRename,
};
use super::traversal;
use crate::domain::syntax::types::LexemeText;
use ra_ap_syntax::SyntaxKind;
use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};
use ryo_language::walk::concepts::lexical_scope::interface::LexicalScopeServicePort;
use ryo_language::walk::concepts::lexical_scope::schema::{
    AnchorSpan, DeclOutcome, DeclPlacement, DeclSpec, LexicalScopeId, NamespaceId, RefSpec,
    SemanticAnchorQuery, SymbolResolution,
};
use ryo_language::walk::concepts::syntax_stream::schema::{
    BindingAccess, BindingState, SyntaxValue,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    BindingNodeFilter, NodeLookup, SemanticEdge, SemanticSummaryMask,
};
use ryo_language::{ByteSpan, Flag, NameText, Offset, SyntaxProperty};

/// Single lexical namespace for Rust intra-file bindings.
const RUST_NAMESPACE: NamespaceId = NamespaceId(0);

/// Pure Rust intra-file lexical scope walker feeding the shared `LexicalScopeServicePort`.
struct BindingWalker<'ast, S> {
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
    /// Reusable scratch buffer for `USE_TREE` path segments.
    use_segs: Vec<PathSeg<'ast>>,
    /// Every declaration or reference byte span recorded into `scope`.
    recorded_spans: Vec<ByteSpan>,
}

/// Raw lexical scope tables collected before building the per-filter [`RaBindingIndex`].
pub(in super::super) struct CollectedBindings<S> {
    /// Populated arena-indexed lexical scope service.
    pub scope: S,
    /// O(1) lookup from declaration anchor `ByteSpan` to its exact target `SyntaxKind`.
    pub anchor_kinds: FxHashMap<ByteSpan, SyntaxKind>,
    /// Sorted, deduplicated byte spans that received a binding declaration or reference.
    pub recorded_spans: Vec<ByteSpan>,
}

/// Collect pure-Rust intra-file lexical scopes, bindings, and declaration anchor kinds lazily.
pub(in super::super) fn collect_bindings<S>(
    scope: S,
    root: GreenView<'_>,
    bom: Offset,
) -> CollectedBindings<S>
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
        use_segs: Vec::with_capacity(8_usize),
        recorded_spans: Vec::with_capacity(32_usize),
    };
    let mut stack = Vec::with_capacity(64_usize);
    push_visit_children(root, bom, &mut stack);
    stack.push(Work::HoistContainer {
        green: root,
        start: bom,
    });
    while let Some(work) = stack.pop() {
        match work {
            Work::Visit(node) => walker.step_visit(node, &mut stack),
            Work::HoistContainer { green, start } => {
                walker.step_hoist_container(green, start, &mut stack);
            }
            Work::HoistUse(use_node) => push_use_trees(use_node, &mut stack),
            Work::HoistUseTree { tree, inherited } => {
                walker.step_hoist_use_tree(tree, inherited, &mut stack);
            }
            Work::BindPat { pat, bind_kind } => walker.step_bind_pat(pat, bind_kind, &mut stack),
            Work::FinishLetStmt { stmt_span, pat } => {
                if walker.pat_shadows_current_frame(pat.green) == Flag::Raised {
                    let saved = walker.enter_scope(stmt_span);
                    debug_assert!(
                        walker.scope.current_scope() != saved,
                        "shadow frame must push new scope"
                    );
                }
                stack.push(Work::BindPat {
                    pat,
                    bind_kind: RaBindingKind::Variable,
                });
            }
            Work::GenericParamList(list) => {
                push_children_with(list.green, list.span.start, &mut stack, |child, out| {
                    out.push(Work::GenericParam(child));
                });
            }
            Work::GenericParam(param) => walker.step_generic_param(param, &mut stack),
            Work::ParamList(list) => {
                push_children_with(list.green, list.span.start, &mut stack, |child, out| {
                    out.push(Work::Param(child));
                });
            }
            Work::Param(param) => walker.step_param(param, &mut stack),
            Work::AssignTarget { target, access } => {
                push_assign_target(target, access, &mut stack);
            }
            Work::RecordPath {
                path,
                use_span,
                access,
            } => walker.step_record_path(path, use_span, access, &mut stack),
            Work::PathGenericArgs { node, parent } => {
                push_path_generic_args(node.green, node.span.start, parent, &mut stack);
            }
            Work::EnterForScope { span, pat, body } => {
                walker.step_enter_for_scope(span, pat, body, &mut stack);
            }
            Work::ExitScopeTo(saved) => {
                if walker.scope.current_scope() != saved {
                    let prev = walker.scope.current_scope();
                    let restored = walker.scope.pop_scope();
                    debug_assert!(
                        restored != prev || prev.0 == 0_usize,
                        "popped frame must restore parent"
                    );
                    drop(walker.frame_names.pop());
                    stack.push(Work::ExitScopeTo(saved));
                }
            }
        }
    }
    let mut recorded_spans = walker.recorded_spans;
    recorded_spans.sort_unstable_by_key(|span| (span.start, span.end));
    recorded_spans.dedup();
    CollectedBindings {
        scope: walker.scope,
        anchor_kinds: walker.anchor_kinds,
        recorded_spans,
    }
}

/// Build the per-filter [`RaBindingIndex`] and sound [`SemanticSummaryMask`] by pruned preorder walk.
pub(in super::super) fn build_binding_index<'ast, S>(
    collected: CollectedBindings<S>,
    root_node: RaNode<'ast>,
    bom: Offset,
    mut push_children: impl FnMut(RaNode<'ast>, &mut Vec<RaNode<'ast>>),
    mut locate_anchor: impl FnMut(ByteSpan, SyntaxKind) -> NodeLookup<RaNode<'ast>>,
) -> RaBindings<'ast, S>
where
    S: LexicalScopeServicePort,
{
    let CollectedBindings {
        scope,
        anchor_kinds,
        recorded_spans,
    } = collected;
    let mut index = RaBindingIndex {
        summary: SemanticSummaryMask::EMPTY,
        all_bindings: Vec::new(),
        zero_read: Vec::new(),
        single_read: Vec::new(),
        unbound: Vec::new(),
        alt_decl: Vec::new(),
        shadowed: Vec::new(),
        write_without_read: Vec::new(),
    };
    if recorded_spans.is_empty() {
        return RaBindings {
            scope,
            anchor_kinds,
            index,
        };
    }
    let mut stack = Vec::with_capacity(64_usize);
    let mut children = Vec::with_capacity(16_usize);
    stack.push(root_node);
    while let Some(node) = stack.pop() {
        let span = traversal::node_span(node, bom);
        let first = recorded_spans.partition_point(|cand| cand.start < span.start);
        if recorded_spans
            .get(first)
            .is_none_or(|cand| cand.start >= span.end)
        {
            continue;
        }
        if recorded_spans
            .binary_search_by_key(&(span.start, span.end), |cand| (cand.start, cand.end))
            .is_ok()
            && scope.query(span, SyntaxProperty::BindingAccess) != SyntaxValue::Absent
        {
            classify_binding_node(
                &scope,
                &anchor_kinds,
                node,
                span,
                &mut locate_anchor,
                &mut index,
            );
        }
        children.clear();
        push_children(node, &mut children);
        for child in children.iter().rev().copied() {
            stack.push(child);
        }
    }
    RaBindings {
        scope,
        anchor_kinds,
        index,
    }
}

/// Classify one binding/reference AST node into every matching [`RaBindingIndex`] bucket.
fn classify_binding_node<'ast, S>(
    scope: &S,
    anchor_kinds: &FxHashMap<ByteSpan, SyntaxKind>,
    node: RaNode<'ast>,
    span: ByteSpan,
    locate_anchor: &mut impl FnMut(ByteSpan, SyntaxKind) -> NodeLookup<RaNode<'ast>>,
    index: &mut RaBindingIndex<'ast>,
) where
    S: LexicalScopeServicePort,
{
    index.all_bindings.push(node);
    match scope.query(span, SyntaxProperty::BindingReads) {
        SyntaxValue::Number(reads) => {
            let count = i64::from(reads);
            if count == 0_i64 {
                index.zero_read.push(node);
                index.summary = index
                    .summary
                    .with(SemanticSummaryMask::HAS_ZERO_READ_BINDING)
                    .with(SemanticSummaryMask::HAS_ZERO_VALUE_READ_BINDING);
                if let SyntaxValue::Number(writes) =
                    scope.query(span, SyntaxProperty::BindingWrites)
                    && i64::from(writes) > 0_i64
                {
                    index.write_without_read.push(node);
                    index.summary = index
                        .summary
                        .with(SemanticSummaryMask::HAS_WRITE_WITHOUT_READ);
                }
            } else if count == 1_i64 {
                index.single_read.push(node);
                index.summary = index
                    .summary
                    .with(SemanticSummaryMask::HAS_SINGLE_READ_BINDING);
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
    match scope.query(span, SyntaxProperty::BindingState) {
        SyntaxValue::BindingState(BindingState::Unbound) => {
            index.unbound.push(node);
            index.summary = index.summary.with(SemanticSummaryMask::HAS_UNBOUND_NAME);
        }
        SyntaxValue::BindingState(BindingState::AlternativeDeclarations) => {
            index.alt_decl.push(node);
            index.summary = index
                .summary
                .with(SemanticSummaryMask::HAS_ALT_DECL_BINDING);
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
    if let AnchorSpan::Found(target_span) = scope.semantic_anchor(SemanticAnchorQuery {
        span,
        edge: SemanticEdge::Shadowed,
    }) && let Some(&target_kind) = anchor_kinds.get(&target_span)
        && matches!(
            locate_anchor(target_span, target_kind),
            NodeLookup::Found(_)
        )
    {
        index.shadowed.push(node);
        index.summary = index
            .summary
            .with(SemanticSummaryMask::HAS_SHADOWED_BINDING);
    }
}

/// Append indexed binding nodes matching `filter` in deterministic preorder order in `O(matching)` time.
#[inline]
pub(in super::super) fn binding_nodes<'ast, S>(
    bindings: &RaBindings<'ast, S>,
    filter: BindingNodeFilter,
    out: &mut Vec<RaNode<'ast>>,
) {
    out.clear();
    let slice = match filter {
        BindingNodeFilter::ZeroRead | BindingNodeFilter::ZeroValueRead => &bindings.index.zero_read,
        BindingNodeFilter::SingleRead => &bindings.index.single_read,
        BindingNodeFilter::Unbound => &bindings.index.unbound,
        BindingNodeFilter::AlternativeDeclarations => &bindings.index.alt_decl,
        BindingNodeFilter::Shadowed => &bindings.index.shadowed,
        BindingNodeFilter::WriteWithoutRead => &bindings.index.write_without_read,
        BindingNodeFilter::AllBindings => &bindings.index.all_bindings,
    };
    out.extend_from_slice(slice);
}

impl<'ast, S> BindingWalker<'ast, S>
where
    S: LexicalScopeServicePort,
{
    /// Push a lexical scope frame and return the enclosing scope id to restore later.
    fn enter_scope(&mut self, raw_span: ByteSpan) -> LexicalScopeId {
        let saved = self.scope.current_scope();
        let scope_span = if self.scope_spans.insert(raw_span) {
            raw_span
        } else {
            self.synth_scope = SynthScopeSeq(self.synth_scope.0.saturating_add(1_u32));
            ByteSpan {
                start: Offset::from(u32::MAX.saturating_sub(self.synth_scope.0)),
                end: Offset::from(u32::MAX),
            }
        };
        let pushed = self.scope.push_scope(scope_span);
        debug_assert!(pushed != saved, "pushed scope must differ from parent");
        self.frame_names.push(FxHashSet::with_hasher(FxBuildHasher));
        saved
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
                self.recorded_spans.push(decl_span);
            }
            DeclOutcome::Redeclared(_) => {
                self.recorded_spans.push(decl_span);
            }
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
                self.recorded_spans.push(span);
            }
        }
    }

    /// Hoist direct item declarations and enqueue `USE_TREE` imports in a file, module, or block.
    fn step_hoist_container(
        &mut self,
        container: GreenView<'ast>,
        start: Offset,
        stack: &mut Vec<Work<'ast>>,
    ) {
        let base = stack.len();
        for child in green_child_nodes(container, start) {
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
        reverse_from(stack, base);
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
            let base = stack.len();
            for child in green_child_nodes(list.green, list.span.start) {
                if schemas::raw_kind(child.green.0.kind().0) == SyntaxKind::USE_TREE {
                    stack.push(Work::HoistUseTree {
                        tree: child,
                        inherited: info.last_seg,
                    });
                }
            }
            reverse_from(stack, base);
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
        push_visit_children(param.green, param.span.start, stack);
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
            push_non_pat_then(param, stack, |pat| Work::BindPat {
                pat,
                bind_kind: RaBindingKind::Parameter,
            });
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
        push_path_generic_args(path.green, path.span.start, PathArgParent::Path, stack);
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
    fn push_if_children(node: GreenSpan<'ast>, saved: LexicalScopeId, stack: &mut Vec<Work<'ast>>) {
        let else_offset = syn::else_keyword_offset(node.green, node.span.start);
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

    /// Push expression-level reference/field/record visits onto `stack`.
    fn push_expr_visit(kind: SyntaxKind, node: GreenSpan<'ast>, stack: &mut Vec<Work<'ast>>) {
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
        } else {
            push_visit_children(node.green, node.span.start, stack);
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
            push_visit_children(node.green, node.span.start, stack);
            stack.push(Work::HoistContainer {
                green: node.green,
                start: node.span.start,
            });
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
            let saved = self.enter_scope(node.span);
            Self::push_if_children(node, saved, stack);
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
            push_children_with(node.green, node.span.start, stack, |child, out| {
                if schemas::raw_kind(child.green.0.kind().0) == SyntaxKind::GENERIC_PARAM_LIST {
                    out.push(Work::GenericParamList(child));
                } else {
                    out.push(Work::Visit(child));
                }
            });
        } else {
            Self::push_expr_visit(kind, node, stack);
        }
    }
}
