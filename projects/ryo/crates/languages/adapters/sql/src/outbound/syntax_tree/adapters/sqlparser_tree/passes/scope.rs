//! Lazy pure SQL lexical scoping for CTEs, FROM/JOIN table sources, and qualified references
//! backed by the shared `LexicalScopeServicePort`.

use super::super::types::{
    DecodedLookup, FoldedName, FromScopeDepth, NameLookup, NodeLink, RecordLookup, SqlBindingKind,
    SqlBindings, SqlNode, SqlNodeRecord, SqlSlice, SynthScopeSeq,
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

/// Copy `raw` into a lowercased ASCII `FoldedName` in place without intermediate case-fold allocation.
fn fold_ascii_lowercase(raw: &str) -> FoldedName {
    let mut out = String::with_capacity(raw.len());
    out.push_str(raw);
    out.make_ascii_lowercase();
    FoldedName(out)
}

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
    cte_stack: Vec<FoldedName>,
    /// Saved `cte_stack.len()` marks for each active `WITH` scope frame.
    cte_marks: Vec<usize>,
    /// Reference counts of active CTE names for O(1) visibility checks.
    cte_counts: FxHashMap<FoldedName, usize>,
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
        from_depth: FromScopeDepth(0_usize),
    };
    if !nodes.is_empty() {
        walker.walk_root(SqlNode(0_u32));
    }
    SqlBindings {
        scope: walker.scope,
        anchors: walker.anchors,
    }
}

/// Explicit heap-allocated work item for iterative SQL lexical scope traversal.
enum WalkStep {
    /// Visit one `SqlNode` in lexical SQL evaluation order.
    Node(SqlNode),
    /// Declare one `Cte` node and schedule its children before subsequent CTEs.
    Cte(SqlNode),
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

impl<S> ScopeWalker<'_, S>
where
    S: LexicalScopeServicePort,
{
    /// Retrieve a node record by `SqlNode`.
    fn record(&self, node: SqlNode) -> RecordLookup<'_> {
        match self
            .nodes
            .get(usize::try_from(node.0).unwrap_or(usize::MAX))
        {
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
            NameLookup::Found(fold_ascii_lowercase(slice.0))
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
            NameLookup::Found(fold_ascii_lowercase(slice.0))
        }
    }

    /// Record a visible CTE name in the active `WITH` frame with O(1) reference counting.
    fn push_cte_name(&mut self, key: FoldedName) {
        if let Some(count) = self.cte_counts.get_mut(&key) {
            *count = count.saturating_add(1_usize);
        } else {
            let prev = self.cte_counts.insert(key.clone(), 1_usize);
            debug_assert!(prev.is_none(), "absent CTE key checked before insert");
        }
        self.cte_stack.push(key);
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

    /// Iteratively walk `root` in lexical SQL evaluation order, feeding `self.scope`.
    fn walk_root(&mut self, root: SqlNode) {
        let mut stack = vec![WalkStep::Node(root)];
        while let Some(step) = stack.pop() {
            match step {
                WalkStep::Node(node) => self.step_node(&mut stack, node),
                WalkStep::Cte(cte) => self.step_cte(&mut stack, cte),
                WalkStep::ExitWith(saved) => {
                    self.pop_cte_frame();
                    self.exit_scope(saved);
                }
                WalkStep::ExitSelect(saved) => {
                    self.from_depth = FromScopeDepth(self.from_depth.0.saturating_sub(1_usize));
                    self.exit_scope(saved);
                }
            }
        }
    }

    /// Dispatch one `SqlNode` during iterative traversal.
    fn step_node(&mut self, stack: &mut Vec<WalkStep>, node: SqlNode) {
        let RecordLookup::Found(&rec) = self.record(node) else {
            return;
        };
        match rec.kind {
            Node::Query => self.step_query(stack, node),
            Node::Select => self.step_select(stack, node),
            Node::TableRef => {
                self.resolve_table_ref(node);
                self.push_children_rev(stack, node);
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
            | Node::OtherExpr => self.push_children_rev(stack, node),
        }
    }

    /// Push every direct child of `node` in reverse source order so LIFO visits source order.
    fn push_children_rev(&self, stack: &mut Vec<WalkStep>, node: SqlNode) {
        let mut cursor = match self.record(node) {
            RecordLookup::Found(rec) => rec.last_child,
            RecordLookup::Absent => NodeLink::None,
        };
        while let NodeLink::Node(child) = cursor {
            let prev = match self.record(child) {
                RecordLookup::Found(rec) => rec.prev_sibling,
                RecordLookup::Absent => NodeLink::None,
            };
            stack.push(WalkStep::Node(child));
            cursor = prev;
        }
    }

    /// Enter a `Query`, introducing a lexical CTE scope when a `WITH` clause is present.
    fn step_query(&mut self, stack: &mut Vec<WalkStep>, query: SqlNode) {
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
            self.cte_marks.push(self.cte_stack.len());
            stack.push(WalkStep::ExitWith(saved));
            self.push_query_body_rev(stack, query);
            self.push_with_ctes_rev(stack, with_id);
        } else {
            self.push_query_body_rev(stack, query);
        }
    }

    /// Push all non-`WithClause` children of a `Query` in reverse source order.
    fn push_query_body_rev(&self, stack: &mut Vec<WalkStep>, query: SqlNode) {
        let mut cursor = match self.record(query) {
            RecordLookup::Found(rec) => rec.last_child,
            RecordLookup::Absent => NodeLink::None,
        };
        while let NodeLink::Node(child) = cursor {
            let RecordLookup::Found(rec) = self.record(child) else {
                break;
            };
            let prev = rec.prev_sibling;
            if rec.kind != Node::WithClause {
                stack.push(WalkStep::Node(child));
            }
            cursor = prev;
        }
    }

    /// Push all `Cte` children of `with_id` in reverse source order so each registers sequentially.
    fn push_with_ctes_rev(&self, stack: &mut Vec<WalkStep>, with_id: SqlNode) {
        let mut cursor = match self.record(with_id) {
            RecordLookup::Found(rec) => rec.last_child,
            RecordLookup::Absent => NodeLink::None,
        };
        while let NodeLink::Node(cte) = cursor {
            let RecordLookup::Found(rec) = self.record(cte) else {
                break;
            };
            let prev = rec.prev_sibling;
            if rec.kind == Node::Cte {
                stack.push(WalkStep::Cte(cte));
            }
            cursor = prev;
        }
    }

    /// Declare one CTE in the active `WITH` frame and push its children onto `stack`.
    fn step_cte(&mut self, stack: &mut Vec<WalkStep>, cte: SqlNode) {
        if let NameLookup::Found(key) = self.folded_name(cte) {
            self.declare(CTE_NAMESPACE, cte, &key, SqlBindingKind::Cte);
            self.push_cte_name(key);
        }
        self.push_children_rev(stack, cte);
    }

    /// Enter a `Select`, registering all `FROM`/`JOIN` table sources before walking projection and clauses.
    fn step_select(&mut self, stack: &mut Vec<WalkStep>, select: SqlNode) {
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
        stack.push(WalkStep::ExitSelect(saved));
        self.push_children_rev(stack, select);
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
            self.register_twj_items(twj_rec.first_child);
            twj_cursor = next_twj;
        }
    }

    /// Register every table factor or joined relation inside one `TableWithJoins` node.
    fn register_twj_items(&mut self, first_item: NodeLink) {
        let mut item_cursor = first_item;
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
        if !self.cte_counts.contains_key(&name) {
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
