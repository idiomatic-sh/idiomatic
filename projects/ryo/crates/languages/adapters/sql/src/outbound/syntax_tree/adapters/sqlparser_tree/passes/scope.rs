//! Lazy pure SQL lexical scoping for CTEs, FROM/JOIN table sources, and qualified references
//! backed by the shared `LexicalScopeServicePort`.

use super::super::types::{
    DecodedLookup, FromScopeDepth, NodeLink, SqlBindingKind, SqlBindings, SqlNode, SqlNodeRecord,
    SqlSlice, SynthScopeSeq,
};
use super::facts;
use crate::domain::nodes::types::Node;
use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};
use ryo_language::walk::concepts::lexical_scope::interface::LexicalScopeServicePort;
use ryo_language::walk::concepts::lexical_scope::schema::{
    BuiltinStatus, DeclOutcome, DeclPlacement, DeclSpec, LexicalScopeId, NamespaceId, RefSpec,
    SymbolResolution,
};
use ryo_language::walk::concepts::syntax_stream::schema::BindingAccess;
use ryo_language::{ByteSpan, NameText, Offset};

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
    anchors: FxHashMap<ByteSpan, SqlNode>,
    /// Spans already bound to a scope frame (prevents collisions on same-span wrappers/root).
    scope_spans: FxHashSet<ByteSpan>,
    /// Counter for unique synthetic scope spans when two scope nodes share one byte span.
    synth_scope: SynthScopeSeq,
    /// Flat stack of active CTE names declared across enclosing `WITH` clauses.
    cte_stack: Vec<Box<str>>,
    /// Saved `cte_stack.len()` marks for each active `WITH` scope frame.
    cte_marks: Vec<usize>,
    /// Reference counts of active CTE names for O(1) visibility checks.
    cte_counts: FxHashMap<Box<str>, usize>,
    /// Reusable ASCII-lowercasing scratch buffer avoiding per-node heap allocation.
    fold_buf: String,
    /// Nesting depth inside enclosing `SELECT` scopes.
    from_depth: FromScopeDepth,
}

/// Explicit heap-allocated work item for single-worklist SQL lexical scope traversal.
enum WalkStep {
    /// Visit one `SqlNode` in lexical SQL evaluation order.
    Node(SqlNode),
    /// Walk direct child siblings in forward source order.
    Siblings(NodeLink),
    /// Scan a `Query`'s children for a `WithClause` before scheduling its body.
    QueryScanWith {
        /// Enclosing `Query` node.
        query: SqlNode,
        /// Next direct child to inspect for `Node::WithClause`.
        cursor: NodeLink,
    },
    /// Walk all non-`WithClause` children of a `Query` in forward source order.
    QueryBody(NodeLink),
    /// Walk all `Cte` children of a `WithClause` in forward source order.
    WithCtes(NodeLink),
    /// Declare one `Cte` node and schedule its children before subsequent CTEs.
    Cte(SqlNode),
    /// Scan a `Select`'s children for a `FromClause` before scheduling projection and clauses.
    SelectScanFrom {
        /// Enclosing `Select` node.
        select: SqlNode,
        /// Next direct child to inspect for `Node::FromClause`.
        cursor: NodeLink,
    },
    /// Walk `TableWithJoins` children of a `FromClause`.
    FromTwj(NodeLink),
    /// Walk table factors and joins inside one `TableWithJoins` node.
    FromItem(NodeLink),
    /// Locate the first relation child (`TableRef` or `DerivedTable`) inside a `Join`.
    JoinRelation(NodeLink),
    /// Locate an optional `TableAlias` child under a table factor and declare the FROM binding.
    FactorAlias {
        /// Owning `TableRef` or `DerivedTable` node.
        factor: SqlNode,
        /// Next direct child to inspect for `Node::TableAlias`.
        cursor: NodeLink,
    },
    /// Close a `WITH` clause scope frame and pop its CTE visibility frame.
    ExitWith(LexicalScopeId),
    /// Close a `SELECT` scope frame and decrement `from_depth`.
    ExitSelect(LexicalScopeId),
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

/// Collect SQL lexical scopes, CTE/table bindings, and O(1) declaration anchors lazily.
pub(in super::super) fn collect_bindings<S>(
    scope: S,
    nodes: &[SqlNodeRecord],
    decoded_text: SqlSlice<'_>,
) -> SqlBindings<S>
where
    S: LexicalScopeServicePort,
{
    let mut scope_spans = FxHashSet::with_hasher(FxBuildHasher);
    if let Some(root) = nodes.first() {
        scope_spans.extend([root.span]);
    }
    let mut walker = ScopeWalker {
        nodes,
        decoded_text,
        scope,
        anchors: FxHashMap::with_hasher(FxBuildHasher),
        scope_spans,
        synth_scope: SynthScopeSeq(0_u32),
        cte_stack: Vec::new(),
        cte_marks: Vec::new(),
        cte_counts: FxHashMap::with_hasher(FxBuildHasher),
        fold_buf: String::with_capacity(64_usize),
        from_depth: FromScopeDepth(0_usize),
    };
    if !nodes.is_empty() {
        let mut stack = Vec::with_capacity(64_usize);
        stack.push(WalkStep::Node(SqlNode(0_u32)));
        while let Some(step) = stack.pop() {
            match step {
                WalkStep::Node(node) => walker.step_node(node, &mut stack),
                WalkStep::Siblings(NodeLink::None)
                | WalkStep::QueryBody(NodeLink::None)
                | WalkStep::WithCtes(NodeLink::None)
                | WalkStep::FromTwj(NodeLink::None)
                | WalkStep::FromItem(NodeLink::None)
                | WalkStep::JoinRelation(NodeLink::None) => {}
                WalkStep::Siblings(NodeLink::Node(child)) => {
                    if let Some(rec) = walker
                        .nodes
                        .get(usize::try_from(child.0).unwrap_or(usize::MAX))
                    {
                        stack.push(WalkStep::Siblings(rec.next_sibling));
                    }
                    stack.push(WalkStep::Node(child));
                }
                WalkStep::QueryScanWith { query, cursor } => {
                    walker.step_query_scan(query, cursor, &mut stack);
                }
                WalkStep::QueryBody(NodeLink::Node(child)) => {
                    walker.step_query_body(child, &mut stack);
                }
                WalkStep::WithCtes(NodeLink::Node(cte)) => {
                    walker.step_with_ctes(cte, &mut stack);
                }
                WalkStep::Cte(cte) => {
                    if let Some(&rec) = walker
                        .nodes
                        .get(usize::try_from(cte.0).unwrap_or(usize::MAX))
                    {
                        walker.declare_cte(cte, rec);
                        stack.push(WalkStep::Siblings(rec.first_child));
                    }
                }
                WalkStep::SelectScanFrom { select, cursor } => {
                    walker.step_select_scan(select, cursor, &mut stack);
                }
                WalkStep::FromTwj(NodeLink::Node(twj)) => {
                    if let Some(twj_rec) = walker
                        .nodes
                        .get(usize::try_from(twj.0).unwrap_or(usize::MAX))
                    {
                        stack.push(WalkStep::FromTwj(twj_rec.next_sibling));
                        stack.push(WalkStep::FromItem(twj_rec.first_child));
                    }
                }
                WalkStep::FromItem(NodeLink::Node(item)) => {
                    walker.step_from_item(item, &mut stack);
                }
                WalkStep::JoinRelation(NodeLink::Node(child)) => {
                    walker.step_join_relation(child, &mut stack);
                }
                WalkStep::FactorAlias { factor, cursor } => {
                    walker.step_factor_alias(factor, cursor, &mut stack);
                }
                WalkStep::ExitWith(saved) => {
                    walker.pop_cte_frame();
                    let restored = walker.scope.pop_scope();
                    debug_assert!(restored == saved, "popped scope must restore parent");
                }
                WalkStep::ExitSelect(saved) => {
                    walker.from_depth = FromScopeDepth(walker.from_depth.0.saturating_sub(1_usize));
                    let restored = walker.scope.pop_scope();
                    debug_assert!(restored == saved, "popped scope must restore parent");
                }
            }
        }
    }
    SqlBindings {
        scope: walker.scope,
        anchors: walker.anchors,
    }
}

impl<S> ScopeWalker<'_, S>
where
    S: LexicalScopeServicePort,
{
    /// Dispatch one visited node onto `stack` or resolve table/column references.
    fn step_node(&mut self, node: SqlNode, stack: &mut Vec<WalkStep>) {
        let Some(&rec) = self
            .nodes
            .get(usize::try_from(node.0).unwrap_or(usize::MAX))
        else {
            return;
        };
        match rec.kind {
            Node::Query => stack.push(WalkStep::QueryScanWith {
                query: node,
                cursor: rec.first_child,
            }),
            Node::Select => stack.push(WalkStep::SelectScanFrom {
                select: node,
                cursor: rec.first_child,
            }),
            Node::TableRef => {
                self.resolve_table_ref(rec);
                stack.push(WalkStep::Siblings(rec.first_child));
            }
            Node::ColumnRef | Node::Wildcard => self.resolve_qualified_ref(rec),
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
            | Node::OtherExpr => stack.push(WalkStep::Siblings(rec.first_child)),
        }
    }

    /// Scan `query` children for a leading `WithClause` before scheduling the query body.
    fn step_query_scan(&mut self, query: SqlNode, cursor: NodeLink, stack: &mut Vec<WalkStep>) {
        match cursor {
            NodeLink::Node(child) => {
                let Some(rec) = self
                    .nodes
                    .get(usize::try_from(child.0).unwrap_or(usize::MAX))
                else {
                    return;
                };
                if rec.kind == Node::WithClause {
                    let saved = self.enter_scope(rec.span);
                    self.cte_marks.push(self.cte_stack.len());
                    stack.push(WalkStep::ExitWith(saved));
                    if let Some(q_rec) = self
                        .nodes
                        .get(usize::try_from(query.0).unwrap_or(usize::MAX))
                    {
                        stack.push(WalkStep::QueryBody(q_rec.first_child));
                    }
                    stack.push(WalkStep::WithCtes(rec.first_child));
                } else {
                    stack.push(WalkStep::QueryScanWith {
                        query,
                        cursor: rec.next_sibling,
                    });
                }
            }
            NodeLink::None => {
                if let Some(q_rec) = self
                    .nodes
                    .get(usize::try_from(query.0).unwrap_or(usize::MAX))
                {
                    stack.push(WalkStep::QueryBody(q_rec.first_child));
                }
            }
        }
    }

    /// Scan `select` children for a `FromClause` and open the select's FROM lexical scope.
    fn step_select_scan(&mut self, select: SqlNode, cursor: NodeLink, stack: &mut Vec<WalkStep>) {
        match cursor {
            NodeLink::Node(child) => {
                let Some(rec) = self
                    .nodes
                    .get(usize::try_from(child.0).unwrap_or(usize::MAX))
                else {
                    return;
                };
                if rec.kind == Node::FromClause {
                    let select_span = self
                        .nodes
                        .get(usize::try_from(select.0).unwrap_or(usize::MAX))
                        .map_or(
                            ByteSpan {
                                start: Offset::from(0_u32),
                                end: Offset::from(0_u32),
                            },
                            |sel_rec| sel_rec.span,
                        );
                    let saved = self.enter_scope(select_span);
                    self.from_depth = FromScopeDepth(self.from_depth.0.saturating_add(1_usize));
                    stack.push(WalkStep::ExitSelect(saved));
                    if let Some(s_rec) = self
                        .nodes
                        .get(usize::try_from(select.0).unwrap_or(usize::MAX))
                    {
                        stack.push(WalkStep::Siblings(s_rec.first_child));
                    }
                    stack.push(WalkStep::FromTwj(rec.first_child));
                } else {
                    stack.push(WalkStep::SelectScanFrom {
                        select,
                        cursor: rec.next_sibling,
                    });
                }
            }
            NodeLink::None => {
                if let Some(s_rec) = self
                    .nodes
                    .get(usize::try_from(select.0).unwrap_or(usize::MAX))
                {
                    let saved = self.enter_scope(s_rec.span);
                    self.from_depth = FromScopeDepth(self.from_depth.0.saturating_add(1_usize));
                    stack.push(WalkStep::ExitSelect(saved));
                    stack.push(WalkStep::Siblings(s_rec.first_child));
                }
            }
        }
    }

    /// Advance across non-`WithClause` children of a `Query`.
    fn step_query_body(&self, child: SqlNode, stack: &mut Vec<WalkStep>) {
        if let Some(rec) = self
            .nodes
            .get(usize::try_from(child.0).unwrap_or(usize::MAX))
        {
            stack.push(WalkStep::QueryBody(rec.next_sibling));
            if rec.kind != Node::WithClause {
                stack.push(WalkStep::Node(child));
            }
        }
    }

    /// Advance across `Cte` children inside a `WithClause`.
    fn step_with_ctes(&self, cte: SqlNode, stack: &mut Vec<WalkStep>) {
        if let Some(rec) = self.nodes.get(usize::try_from(cte.0).unwrap_or(usize::MAX)) {
            stack.push(WalkStep::WithCtes(rec.next_sibling));
            if rec.kind == Node::Cte {
                stack.push(WalkStep::Cte(cte));
            }
        }
    }

    /// Advance across a `Join`'s children to locate its target relation factor.
    fn step_join_relation(&self, child: SqlNode, stack: &mut Vec<WalkStep>) {
        if let Some(rec) = self
            .nodes
            .get(usize::try_from(child.0).unwrap_or(usize::MAX))
        {
            if matches!(rec.kind, Node::TableRef | Node::DerivedTable) {
                stack.push(WalkStep::FactorAlias {
                    factor: child,
                    cursor: rec.first_child,
                });
            } else {
                stack.push(WalkStep::JoinRelation(rec.next_sibling));
            }
        }
    }

    /// Inspect one child inside `TableWithJoins` to register its relation or join target.
    fn step_from_item(&self, item: SqlNode, stack: &mut Vec<WalkStep>) {
        let Some(item_rec) = self
            .nodes
            .get(usize::try_from(item.0).unwrap_or(usize::MAX))
        else {
            return;
        };
        stack.push(WalkStep::FromItem(item_rec.next_sibling));
        if matches!(item_rec.kind, Node::TableRef | Node::DerivedTable) {
            stack.push(WalkStep::FactorAlias {
                factor: item,
                cursor: item_rec.first_child,
            });
        } else if item_rec.kind == Node::Join {
            stack.push(WalkStep::JoinRelation(item_rec.first_child));
        } else {
            // Other table-with-joins children introduce no FROM binding.
        }
    }

    /// Scan children of a table factor for a `TableAlias` or fall back to declaring the table name.
    fn step_factor_alias(&mut self, factor: SqlNode, cursor: NodeLink, stack: &mut Vec<WalkStep>) {
        match cursor {
            NodeLink::Node(child) => {
                if let Some(&rec) = self
                    .nodes
                    .get(usize::try_from(child.0).unwrap_or(usize::MAX))
                {
                    if rec.kind == Node::TableAlias {
                        self.declare_from_binding(child, rec, SqlBindingKind::TableAlias);
                    } else {
                        stack.push(WalkStep::FactorAlias {
                            factor,
                            cursor: rec.next_sibling,
                        });
                    }
                }
            }
            NodeLink::None => {
                if let Some(&rec) = self
                    .nodes
                    .get(usize::try_from(factor.0).unwrap_or(usize::MAX))
                {
                    self.declare_from_binding(factor, rec, SqlBindingKind::Table);
                }
            }
        }
    }

    /// Push a new lexical scope frame anchored at `raw_span` and return the enclosing scope id.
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
        saved
    }

    /// Close the innermost `WITH` frame and decrement visibility counts for its CTE names.
    fn pop_cte_frame(&mut self) {
        let Some(mark) = self.cte_marks.pop() else {
            return;
        };
        for name in self.cte_stack.drain(mark..) {
            let remove = if let Some(count) = self.cte_counts.get_mut(&name) {
                *count = count.saturating_sub(1_usize);
                *count == 0_usize
            } else {
                false
            };
            if remove {
                let removed = self.cte_counts.remove(&name);
                debug_assert_eq!(removed, Some(0_usize), "popped CTE count should reach zero");
            }
        }
    }

    /// Declare one `Cte` node in the active `WITH` frame and track its visibility count.
    fn declare_cte(&mut self, cte: SqlNode, rec: SqlNodeRecord) {
        let DecodedLookup::Found(slice) = facts::decoded_slice(rec.name, self.decoded_text) else {
            return;
        };
        if slice.0.is_empty() {
            return;
        }
        self.fold_buf.clear();
        if self.fold_buf.capacity() > 256_usize {
            self.fold_buf.shrink_to(256_usize);
        }
        self.fold_buf.push_str(slice.0);
        self.fold_buf.make_ascii_lowercase();
        let key: Box<str> = Box::from(self.fold_buf.as_str());
        match self.scope.declare(DeclSpec {
            namespace: CTE_NAMESPACE,
            name: NameText::from(key.as_ref()),
            kind: NameText::from(<&'static str>::from(SqlBindingKind::Cte)),
            decl_span: rec.span,
            node_span: rec.span,
            placement: DeclPlacement::CurrentScope,
        }) {
            DeclOutcome::Primary(_) => {
                self.anchors.extend([(rec.span, cte)]);
            }
            DeclOutcome::Redeclared(_) => {}
        }
        if let Some(count) = self.cte_counts.get_mut(key.as_ref()) {
            *count = count.saturating_add(1_usize);
        } else {
            let prev = self.cte_counts.insert(Box::from(key.as_ref()), 1_usize);
            debug_assert!(prev.is_none(), "absent CTE key checked before insert");
        }
        self.cte_stack.push(key);
    }

    /// Declare one `Table` or `TableAlias` binding in the active `SELECT` scope.
    fn declare_from_binding(&mut self, node: SqlNode, rec: SqlNodeRecord, kind: SqlBindingKind) {
        let DecodedLookup::Found(slice) = facts::decoded_slice(rec.name, self.decoded_text) else {
            return;
        };
        if slice.0.is_empty() {
            return;
        }
        self.fold_buf.clear();
        if self.fold_buf.capacity() > 256_usize {
            self.fold_buf.shrink_to(256_usize);
        }
        self.fold_buf.push_str(slice.0);
        self.fold_buf.make_ascii_lowercase();
        match self.scope.declare(DeclSpec {
            namespace: TABLE_NAMESPACE,
            name: NameText::from(self.fold_buf.as_str()),
            kind: NameText::from(<&'static str>::from(kind)),
            decl_span: rec.span,
            node_span: rec.span,
            placement: DeclPlacement::CurrentScope,
        }) {
            DeclOutcome::Primary(_) => {
                self.anchors.extend([(rec.span, node)]);
            }
            DeclOutcome::Redeclared(_) => {}
        }
    }

    /// Resolve a `TableRef` against enclosing CTE declarations.
    fn resolve_table_ref(&mut self, rec: SqlNodeRecord) {
        if let DecodedLookup::Found(qual) = facts::decoded_slice(rec.qualified, self.decoded_text)
            && !qual.0.is_empty()
        {
            return;
        }
        let DecodedLookup::Found(name) = facts::decoded_slice(rec.name, self.decoded_text) else {
            return;
        };
        if name.0.is_empty() {
            return;
        }
        self.fold_buf.clear();
        if self.fold_buf.capacity() > 256_usize {
            self.fold_buf.shrink_to(256_usize);
        }
        self.fold_buf.push_str(name.0);
        self.fold_buf.make_ascii_lowercase();
        if !self.cte_counts.contains_key(self.fold_buf.as_str()) {
            return;
        }
        match self.scope.record_ref(RefSpec {
            namespace: CTE_NAMESPACE,
            name: NameText::from(self.fold_buf.as_str()),
            span: rec.span,
            access: BindingAccess::Read,
            builtin: BuiltinStatus::User,
        }) {
            SymbolResolution::Symbol(_) | SymbolResolution::Builtin | SymbolResolution::Unbound => {
            }
        }
    }

    /// Resolve a qualified `ColumnRef` (`t.col`) or `Wildcard` (`t.*`) against enclosing FROM scopes.
    fn resolve_qualified_ref(&mut self, rec: SqlNodeRecord) {
        if self.from_depth.0 == 0_usize {
            return;
        }
        let DecodedLookup::Found(qual) = facts::decoded_slice(rec.qualified, self.decoded_text)
        else {
            return;
        };
        if qual.0.is_empty() {
            return;
        }
        self.fold_buf.clear();
        if self.fold_buf.capacity() > 256_usize {
            self.fold_buf.shrink_to(256_usize);
        }
        self.fold_buf.push_str(qual.0);
        self.fold_buf.make_ascii_lowercase();
        let Some(table_qual) = self.fold_buf.rsplit('.').nth(1_usize) else {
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
