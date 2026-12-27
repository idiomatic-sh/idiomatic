//! Compact flat Go binding table queries, scoped active-symbol table, and O(depth) anchor lookup.

use super::super::constants::{
    ADDITIONAL_DECL, BINDING_EXTRA_DECLS_RETAIN_CAP, BINDING_OCCURRENCES_RETAIN_CAP,
    BINDING_SCOPES_RETAIN_CAP, BINDING_STACK_RETAIN_CAP, BINDING_SYMBOLS_RETAIN_CAP, PRIMARY_DECL,
};
use super::super::schemas;
use super::super::types::{
    BindingNodeAction, GoBindingKind, GoBindingsBuf, GoFlatNode, GoNode, GoOccurrence, GoSymbol,
    IdentSlice, NodeSlot, ShadowedSymbol,
};
use super::go_scope::{self, NodeKindLookup};
use core::num::NonZeroU32;
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::walk::concepts::lexical_scope::schema::BuiltinStatus;
use ryo_language::walk::concepts::syntax_stream::schema::{
    BindingAccess, BindingState, SyntaxItem, SyntaxItemKey, SyntaxValue,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    BindingNodeFilter, NodeLookup, SemanticEdge, SemanticSummaryMask,
};
use ryo_language::{Flag, SyntaxProperty};
use ryo_parser::NodeIndex;
use ryo_parser_go::{GoField, GoNodeKind};
use std::borrow::Cow;

/// Initial active-symbol map capacity during a Go binding pass.
const ACTIVE_MAP_INIT_CAP: usize = 32_usize;

/// Initial undo-log capacity during a Go binding pass.
const UNDO_LOG_INIT_CAP: usize = 32_usize;

/// Compact 12-byte iterative worklist action replacing recursive AST calls in [`super::bindings`].
#[derive(Clone, Copy)]
pub(super) enum VisitAction {
    /// Visit one AST node.
    Visit(GoNode),
    /// Enqueue all binding-relevant direct children of a container node in source order.
    VisitChildren(GoNode),
    /// Pop the active nested lexical scope.
    ExitScope,
    /// Declare parameter bindings from a `parameter_list` into the active callable scope.
    DeclareParamList {
        /// Parameter list node.
        list: GoNode,
        /// Binding category (`Receiver`, `Parameter`, or `Result`).
        kind: GoBindingKind,
    },
    /// Bind LHS targets of a `short_var_declaration` (`:=`) after its RHS has been visited.
    BindShortVarAnchor(GoNode),
    /// Visit LHS targets of an assignment statement after its RHS has been visited.
    AssignLhs {
        /// LHS expression list.
        lhs: GoNode,
        /// Access kind (`Write` for `=`, `ReadWrite` for compound assignment).
        access: BindingAccess,
    },
    /// Visit one assignment target expression (peeling parentheses iteratively on the worklist).
    AssignTarget {
        /// Target expression node.
        target: GoNode,
        /// Access kind (`Write` for `=`, `ReadWrite` for compound assignment).
        access: BindingAccess,
    },
    /// Process LHS targets of a `range_clause` or `receive_statement` after its RHS.
    RangeOrReceiveNode(GoNode),
    /// Declare local `var_spec` or `const_spec` identifiers after visiting type and value.
    DeclareLocalValueSpec {
        /// Enclosing `var_spec` or `const_spec` node.
        node: GoNode,
        /// Binding category (`Var` or `Const`).
        kind: GoBindingKind,
    },
    /// Visit composite literal body whose keyed elements use expression keys (map/slice/array).
    VisitExprKeyLiteralBody(GoNode),
    /// Visit composite literal body whose bare identifier keys are struct field labels.
    VisitStructLiteralBody(GoNode),
}

/// Active innermost binding tracked for one identifier spelling during traversal.
#[derive(Clone, Copy)]
pub(super) struct ActiveBinding {
    /// Dense symbol ordinal inside [`GoBindingsBuf::symbols`].
    pub sym: u32,
    /// Lexical scope id in which `sym` was declared.
    pub scope: u32,
}

/// Previous active binding saved on the undo log before overwriting a name in a nested scope.
#[derive(Clone, Copy)]
enum PrevBinding {
    /// Identifier had no enclosing binding prior to this declaration.
    Absent,
    /// Identifier previously resolved to `binding` in an enclosing scope.
    Existing(ActiveBinding),
}

/// Outcome of registering a declaration name in [`ActiveScopeTable`].
#[derive(Clone, Copy)]
pub(super) enum ActiveDeclOutcome {
    /// Name was already declared in the current scope (redeclaration of `existing_sym`).
    Redeclared(u32),
    /// Newly declared in the current scope, optionally shadowing an outer symbol.
    Primary(ShadowedSymbol),
}

/// Lookup result for resolving one identifier spelling in [`ActiveScopeTable`].
#[derive(Clone, Copy)]
pub(super) enum ActiveLookup {
    /// Resolved to the innermost enclosing active binding.
    Found(ActiveBinding),
    /// No active declaration exists for this identifier.
    Absent,
}

/// Flat O(1) scoped symbol map with an undo log replacing per-block hash maps.
pub(super) struct ActiveScopeTable<'ast> {
    /// Currently visible identifier spelling -> innermost `(sym_id, scope_id)`.
    active: FxHashMap<Cow<'ast, str>, ActiveBinding>,
    /// Undo entries pushed when declaring inside nested scopes (`scope != 0`).
    undo_log: Vec<(Cow<'ast, str>, PrevBinding)>,
}

impl<'ast> ActiveScopeTable<'ast> {
    /// Construct a fresh active-scope table for one file walk.
    pub(super) fn new() -> Self {
        Self {
            active: FxHashMap::with_capacity_and_hasher(ACTIVE_MAP_INIT_CAP, FxBuildHasher),
            undo_log: Vec::with_capacity(UNDO_LOG_INIT_CAP),
        }
    }

    /// Current undo-log watermark saved when entering a nested lexical scope.
    #[inline]
    pub(super) fn mark(&self) -> usize {
        self.undo_log.len()
    }

    /// Look up the innermost active binding for `name` in O(1) with zero allocation.
    #[inline]
    pub(super) fn lookup(&self, name: &str) -> ActiveLookup {
        match self.active.get(name) {
            Some(&binding) => ActiveLookup::Found(binding),
            None => ActiveLookup::Absent,
        }
    }

    /// Unwind declarations pushed since `mark` when exiting a nested scope.
    #[inline]
    pub(super) fn unwind_to(&mut self, mark: usize) {
        while self.undo_log.len() > mark {
            if let Some((name, prev)) = self.undo_log.pop() {
                match prev {
                    PrevBinding::Absent => match self.active.remove(name.as_ref()) {
                        Some(_) | None => {}
                    },
                    PrevBinding::Existing(binding) => match self.active.insert(name, binding) {
                        Some(_) | None => {}
                    },
                }
            }
        }
    }

    /// Bind `name` to `new_sym` in `cur_scope`, returning whether it redeclares or shadows an outer binding.
    #[inline]
    pub(super) fn bind(
        &mut self,
        name: Cow<'ast, str>,
        new_sym: u32,
        cur_scope: u32,
    ) -> ActiveDeclOutcome {
        if let Some(slot) = self.active.get_mut(name.as_ref()) {
            if slot.scope == cur_scope {
                return ActiveDeclOutcome::Redeclared(slot.sym);
            }
            let prev = *slot;
            *slot = ActiveBinding {
                sym: new_sym,
                scope: cur_scope,
            };
            if cur_scope != 0_u32 {
                self.undo_log.push((name, PrevBinding::Existing(prev)));
            }
            return ActiveDeclOutcome::Primary(shadowed_from_index(prev.sym));
        }
        if cur_scope != 0_u32 {
            self.undo_log.push((name.clone(), PrevBinding::Absent));
        }
        match self.active.insert(
            name,
            ActiveBinding {
                sym: new_sym,
                scope: cur_scope,
            },
        ) {
            Some(_) | None => {}
        }
        ActiveDeclOutcome::Primary(ShadowedSymbol::None)
    }
}

/// Encode a 0-based symbol ordinal into a 4-byte [`ShadowedSymbol`].
#[inline]
fn shadowed_from_index(sym_id: u32) -> ShadowedSymbol {
    match NonZeroU32::new(sym_id.saturating_add(1_u32)) {
        Some(nz) => ShadowedSymbol::Symbol(nz),
        None => ShadowedSymbol::None,
    }
}

/// Construct an empty reusable [`GoBindingsBuf`] for worker-local storage.
pub(in super::super) fn new_bindings_buf() -> GoBindingsBuf {
    GoBindingsBuf {
        symbols: Vec::new(),
        occurrences: FxHashMap::with_hasher(FxBuildHasher),
        scope_by_node: FxHashMap::with_hasher(FxBuildHasher),
        extra_decls: Vec::new(),
        scope_stack: Vec::new(),
        undo_marks: Vec::new(),
        has_unbound: Flag::Lowered,
    }
}

/// Clear and cap every buffer inside [`GoBindingsBuf`] between Go files.
pub(in super::super) fn reset_bindings_buf(buf: &mut GoBindingsBuf) {
    let GoBindingsBuf {
        symbols,
        occurrences,
        scope_by_node,
        extra_decls,
        scope_stack,
        undo_marks,
        has_unbound,
    } = buf;
    symbols.clear();
    symbols.shrink_to(BINDING_SYMBOLS_RETAIN_CAP);
    occurrences.clear();
    occurrences.shrink_to(BINDING_OCCURRENCES_RETAIN_CAP);
    scope_by_node.clear();
    scope_by_node.shrink_to(BINDING_SCOPES_RETAIN_CAP);
    extra_decls.clear();
    extra_decls.shrink_to(BINDING_EXTRA_DECLS_RETAIN_CAP);
    scope_stack.clear();
    scope_stack.shrink_to(BINDING_STACK_RETAIN_CAP);
    undo_marks.clear();
    undo_marks.shrink_to(BINDING_STACK_RETAIN_CAP);
    *has_unbound = Flag::Lowered;
}

/// Compute the sound file-level [`SemanticSummaryMask`] lazily over flat [`GoBindingsBuf`] tables.
pub(in super::super) fn compute_semantic_summary(buf: &GoBindingsBuf) -> SemanticSummaryMask {
    let mut summary = if buf.has_unbound == Flag::Raised {
        SemanticSummaryMask::HAS_UNBOUND_NAME
    } else {
        SemanticSummaryMask::EMPTY
    };
    let sym_len = buf.symbols.len();
    for sym in &buf.symbols {
        if sym.reads == 0_u32 {
            summary = summary
                .with(SemanticSummaryMask::HAS_ZERO_READ_BINDING)
                .with(SemanticSummaryMask::HAS_ZERO_VALUE_READ_BINDING);
            if sym.writes > 0_u32 {
                summary = summary.with(SemanticSummaryMask::HAS_WRITE_WITHOUT_READ);
            }
        } else if sym.reads == 1_u32 {
            summary = summary.with(SemanticSummaryMask::HAS_SINGLE_READ_BINDING);
        } else {
            // Two or more reads.
        }
        if sym.has_additional == Flag::Raised {
            summary = summary.with(SemanticSummaryMask::HAS_ALT_DECL_BINDING);
        }
        if let ShadowedSymbol::Symbol(nz) = sym.shadowed
            && schemas::u32_to_usize(nz.get().saturating_sub(1_u32)) < sym_len
        {
            summary = summary.with(SemanticSummaryMask::HAS_SHADOWED_BINDING);
        }
    }
    summary
}

/// Check whether one resolved [`GoOccurrence`] satisfies `filter`.
#[inline]
fn occ_matches_filter(buf: &GoBindingsBuf, occ: GoOccurrence, filter: BindingNodeFilter) -> Flag {
    match filter {
        BindingNodeFilter::AllBindings => Flag::Raised,
        BindingNodeFilter::Unbound => match occ {
            GoOccurrence::Unbound(_) => Flag::Raised,
            GoOccurrence::Builtin(_) | GoOccurrence::Symbol { .. } => Flag::Lowered,
        },
        BindingNodeFilter::ZeroRead
        | BindingNodeFilter::ZeroValueRead
        | BindingNodeFilter::SingleRead
        | BindingNodeFilter::AlternativeDeclarations
        | BindingNodeFilter::Shadowed
        | BindingNodeFilter::WriteWithoutRead => {
            let GoOccurrence::Symbol { id, .. } = occ else {
                return Flag::Lowered;
            };
            let Some(sym) = buf.symbols.get(schemas::u32_to_usize(id)) else {
                return Flag::Lowered;
            };
            match filter {
                BindingNodeFilter::ZeroRead | BindingNodeFilter::ZeroValueRead => {
                    if sym.reads == 0_u32 {
                        Flag::Raised
                    } else {
                        Flag::Lowered
                    }
                }
                BindingNodeFilter::SingleRead => {
                    if sym.reads == 1_u32 {
                        Flag::Raised
                    } else {
                        Flag::Lowered
                    }
                }
                BindingNodeFilter::AlternativeDeclarations => sym.has_additional,
                BindingNodeFilter::Shadowed => match sym.shadowed {
                    ShadowedSymbol::Symbol(nz)
                        if schemas::u32_to_usize(nz.get().saturating_sub(1_u32))
                            < buf.symbols.len() =>
                    {
                        Flag::Raised
                    }
                    ShadowedSymbol::None | ShadowedSymbol::Symbol(_) => Flag::Lowered,
                },
                BindingNodeFilter::WriteWithoutRead => {
                    if sym.reads == 0_u32 && sym.writes > 0_u32 {
                        Flag::Raised
                    } else {
                        Flag::Lowered
                    }
                }
                BindingNodeFilter::Unbound | BindingNodeFilter::AllBindings => Flag::Lowered,
            }
        }
    }
}

/// Populate `out` with binding nodes matching `filter` in deterministic preorder order.
pub(in super::super) fn binding_nodes(
    buf: &GoBindingsBuf,
    filter: BindingNodeFilter,
    out: &mut Vec<GoNode>,
) {
    out.clear();
    out.extend(
        buf.occurrences
            .iter()
            .filter(|&(_, &occ)| occ_matches_filter(buf, occ, filter) == Flag::Raised)
            .map(|(&node, _)| node),
    );
    out.sort_unstable_by_key(|node| node.0);
}

/// Answer one `Binding*` property directly from [`GoBindingsBuf`] without instrumentation spans.
#[inline]
pub(in super::super) fn query_binding(
    buf: &GoBindingsBuf,
    node: GoNode,
    property: SyntaxProperty,
) -> SyntaxValue {
    let Some(&occ) = buf.occurrences.get(&node) else {
        return SyntaxValue::Absent;
    };
    if property == SyntaxProperty::BindingAccess {
        let access = match occ {
            GoOccurrence::Symbol { access, .. }
            | GoOccurrence::Builtin(access)
            | GoOccurrence::Unbound(access) => access,
        };
        return SyntaxValue::BindingAccess(access);
    }
    match occ {
        GoOccurrence::Builtin(_) => {
            if property == SyntaxProperty::BindingState {
                SyntaxValue::BindingState(BindingState::Builtin)
            } else {
                SyntaxValue::Absent
            }
        }
        GoOccurrence::Unbound(_) => {
            if property == SyntaxProperty::BindingState {
                SyntaxValue::BindingState(BindingState::Unbound)
            } else {
                SyntaxValue::Absent
            }
        }
        GoOccurrence::Symbol { id, .. } => {
            let Some(sym) = buf.symbols.get(schemas::u32_to_usize(id)) else {
                return SyntaxValue::Absent;
            };
            query_symbol(buf, id, sym, property)
        }
    }
}

/// Answer a symbol-level `Binding*` property for a resolved [`GoSymbol`].
#[inline]
fn query_symbol(
    buf: &GoBindingsBuf,
    sym_id: u32,
    sym: &GoSymbol,
    property: SyntaxProperty,
) -> SyntaxValue {
    match property {
        SyntaxProperty::BindingId => SyntaxValue::Number(i64::from(sym.primary.start.0).into()),
        SyntaxProperty::BindingKind => SyntaxValue::Text(<&'static str>::from(sym.kind).into()),
        SyntaxProperty::BindingState => {
            SyntaxValue::BindingState(if sym.has_additional == Flag::Lowered {
                BindingState::UniqueDeclaration
            } else {
                BindingState::AlternativeDeclarations
            })
        }
        SyntaxProperty::BindingReads | SyntaxProperty::BindingValueReads => {
            SyntaxValue::Number(i64::from(sym.reads).into())
        }
        SyntaxProperty::BindingWrites => SyntaxValue::Number(i64::from(sym.writes).into()),
        SyntaxProperty::BindingDepth => SyntaxValue::Number(i64::from(sym.depth).into()),
        SyntaxProperty::BindingDeclaration => {
            let mut items = Vec::with_capacity(1_usize);
            items.push(SyntaxItem {
                span: sym.primary,
                key: SyntaxItemKey::Text(PRIMARY_DECL.into()),
            });
            if sym.has_additional == Flag::Raised {
                for &(extra_id, extra_span) in &buf.extra_decls {
                    if extra_id == sym_id {
                        items.push(SyntaxItem {
                            span: extra_span,
                            key: SyntaxItemKey::Text(ADDITIONAL_DECL.into()),
                        });
                    }
                }
            }
            SyntaxValue::Items(items.into_boxed_slice())
        }
        SyntaxProperty::StaticName
        | SyntaxProperty::QualifiedName
        | SyntaxProperty::StringDecoded
        | SyntaxProperty::StringRaw
        | SyntaxProperty::StringEscaped
        | SyntaxProperty::NumericValue
        | SyntaxProperty::NumericRadix
        | SyntaxProperty::NumericDigits
        | SyntaxProperty::NumericFloat
        | SyntaxProperty::NumericOrder
        | SyntaxProperty::NumericSuffix
        | SyntaxProperty::NumericExact
        | SyntaxProperty::RangeStart
        | SyntaxProperty::RangeEnd
        | SyntaxProperty::ExpressionKey
        | SyntaxProperty::ExpressionPure
        | SyntaxProperty::DecorationTarget
        | SyntaxProperty::DecorationArguments
        | SyntaxProperty::DecorationItem
        | SyntaxProperty::BindingAccess
        | SyntaxProperty::BindingTarget
        | SyntaxProperty::ConstantKey
        | SyntaxProperty::ScopeId
        | SyntaxProperty::FlowReachable
        | SyntaxProperty::FlowImplicitReturn
        | SyntaxProperty::FlowPath
        | SyntaxProperty::PatternStatus
        | SyntaxProperty::PatternFlags
        | SyntaxProperty::PatternCharacter
        | SyntaxProperty::PatternClass
        | SyntaxProperty::PatternSequence
        | SyntaxProperty::PatternIssue
        | SyntaxProperty::PatternReference => SyntaxValue::Absent,
    }
}

/// Resolve the exact target anchor `GoNode` in O(1) for `SemanticEdge::{Declaration, Shadowed}`.
#[inline]
pub(in super::super) fn semantic_target(
    buf: &GoBindingsBuf,
    node: GoNode,
    edge: SemanticEdge,
) -> NodeLookup<GoNode> {
    let Some(&GoOccurrence::Symbol { id, .. }) = buf.occurrences.get(&node) else {
        return NodeLookup::Absent;
    };
    let Some(sym) = buf.symbols.get(schemas::u32_to_usize(id)) else {
        return NodeLookup::Absent;
    };
    match edge {
        SemanticEdge::Declaration => NodeLookup::Found(sym.anchor),
        SemanticEdge::Shadowed => match sym.shadowed {
            ShadowedSymbol::None => NodeLookup::Absent,
            ShadowedSymbol::Symbol(nz) => {
                let outer_idx = schemas::u32_to_usize(nz.get().saturating_sub(1_u32));
                match buf.symbols.get(outer_idx) {
                    Some(outer) => NodeLookup::Found(outer.anchor),
                    None => NodeLookup::Absent,
                }
            }
        },
    }
}

/// Push canonical root-to-parent ancestors of `target` in O(depth) by following `parents`.
pub(in super::super) fn push_ancestors(
    parents: &[NodeIndex],
    target: GoNode,
    ancestors: &mut Vec<GoNode>,
) {
    let start = ancestors.len();
    let mut curr = target;
    while curr.0 != 0_u32 {
        let Some(&parent_idx) = parents.get(schemas::u32_to_usize(curr.0)) else {
            break;
        };
        let parent = GoNode(u32::from(parent_idx));
        ancestors.push(parent);
        curr = parent;
    }
    if let Some(added) = ancestors.get_mut(start..) {
        added.reverse();
    }
}

/// Classify whether `name` is a Go universe-block predeclared identifier (Go 1.21+).
#[inline]
pub(super) fn builtin_status(name: IdentSlice<'_>) -> BuiltinStatus {
    match name.0 {
        "any" | "append" | "bool" | "byte" | "cap" | "clear" | "close" | "comparable"
        | "complex" | "complex128" | "complex64" | "copy" | "delete" | "error" | "false"
        | "float32" | "float64" | "imag" | "int" | "int16" | "int32" | "int64" | "int8"
        | "iota" | "len" | "make" | "max" | "min" | "new" | "nil" | "panic" | "print"
        | "println" | "real" | "recover" | "rune" | "string" | "true" | "uint" | "uint16"
        | "uint32" | "uint64" | "uint8" | "uintptr" => BuiltinStatus::Builtin,
        _ => BuiltinStatus::User,
    }
}

/// Whether a composite literal type is syntactically known to be a map, slice, or array.
pub(super) fn composite_has_expr_keys(nodes: &[GoFlatNode], lit: GoNode) -> Flag {
    let NodeSlot::Present(ty) = schemas::child_by_field(nodes, lit, GoField::Type) else {
        return Flag::Raised;
    };
    let NodeKindLookup::Known(kind) = go_scope::kind_of(nodes, ty) else {
        return Flag::Lowered;
    };
    if matches!(
        kind,
        GoNodeKind::MapType
            | GoNodeKind::SliceType
            | GoNodeKind::ArrayType
            | GoNodeKind::ImplicitLengthArrayType
    ) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Enqueue every binding-relevant direct child of `node` in source order onto `work`.
pub(super) fn push_children(nodes: &[GoFlatNode], node: GoNode, work: &mut Vec<VisitAction>) {
    let start = work.len();
    go_scope::for_each_child(nodes, node, |child, cflat| {
        if schemas::binding_action_of(cflat.kind()) != BindingNodeAction::Skip {
            work.push(VisitAction::Visit(child));
        }
    });
    if work.len() > start.saturating_add(1_usize)
        && let Some(pushed) = work.get_mut(start..)
    {
        pushed.reverse();
    }
}

/// Enqueue only the type expressions of a `parameter_list` in source order onto `work`.
pub(super) fn push_param_list_types(
    nodes: &[GoFlatNode],
    list: GoNode,
    work: &mut Vec<VisitAction>,
) {
    let start = work.len();
    go_scope::for_each_child(nodes, list, |child, cflat| {
        if matches!(
            cflat.kind(),
            GoNodeKind::ParameterDeclaration | GoNodeKind::VariadicParameterDeclaration
        ) && let NodeSlot::Present(ty) = schemas::child_by_field(nodes, child, GoField::Type)
        {
            work.push(VisitAction::Visit(ty));
        }
    });
    if work.len() > start.saturating_add(1_usize)
        && let Some(pushed) = work.get_mut(start..)
    {
        pushed.reverse();
    }
}

/// Enqueue constraint types of a `type_parameter_list` in source order onto `work`.
pub(super) fn push_type_param_constraints(
    nodes: &[GoFlatNode],
    list: GoNode,
    work: &mut Vec<VisitAction>,
) {
    let start = work.len();
    go_scope::for_each_child(nodes, list, |child, cflat| {
        if cflat.kind() == GoNodeKind::TypeParameterDeclaration
            && let NodeSlot::Present(ty) = schemas::child_by_field(nodes, child, GoField::Type)
        {
            work.push(VisitAction::Visit(ty));
        }
    });
    if work.len() > start.saturating_add(1_usize)
        && let Some(pushed) = work.get_mut(start..)
    {
        pushed.reverse();
    }
}

/// Enqueue composite literal elements where keyed elements carry expression keys (map/slice/array).
pub(super) fn push_expr_key_literal_body(
    nodes: &[GoFlatNode],
    body: GoNode,
    work: &mut Vec<VisitAction>,
) {
    let start = work.len();
    go_scope::for_each_child(nodes, body, |elem, eflat| {
        let kind = eflat.kind();
        if kind == GoNodeKind::KeyedElement {
            if let NodeSlot::Present(key) = schemas::child_by_field(nodes, elem, GoField::Key) {
                work.push(VisitAction::Visit(key));
            }
            if let NodeSlot::Present(val) = schemas::child_by_field(nodes, elem, GoField::Value) {
                work.push(VisitAction::Visit(val));
            }
        } else if schemas::binding_action_of(kind) != BindingNodeAction::Skip {
            work.push(VisitAction::Visit(elem));
        } else {
            // Skipped non-binding literal element.
        }
    });
    if work.len() > start.saturating_add(1_usize)
        && let Some(pushed) = work.get_mut(start..)
    {
        pushed.reverse();
    }
}

/// Enqueue composite literal elements, skipping struct field labels in `S{Field: val}`.
pub(super) fn push_struct_literal_body(
    nodes: &[GoFlatNode],
    body: GoNode,
    work: &mut Vec<VisitAction>,
) {
    let start = work.len();
    go_scope::for_each_child(nodes, body, |elem, eflat| {
        let kind = eflat.kind();
        if kind != GoNodeKind::KeyedElement {
            if schemas::binding_action_of(kind) != BindingNodeAction::Skip {
                work.push(VisitAction::Visit(elem));
            }
            return;
        }
        if let NodeSlot::Present(key) = schemas::child_by_field(nodes, elem, GoField::Key) {
            let bare_field_label = go_scope::kind_of(nodes, key)
                == NodeKindLookup::Known(GoNodeKind::LiteralElement)
                && matches!(
                    schemas::first_child(nodes, key),
                    NodeSlot::Present(inner)
                        if go_scope::kind_of(nodes, inner)
                            == NodeKindLookup::Known(GoNodeKind::Identifier)
                );
            if !bare_field_label {
                work.push(VisitAction::Visit(key));
            }
        }
        if let NodeSlot::Present(val) = schemas::child_by_field(nodes, elem, GoField::Value) {
            work.push(VisitAction::Visit(val));
        }
    });
    if work.len() > start.saturating_add(1_usize)
        && let Some(pushed) = work.get_mut(start..)
    {
        pushed.reverse();
    }
}
