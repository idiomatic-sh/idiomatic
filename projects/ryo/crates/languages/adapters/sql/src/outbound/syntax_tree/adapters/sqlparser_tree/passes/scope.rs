//! Lazy pure SQL lexical scoping for CTEs, FROM/JOIN table sources, and qualified references
//! backed by the shared `LexicalScopeServicePort`.

use super::super::types::{
    DecodedLookup, FoldedName, FromScopeDepth, NameLookup, NodeLink, RecordLookup, SqlBindingKind,
    SqlBindings, SqlNode, SqlNodeRecord, SqlSlice, SynthScopeSeq,
};
use super::facts;
use crate::domain::nodes::types::Node;
use ryo_language::walk::concepts::lexical_scope::interface::LexicalScopeServicePort;
use ryo_language::walk::concepts::lexical_scope::schema::{
    BuiltinStatus, DeclOutcome, DeclPlacement, DeclSpec, LexicalScopeId, NamespaceId, RefSpec,
    SymbolResolution,
};
use ryo_language::walk::concepts::syntax_stream::schema::BindingAccess;
use ryo_language::{ByteSpan, NameText, Offset};
use std::collections::{HashMap, HashSet};

/// Lexical namespace for SQL Common Table Expressions (`WITH`).
const CTE_NAMESPACE: NamespaceId = NamespaceId(0);

/// Lexical namespace for SQL `FROM`/`JOIN` table sources and aliases.
const TABLE_NAMESPACE: NamespaceId = NamespaceId(1);

/// Pure SQL lexical scope walker feeding the shared `LexicalScopeServicePort`.
struct ScopeWalker<'a, S> {
    /// Borrowed flat AST node records.
    nodes: &'a [SqlNodeRecord],
    /// Borrowed decoded text buffer.
    decoded_text: SqlSlice<'a>,
    /// Shared arena-backed lexical scope service.
    scope: S,
    /// O(1) declaration anchor span -> canonical `SqlNode` table.
    anchors: HashMap<ByteSpan, SqlNode>,
    /// Spans already bound to a scope frame (prevents collisions on same-span wrappers/root).
    scope_spans: HashSet<ByteSpan>,
    /// Counter for unique synthetic scope spans when two scope nodes share one byte span.
    synth_scope: SynthScopeSeq,
    /// Active stack of visible CTE names declared in enclosing `WITH` clauses.
    cte_names: Vec<HashSet<FoldedName>>,
    /// Nesting depth inside enclosing `SELECT` scopes.
    from_depth: FromScopeDepth,
}

/// Collect SQL lexical scopes, CTE/table bindings, and O(1) declaration anchors lazily.
pub(in super::super) fn collect_bindings<S>(
    scope: S,
    nodes: &[SqlNodeRecord],
    decoded_text: SqlSlice<'_>,
) -> SqlBindings<S>
where
    S: LexicalScopeServicePort,
{
    let mut scope_spans = HashSet::new();
    if let Some(root) = nodes.first() {
        scope_spans.extend([root.span]);
    }
    let mut walker = ScopeWalker {
        nodes,
        decoded_text,
        scope,
        anchors: HashMap::new(),
        scope_spans,
        synth_scope: SynthScopeSeq(0_u32),
        cte_names: Vec::new(),
        from_depth: FromScopeDepth(0_usize),
    };
    if !nodes.is_empty() {
        walker.walk_node(SqlNode(0_u32));
    }
    SqlBindings {
        scope: walker.scope,
        anchors: walker.anchors,
    }
}

/// Append canonical AST ancestors of `target` in root-to-parent order into `ancestors`.
pub(in super::super) fn push_ancestors(
    target: SqlNode,
    nodes: &[SqlNodeRecord],
    ancestors: &mut Vec<SqlNode>,
) {
    let base = ancestors.len();
    let mut cur = match nodes.get(usize::try_from(target.0).unwrap_or(usize::MAX)) {
        Some(rec) => rec.parent,
        None => NodeLink::None,
    };
    while let NodeLink::Node(parent) = cur {
        ancestors.push(parent);
        cur = match nodes.get(usize::try_from(parent.0).unwrap_or(usize::MAX)) {
            Some(rec) => rec.parent,
            None => NodeLink::None,
        };
    }
    if let Some(pushed) = ancestors.get_mut(base..) {
        pushed.reverse();
    }
}

impl<S> ScopeWalker<'_, S>
where
    S: LexicalScopeServicePort,
{
    /// Retrieve a node record by `SqlNode`.
    fn record(&self, node: SqlNode) -> RecordLookup<'_> {
        match self.nodes.get(usize::try_from(node.0).unwrap_or(usize::MAX)) {
            Some(rec) => RecordLookup::Found(rec),
            None => RecordLookup::Absent,
        }
    }

    /// Push a new lexical scope frame for `node` and return the enclosing scope id.
    fn enter_scope(&mut self, node: SqlNode) -> LexicalScopeId {
        let saved = self.scope.current_scope();
        let raw_span = match self.record(node) {
            RecordLookup::Found(rec) => rec.span,
            RecordLookup::Absent => ByteSpan {
                start: Offset::from(0_u32),
                end: Offset::from(0_u32),
            },
        };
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
        saved
    }

    /// Pop back to `saved` enclosing lexical scope.
    fn exit_scope(&mut self, saved: LexicalScopeId) {
        let restored = self.scope.pop_scope();
        debug_assert!(restored == saved, "popped scope must restore parent");
    }

    /// Folded lowercase static name of `node`, when present.
    fn folded_name(&self, node: SqlNode) -> NameLookup {
        let RecordLookup::Found(rec) = self.record(node) else {
            return NameLookup::Absent;
        };
        let DecodedLookup::Found(slice) = facts::decoded_slice(rec.name, self.decoded_text) else {
            return NameLookup::Absent;
        };
        if slice.0.is_empty() {
            NameLookup::Absent
        } else {
            NameLookup::Found(FoldedName(slice.0.to_ascii_lowercase()))
        }
    }

    /// Folded lowercase qualified name of `node`, when present.
    fn folded_qualified(&self, node: SqlNode) -> NameLookup {
        let RecordLookup::Found(rec) = self.record(node) else {
            return NameLookup::Absent;
        };
        let DecodedLookup::Found(slice) = facts::decoded_slice(rec.qualified, self.decoded_text)
        else {
            return NameLookup::Absent;
        };
        if slice.0.is_empty() {
            NameLookup::Absent
        } else {
            NameLookup::Found(FoldedName(slice.0.to_ascii_lowercase()))
        }
    }

    /// Declare a symbol in the active lexical scope and register its O(1) declaration anchor.
    fn declare(
        &mut self,
        namespace: NamespaceId,
        node: SqlNode,
        name: &FoldedName,
        kind: SqlBindingKind,
    ) {
        let RecordLookup::Found(rec) = self.record(node) else {
            return;
        };
        let span = rec.span;
        match self.scope.declare(DeclSpec {
            namespace,
            name: NameText::from(name.0.as_str()),
            kind: NameText::from(<&'static str>::from(kind)),
            decl_span: span,
            node_span: span,
            placement: DeclPlacement::CurrentScope,
        }) {
            DeclOutcome::Primary(_) => {
                self.anchors.extend([(span, node)]);
            }
            DeclOutcome::Redeclared(_) => {}
        }
    }

    /// Walk `node` in lexical SQL evaluation order, feeding `self.scope`.
    fn walk_node(&mut self, node: SqlNode) {
        let RecordLookup::Found(&rec) = self.record(node) else {
            return;
        };
        match rec.kind {
            Node::Query => self.walk_query(node),
            Node::Select => self.walk_select(node),
            Node::TableRef => {
                self.resolve_table_ref(node);
                self.walk_children(node);
            }
            Node::ColumnRef | Node::Wildcard => self.resolve_qualified_ref(node),
            Node::Script
            | Node::WithClause
            | Node::Cte
            | Node::SelectItem
            | Node::SetOperation
            | Node::Values
            | Node::FromClause
            | Node::TableWithJoins
            | Node::DerivedTable
            | Node::Join
            | Node::JoinOn
            | Node::JoinUsing
            | Node::WhereClause
            | Node::GroupByClause
            | Node::HavingClause
            | Node::OrderByClause
            | Node::OrderByItem
            | Node::LimitClause
            | Node::OffsetClause
            | Node::TableAlias
            | Node::ColumnAlias
            | Node::InsertStmt
            | Node::UpdateStmt
            | Node::DeleteStmt
            | Node::CreateTableStmt
            | Node::CreateViewStmt
            | Node::AlterTableStmt
            | Node::OtherStmt
            | Node::BinaryExpr
            | Node::UnaryExpr
            | Node::IsNullExpr
            | Node::BetweenExpr
            | Node::InListExpr
            | Node::InSubqueryExpr
            | Node::ExistsExpr
            | Node::CaseExpr
            | Node::WhenBranch
            | Node::ElseBranch
            | Node::CastExpr
            | Node::FunctionCall
            | Node::WindowSpec
            | Node::SubqueryExpr
            | Node::NestedExpr
            | Node::DataType
            | Node::NumberLit
            | Node::StringLit
            | Node::BooleanLit
            | Node::NullLit
            | Node::OtherExpr => self.walk_children(node),
        }
    }

    /// Walk every direct child of `node` in source order.
    fn walk_children(&mut self, node: SqlNode) {
        let mut cursor = match self.record(node) {
            RecordLookup::Found(rec) => rec.first_child,
            RecordLookup::Absent => NodeLink::None,
        };
        while let NodeLink::Node(child) = cursor {
            let next = match self.record(child) {
                RecordLookup::Found(rec) => rec.next_sibling,
                RecordLookup::Absent => NodeLink::None,
            };
            self.walk_node(child);
            cursor = next;
        }
    }

    /// Walk a `Query`, introducing a lexical CTE scope when a `WITH` clause is present.
    fn walk_query(&mut self, query: SqlNode) {
        let mut with_node = NodeLink::None;
        let mut cursor = match self.record(query) {
            RecordLookup::Found(rec) => rec.first_child,
            RecordLookup::Absent => NodeLink::None,
        };
        while let NodeLink::Node(child) = cursor {
            let RecordLookup::Found(rec) = self.record(child) else {
                break;
            };
            if rec.kind == Node::WithClause {
                with_node = NodeLink::Node(child);
                break;
            }
            cursor = rec.next_sibling;
        }

        if let NodeLink::Node(with_id) = with_node {
            let saved = self.enter_scope(with_id);
            self.cte_names.push(HashSet::new());
            self.walk_with_clause(with_id);
            self.walk_query_body(query);
            drop(self.cte_names.pop());
            self.exit_scope(saved);
        } else {
            self.walk_query_body(query);
        }
    }

    /// Walk all non-`WithClause` children of a `Query`.
    fn walk_query_body(&mut self, query: SqlNode) {
        let mut cursor = match self.record(query) {
            RecordLookup::Found(rec) => rec.first_child,
            RecordLookup::Absent => NodeLink::None,
        };
        while let NodeLink::Node(child) = cursor {
            let RecordLookup::Found(rec) = self.record(child) else {
                break;
            };
            let next = rec.next_sibling;
            if rec.kind != Node::WithClause {
                self.walk_node(child);
            }
            cursor = next;
        }
    }

    /// Register each CTE sequentially so later CTEs and the query body resolve earlier CTEs.
    fn walk_with_clause(&mut self, with_id: SqlNode) {
        let mut cursor = match self.record(with_id) {
            RecordLookup::Found(rec) => rec.first_child,
            RecordLookup::Absent => NodeLink::None,
        };
        while let NodeLink::Node(cte) = cursor {
            let RecordLookup::Found(rec) = self.record(cte) else {
                break;
            };
            let next = rec.next_sibling;
            if rec.kind == Node::Cte {
                if let NameLookup::Found(key) = self.folded_name(cte) {
                    self.declare(CTE_NAMESPACE, cte, &key, SqlBindingKind::Cte);
                    if let Some(frame) = self.cte_names.last_mut() {
                        frame.extend([key]);
                    }
                }
                self.walk_children(cte);
            }
            cursor = next;
        }
    }

    /// Walk a `Select`, registering all `FROM`/`JOIN` table sources before walking projection and clauses.
    fn walk_select(&mut self, select: SqlNode) {
        let mut from_node = NodeLink::None;
        let mut cursor = match self.record(select) {
            RecordLookup::Found(rec) => rec.first_child,
            RecordLookup::Absent => NodeLink::None,
        };
        while let NodeLink::Node(child) = cursor {
            let RecordLookup::Found(rec) = self.record(child) else {
                break;
            };
            if rec.kind == Node::FromClause {
                from_node = NodeLink::Node(child);
                break;
            }
            cursor = rec.next_sibling;
        }

        let saved = self.enter_scope(select);
        self.from_depth = FromScopeDepth(self.from_depth.0.saturating_add(1_usize));
        if let NodeLink::Node(from_id) = from_node {
            self.collect_from_sources(from_id);
        }
        self.walk_children(select);
        self.from_depth = FromScopeDepth(self.from_depth.0.saturating_sub(1_usize));
        self.exit_scope(saved);
    }

    /// Register every direct table source and joined table source in `from_id`.
    fn collect_from_sources(&mut self, from_id: SqlNode) {
        let mut twj_cursor = match self.record(from_id) {
            RecordLookup::Found(rec) => rec.first_child,
            RecordLookup::Absent => NodeLink::None,
        };
        while let NodeLink::Node(twj) = twj_cursor {
            let RecordLookup::Found(twj_rec) = self.record(twj) else {
                break;
            };
            let next_twj = twj_rec.next_sibling;
            let mut item_cursor = twj_rec.first_child;
            while let NodeLink::Node(item) = item_cursor {
                let RecordLookup::Found(item_rec) = self.record(item) else {
                    break;
                };
                let next_item = item_rec.next_sibling;
                if matches!(item_rec.kind, Node::TableRef | Node::DerivedTable) {
                    self.register_table_factor(item);
                } else if item_rec.kind == Node::Join {
                    self.register_join_relation(item);
                } else {
                    // Other table-with-joins children introduce no FROM binding.
                }
                item_cursor = next_item;
            }
            twj_cursor = next_twj;
        }
    }

    /// Find the relation child of a `Join` node and register it into the active `SELECT` scope.
    fn register_join_relation(&mut self, join: SqlNode) {
        let mut cursor = match self.record(join) {
            RecordLookup::Found(rec) => rec.first_child,
            RecordLookup::Absent => NodeLink::None,
        };
        while let NodeLink::Node(child) = cursor {
            let RecordLookup::Found(rec) = self.record(child) else {
                break;
            };
            let next = rec.next_sibling;
            if matches!(rec.kind, Node::TableRef | Node::DerivedTable) {
                self.register_table_factor(child);
                break;
            }
            cursor = next;
        }
    }

    /// Register one `TableRef` or `DerivedTable` (and its `TableAlias` when present).
    fn register_table_factor(&mut self, factor: SqlNode) {
        let mut alias_node = NodeLink::None;
        let mut cursor = match self.record(factor) {
            RecordLookup::Found(rec) => rec.first_child,
            RecordLookup::Absent => NodeLink::None,
        };
        while let NodeLink::Node(child) = cursor {
            let RecordLookup::Found(rec) = self.record(child) else {
                break;
            };
            if rec.kind == Node::TableAlias {
                alias_node = NodeLink::Node(child);
                break;
            }
            cursor = rec.next_sibling;
        }

        let (decl_node, kind, binding_name) = if let NodeLink::Node(alias_id) = alias_node {
            (
                alias_id,
                SqlBindingKind::TableAlias,
                self.folded_name(alias_id),
            )
        } else {
            (factor, SqlBindingKind::Table, self.folded_name(factor))
        };

        if let NameLookup::Found(key) = binding_name {
            self.declare(TABLE_NAMESPACE, decl_node, &key, kind);
        }
    }

    /// Resolve a `TableRef` against enclosing CTE declarations.
    fn resolve_table_ref(&mut self, table_ref: SqlNode) {
        if matches!(self.folded_qualified(table_ref), NameLookup::Found(_)) {
            return;
        }
        let NameLookup::Found(name) = self.folded_name(table_ref) else {
            return;
        };
        if !self.cte_names.iter().rev().any(|frame| frame.contains(&name)) {
            return;
        }
        let RecordLookup::Found(rec) = self.record(table_ref) else {
            return;
        };
        match self.scope.record_ref(RefSpec {
            namespace: CTE_NAMESPACE,
            name: NameText::from(name.0.as_str()),
            span: rec.span,
            access: BindingAccess::Read,
            builtin: BuiltinStatus::User,
        }) {
            SymbolResolution::Symbol(_) | SymbolResolution::Builtin | SymbolResolution::Unbound => {
            }
        }
    }

    /// Resolve a qualified `ColumnRef` (`t.col`) or `Wildcard` (`t.*`) against enclosing FROM scopes.
    fn resolve_qualified_ref(&mut self, ref_node: SqlNode) {
        if self.from_depth.0 == 0_usize {
            return;
        }
        let NameLookup::Found(qual) = self.folded_qualified(ref_node) else {
            return;
        };
        let Some(table_qual) = qual.0.rsplit('.').nth(1_usize) else {
            return;
        };
        let RecordLookup::Found(rec) = self.record(ref_node) else {
            return;
        };
        match self.scope.record_ref(RefSpec {
            namespace: TABLE_NAMESPACE,
            name: NameText::from(table_qual),
            span: rec.span,
            access: BindingAccess::Read,
            builtin: BuiltinStatus::User,
        }) {
            SymbolResolution::Symbol(_) | SymbolResolution::Builtin | SymbolResolution::Unbound => {
            }
        }
    }
}
