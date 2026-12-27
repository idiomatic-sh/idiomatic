//! Compact flat Go binding table queries, scoped active-symbol table, anchor locator, and work helpers.

use super::super::constants::{
    ADDITIONAL_DECL, BINDING_EXTRA_DECLS_RETAIN_CAP, BINDING_OCCURRENCES_RETAIN_CAP,
    BINDING_SCOPES_RETAIN_CAP, BINDING_STACK_RETAIN_CAP, BINDING_SYMBOLS_RETAIN_CAP, PRIMARY_DECL,
};
use super::super::schemas;
use super::super::types::{
    BindingNodeAction, GoBindingKind, GoBindingsBuf, GoGrammarTables, GoNode, GoOccurrence,
    GoSymbol, IdentSlice, MappedNode, ShadowedSymbol, TsChild,
};
use super::go_scope;
use crate::domain::nodes::types::Node;
use core::num::{NonZeroU32, NonZeroUsize};
use rustc_hash::{FxBuildHasher, FxHashMap};
use ryo_language::walk::concepts::lexical_scope::schema::BuiltinStatus;
use ryo_language::walk::concepts::syntax_stream::schema::{
    BindingAccess, BindingState, SyntaxItem, SyntaxItemKey, SyntaxValue,
};
use ryo_language::walk::concepts::syntax_tree::schema::{SemanticEdge, SiblingEdges};
use ryo_language::{ByteSpan, FieldCode, Flag, SyntaxProperty};
use std::borrow::Cow;
use tree_sitter::{Node as TsNode, TreeCursor};

/// Initial active-symbol map capacity during a Go binding pass.
const ACTIVE_MAP_INIT_CAP: usize = 32_usize;

/// Initial undo-log capacity during a Go binding pass.
const UNDO_LOG_INIT_CAP: usize = 32_usize;

/// Compact 40-byte iterative worklist action replacing recursive AST calls in [`super::bindings`].
pub(super) enum VisitAction<'tree> {
    /// Visit one AST node.
    Visit(TsNode<'tree>),
    /// Enqueue all binding-relevant named children of a container node in source order.
    VisitChildren(TsNode<'tree>),
    /// Pop the active nested lexical scope.
    ExitScope,
    /// Declare parameter bindings from a `parameter_list` into the active callable scope.
    DeclareParamList {
        /// Parameter list node.
        list: TsNode<'tree>,
        /// Binding category (`Receiver`, `Parameter`, or `Result`).
        kind: GoBindingKind,
    },
    /// Bind LHS targets of a `short_var_declaration` (`:=`) after its RHS has been visited.
    BindShortVarAnchor(TsNode<'tree>),
    /// Visit LHS targets of an assignment statement after its RHS has been visited.
    AssignLhs {
        /// LHS expression list.
        lhs: TsNode<'tree>,
        /// Access kind (`Write` for `=`, `ReadWrite` for compound assignment).
        access: BindingAccess,
    },
    /// Process LHS targets of a `range_clause` or `receive_statement` after its RHS.
    RangeOrReceiveNode(TsNode<'tree>),
    /// Declare local `var_spec` or `const_spec` identifiers after visiting type and value.
    DeclareLocalValueSpec {
        /// Enclosing `var_spec` or `const_spec` node.
        node: TsNode<'tree>,
        /// Binding category (`Var` or `Const`).
        kind: GoBindingKind,
    },
    /// Visit composite literal body whose keyed elements use expression keys (map/slice/array).
    VisitExprKeyLiteralBody(TsNode<'tree>),
    /// Visit composite literal body whose bare identifier keys are struct field labels.
    VisitStructLiteralBody(TsNode<'tree>),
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

/// Flat O(1) scoped symbol map with an undo log replacing per-block hash maps and heap `Box<str>` keys.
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

/// Target symbol anchor coordinates resolved for a `SemanticEdge` query.
#[derive(Clone, Copy)]
pub(in super::super) enum SemanticAnchorTarget {
    /// No semantic target exists for this occurrence and edge.
    Absent,
    /// Exact target node identity and raw post-BOM byte coordinates.
    Found {
        /// Exact `TsNode::id()` of the anchor node.
        anchor_id: usize,
        /// Raw post-BOM start byte of the anchor node.
        anchor_start: u32,
        /// Raw post-BOM end byte of the anchor node.
        anchor_end: u32,
    },
}

/// Result of locating an anchor `TsNode` by `(id, raw_start, raw_end)` from `root`.
pub(in super::super) enum LocatedAnchor<'tree> {
    /// Exact `TsNode` found alongside its incoming `FieldCode`.
    Found {
        /// Located live `tree-sitter` node handle.
        node: TsNode<'tree>,
        /// Incoming grammar field code at `node`.
        field: FieldCode,
    },
    /// No node matching the anchor identity was found along the byte descent path.
    Absent,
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
}

/// Answer one `Binding*` property directly from [`GoBindingsBuf`] without instrumentation spans.
#[inline]
pub(in super::super) fn query_binding(
    buf: &GoBindingsBuf,
    span: ByteSpan,
    property: SyntaxProperty,
) -> SyntaxValue {
    let Some(&occ) = buf.occurrences.get(&span) else {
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
            let Ok(idx) = usize::try_from(id) else {
                return SyntaxValue::Absent;
            };
            let Some(sym) = buf.symbols.get(idx) else {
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

/// Resolve the target anchor identity and byte coordinates for `SemanticEdge::{Declaration, Shadowed}`.
#[inline]
pub(in super::super) fn semantic_target(
    buf: &GoBindingsBuf,
    span: ByteSpan,
    edge: SemanticEdge,
) -> SemanticAnchorTarget {
    let Some(&GoOccurrence::Symbol { id, .. }) = buf.occurrences.get(&span) else {
        return SemanticAnchorTarget::Absent;
    };
    let Ok(idx) = usize::try_from(id) else {
        return SemanticAnchorTarget::Absent;
    };
    let Some(sym) = buf.symbols.get(idx) else {
        return SemanticAnchorTarget::Absent;
    };
    let target = match edge {
        SemanticEdge::Declaration => sym,
        SemanticEdge::Shadowed => match sym.shadowed {
            ShadowedSymbol::None => return SemanticAnchorTarget::Absent,
            ShadowedSymbol::Symbol(nz) => {
                let Ok(outer_idx) = usize::try_from(nz.get().saturating_sub(1_u32)) else {
                    return SemanticAnchorTarget::Absent;
                };
                let Some(outer) = buf.symbols.get(outer_idx) else {
                    return SemanticAnchorTarget::Absent;
                };
                outer
            }
        },
    };
    SemanticAnchorTarget::Found {
        anchor_id: target.anchor_id,
        anchor_start: target.anchor_start,
        anchor_end: target.anchor_end,
    }
}

/// Resolve the `FieldCode` at the current `TreeCursor` position in O(1).
#[inline]
fn cursor_field_code(cursor: &TreeCursor<'_>, tables: &GoGrammarTables) -> FieldCode {
    cursor.field_id().map_or(FieldCode::NO_FIELD, |fid| {
        tables
            .field_by_ts_id
            .get(NonZeroUsize::from(fid).get())
            .copied()
            .unwrap_or(FieldCode::NO_FIELD)
    })
}

/// Locate anchor `TsNode` by `(anchor_id, anchor_start, anchor_end)` and push canonical ancestors.
pub(in super::super) fn locate_anchor_with_ancestors<'tree>(
    root: TsNode<'tree>,
    anchor_id: usize,
    anchor_start: u32,
    anchor_end: u32,
    tables: &GoGrammarTables,
    cursor: &mut TreeCursor<'tree>,
    ancestors: &mut Vec<GoNode<'tree>>,
) -> LocatedAnchor<'tree> {
    let root_id = root.id();
    if root_id == anchor_id {
        return LocatedAnchor::Found {
            node: root,
            field: FieldCode::NO_FIELD,
        };
    }
    let before = ancestors.len();
    let target_start = usize::try_from(anchor_start).unwrap_or(0_usize);
    let target_end = usize::try_from(anchor_end).unwrap_or(0_usize);
    cursor.reset(root);
    loop {
        let curr = cursor.node();
        if curr.start_byte() <= target_start && target_end <= curr.end_byte() {
            let field = cursor_field_code(cursor, tables);
            if curr.id() == anchor_id {
                return LocatedAnchor::Found { node: curr, field };
            }
            if matches!(
                tables.node_by_id.get(usize::from(curr.kind_id())),
                Some(&MappedNode::Known(_))
            ) {
                let edges = if curr.id() == root_id {
                    SiblingEdges::Neither
                } else {
                    SiblingEdges::Both
                };
                ancestors.push(GoNode {
                    inner: curr,
                    field,
                    edges,
                });
            }
            if cursor.goto_first_child_for_byte(target_start).is_none() {
                ancestors.truncate(before);
                return LocatedAnchor::Absent;
            }
        } else if curr.start_byte() <= target_start {
            if !cursor.goto_next_sibling() {
                ancestors.truncate(before);
                return LocatedAnchor::Absent;
            }
        } else {
            ancestors.truncate(before);
            return LocatedAnchor::Absent;
        }
    }
}

/// Locate anchor `TsNode` and its incoming `FieldCode` by top-down cursor descent from `root`.
pub(in super::super) fn locate_anchor_and_field<'tree>(
    root: TsNode<'tree>,
    anchor_id: usize,
    anchor_start: u32,
    anchor_end: u32,
    tables: &GoGrammarTables,
    cursor: &mut TreeCursor<'tree>,
) -> LocatedAnchor<'tree> {
    if root.id() == anchor_id {
        return LocatedAnchor::Found {
            node: root,
            field: FieldCode::NO_FIELD,
        };
    }
    let target_start = usize::try_from(anchor_start).unwrap_or(0_usize);
    let target_end = usize::try_from(anchor_end).unwrap_or(0_usize);
    cursor.reset(root);
    loop {
        let curr = cursor.node();
        if curr.start_byte() <= target_start && target_end <= curr.end_byte() {
            if curr.id() == anchor_id {
                return LocatedAnchor::Found {
                    node: curr,
                    field: cursor_field_code(cursor, tables),
                };
            }
            if cursor.goto_first_child_for_byte(target_start).is_none() {
                return LocatedAnchor::Absent;
            }
        } else if curr.start_byte() <= target_start {
            if !cursor.goto_next_sibling() {
                return LocatedAnchor::Absent;
            }
        } else {
            return LocatedAnchor::Absent;
        }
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
pub(super) fn composite_has_expr_keys(lit: TsNode<'_>, tables: &GoGrammarTables) -> Flag {
    let TsChild::Present(ty) = schemas::child_of(lit, tables.fields.ty) else {
        return Flag::Raised;
    };
    let Some(&MappedNode::Known(kind)) = tables.node_by_id.get(usize::from(ty.kind_id())) else {
        return Flag::Lowered;
    };
    if matches!(
        kind,
        Node::MapType | Node::SliceType | Node::ArrayType | Node::ImplicitLengthArrayType
    ) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Enqueue every binding-relevant named child of `node` in source order onto `work`.
pub(super) fn push_children<'tree>(
    node: TsNode<'tree>,
    tables: &GoGrammarTables,
    cursor: &mut TreeCursor<'tree>,
    work: &mut Vec<VisitAction<'tree>>,
) {
    let start = work.len();
    cursor.reset(node);
    if cursor.goto_first_child() {
        loop {
            let child = cursor.node();
            if !matches!(
                tables
                    .binding_action_by_id
                    .get(usize::from(child.kind_id())),
                Some(&BindingNodeAction::Skip) | None
            ) {
                work.push(VisitAction::Visit(child));
            }
            if !cursor.goto_next_sibling() {
                break;
            }
        }
    }
    if work.len() > start.saturating_add(1_usize)
        && let Some(pushed) = work.get_mut(start..)
    {
        pushed.reverse();
    }
}

/// Enqueue only the type expressions of a `parameter_list` in source order onto `work`.
pub(super) fn push_param_list_types<'tree>(
    list: TsNode<'tree>,
    tables: &GoGrammarTables,
    cursor: &mut TreeCursor<'tree>,
    work: &mut Vec<VisitAction<'tree>>,
) {
    let start = work.len();
    cursor.reset(list);
    if cursor.goto_first_child() {
        loop {
            let child = cursor.node();
            if child.is_named()
                && matches!(
                    go_scope::kind_of(child, tables),
                    MappedNode::Known(
                        Node::ParameterDeclaration | Node::VariadicParameterDeclaration
                    )
                )
                && let TsChild::Present(ty) = schemas::child_of(child, tables.fields.ty)
            {
                work.push(VisitAction::Visit(ty));
            }
            if !cursor.goto_next_sibling() {
                break;
            }
        }
    }
    if work.len() > start.saturating_add(1_usize)
        && let Some(pushed) = work.get_mut(start..)
    {
        pushed.reverse();
    }
}

/// Enqueue constraint types of a `type_parameter_list` in source order onto `work`.
pub(super) fn push_type_param_constraints<'tree>(
    list: TsNode<'tree>,
    tables: &GoGrammarTables,
    cursor: &mut TreeCursor<'tree>,
    work: &mut Vec<VisitAction<'tree>>,
) {
    let start = work.len();
    cursor.reset(list);
    if cursor.goto_first_child() {
        loop {
            let child = cursor.node();
            if child.is_named()
                && go_scope::kind_of(child, tables)
                    == MappedNode::Known(Node::TypeParameterDeclaration)
                && let TsChild::Present(ty) = schemas::child_of(child, tables.fields.ty)
            {
                work.push(VisitAction::Visit(ty));
            }
            if !cursor.goto_next_sibling() {
                break;
            }
        }
    }
    if work.len() > start.saturating_add(1_usize)
        && let Some(pushed) = work.get_mut(start..)
    {
        pushed.reverse();
    }
}

/// Enqueue composite literal elements where keyed elements carry expression keys (map/slice/array).
pub(super) fn push_expr_key_literal_body<'tree>(
    body: TsNode<'tree>,
    tables: &GoGrammarTables,
    cursor: &mut TreeCursor<'tree>,
    work: &mut Vec<VisitAction<'tree>>,
) {
    let start = work.len();
    cursor.reset(body);
    if cursor.goto_first_child() {
        loop {
            let elem = cursor.node();
            if elem.is_named() {
                if go_scope::kind_of(elem, tables) == MappedNode::Known(Node::KeyedElement) {
                    if let TsChild::Present(key) = schemas::child_of(elem, tables.fields.key) {
                        work.push(VisitAction::Visit(key));
                    }
                    if let TsChild::Present(val) = schemas::child_of(elem, tables.fields.value) {
                        work.push(VisitAction::Visit(val));
                    }
                } else if !matches!(
                    tables.binding_action_by_id.get(usize::from(elem.kind_id())),
                    Some(&BindingNodeAction::Skip) | None
                ) {
                    work.push(VisitAction::Visit(elem));
                } else {
                    // Skipped non-binding literal element.
                }
            }
            if !cursor.goto_next_sibling() {
                break;
            }
        }
    }
    if work.len() > start.saturating_add(1_usize)
        && let Some(pushed) = work.get_mut(start..)
    {
        pushed.reverse();
    }
}

/// Enqueue one composite literal element for a struct literal, skipping bare field labels.
fn push_struct_literal_elem<'tree>(
    elem: TsNode<'tree>,
    tables: &GoGrammarTables,
    work: &mut Vec<VisitAction<'tree>>,
) {
    if go_scope::kind_of(elem, tables) != MappedNode::Known(Node::KeyedElement) {
        if !matches!(
            tables.binding_action_by_id.get(usize::from(elem.kind_id())),
            Some(&BindingNodeAction::Skip) | None
        ) {
            work.push(VisitAction::Visit(elem));
        }
        return;
    }
    if let TsChild::Present(key) = schemas::child_of(elem, tables.fields.key) {
        let bare_field_label = go_scope::kind_of(key, tables)
            == MappedNode::Known(Node::LiteralElement)
            && matches!(
                go_scope::first_non_comment_named_child(key, tables),
                TsChild::Present(inner)
                    if go_scope::kind_of(inner, tables) == MappedNode::Known(Node::Identifier)
            );
        if !bare_field_label {
            work.push(VisitAction::Visit(key));
        }
    }
    if let TsChild::Present(val) = schemas::child_of(elem, tables.fields.value) {
        work.push(VisitAction::Visit(val));
    }
}

/// Enqueue composite literal elements, skipping struct field labels in `S{Field: val}`.
pub(super) fn push_struct_literal_body<'tree>(
    body: TsNode<'tree>,
    tables: &GoGrammarTables,
    cursor: &mut TreeCursor<'tree>,
    work: &mut Vec<VisitAction<'tree>>,
) {
    cursor.reset(body);
    if !cursor.goto_first_child() {
        return;
    }
    let start = work.len();
    loop {
        let elem = cursor.node();
        if elem.is_named() {
            push_struct_literal_elem(elem, tables, work);
        }
        if !cursor.goto_next_sibling() {
            break;
        }
    }
    if work.len() > start.saturating_add(1_usize)
        && let Some(pushed) = work.get_mut(start..)
    {
        pushed.reverse();
    }
}
