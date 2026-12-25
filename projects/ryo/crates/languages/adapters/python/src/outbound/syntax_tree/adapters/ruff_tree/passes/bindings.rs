//! Lazy Python LEGB lexical scope and binding table for `ruff_tree`.
//!
//! Answers pure language-neutral `Binding*` and `ScopeId` properties without leaking
//! any linter-specific policy into the adapter.

use super::super::schemas::nfkc_ident;
use crate::domain::qualification::constants::BUILTINS;
use ruff_python_ast::visitor::{Visitor, walk_arguments, walk_body, walk_expr, walk_stmt};
use ruff_python_ast::{
    AnyNodeRef, ExceptHandler, Expr, ExprContext, Mod, Parameters, Pattern, Stmt, TypeParam,
    TypeParams,
};
use ruff_text_size::Ranged as _;
use ryo_language::walk::concepts::syntax_stream::schema::{
    BindingAccess, BindingState, SyntaxItem, SyntaxItemKey, SyntaxValue,
};
use ryo_language::{ByteSpan, Flag, Offset, SyntaxProperty};
use std::collections::HashMap;

/// Primary declaration item key in `BindingDeclaration`.
const PRIMARY: &str = "primary";
/// Additional redeclaration item key in `BindingDeclaration`.
const ADDITIONAL: &str = "additional";

/// Lexical scope kind controlling `CPython` LEGB visibility.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ScopeKind {
    /// Module root scope.
    Module,
    /// Function or lambda scope.
    Function,
    /// Class body scope (skipped by nested scopes per LEGB).
    Class,
    /// Comprehension scope (skipped as walrus `:=` target per PEP 572).
    Comprehension,
    /// PEP 695 type-parameter scope.
    TypeParam,
}

/// One declared lexical symbol in a Python module.
struct SymbolRecord {
    /// Primary declaration span (start offset serves as `BindingId`).
    primary: ByteSpan,
    /// Additional redeclaration spans in the same lexical scope.
    additional: Vec<ByteSpan>,
    /// Canonical declaration kind label.
    kind: &'static str,
    /// Owning lexical scope ordinal.
    scope_id: usize,
    /// Total resolved read occurrences.
    reads: i64,
    /// Total resolved write/rebind occurrences after primary declaration.
    writes: i64,
}

/// Directive override inside one lexical scope frame.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ScopeDirective {
    /// `global name` routes lookup/writes directly to module scope.
    Global,
    /// `nonlocal name` routes lookup/writes to enclosing non-module function scope.
    Nonlocal,
}

/// One lexical scope frame in the built scope arena.
struct ScopeFrame {
    /// Kind of this lexical scope.
    kind: ScopeKind,
    /// Parent lexical scope index (`None` for module root).
    parent: Option<usize>,
    /// Nesting depth (`0` for module root).
    depth: i64,
    /// Declared symbols owned directly by this scope (keyed by NFKC identifier).
    symbols: HashMap<Box<str>, usize>,
    /// `global` / `nonlocal` directives declared in this scope.
    directives: HashMap<Box<str>, ScopeDirective>,
}

/// One recorded binding occurrence attached to an AST span.
#[derive(Clone, Copy)]
struct Occurrence {
    /// Resolved symbol index (`None` when unbound/builtin).
    symbol: Option<usize>,
    /// Unbound classification (`Raised` = builtin, `Lowered` = unbound).
    builtin: Flag,
    /// Access mode at this occurrence.
    access: BindingAccess,
}

/// Lazily constructed per-file Python lexical binding and scope table.
pub(in super::super) struct PyBindings {
    /// All lexical scopes in preorder creation order.
    scopes: Vec<ScopeFrame>,
    /// All declared symbols in the module.
    symbols: Vec<SymbolRecord>,
    /// Binding occurrences indexed by `(start, end)` byte span.
    occurrences: HashMap<(u32, u32), Occurrence>,
    /// Owning lexical scope id indexed by `(start, end)` byte span.
    node_scopes: HashMap<(u32, u32), usize>,
}

impl PyBindings {
    /// Build the complete LEGB binding table for one parsed Python module.
    pub(in super::super) fn build(module: &Mod) -> Self {
        let mut builder = BindingsBuilder {
            scopes: vec![ScopeFrame {
                kind: ScopeKind::Module,
                parent: None,
                depth: 0,
                symbols: HashMap::new(),
                directives: HashMap::new(),
            }],
            symbols: Vec::new(),
            occurrences: HashMap::new(),
            node_scopes: HashMap::new(),
            current_scope: 0,
        };
        match module {
            Mod::Module(body) => {
                builder.hoist_block(&body.body, 0, Flag::Raised);
                walk_body(&mut builder, &body.body);
            }
            Mod::Expression(expr) => {
                builder.visit_expr(&expr.body);
            }
        }
        Self {
            scopes: builder.scopes,
            symbols: builder.symbols,
            occurrences: builder.occurrences,
            node_scopes: builder.node_scopes,
        }
    }

    /// Answer a `Binding*` or `ScopeId` query for `node`.
    pub(in super::super) fn query(
        &self,
        node: AnyNodeRef<'_>,
        span: ByteSpan,
        property: SyntaxProperty,
    ) -> SyntaxValue {
        let key = (u32::from(span.start), u32::from(span.end));
        if property == SyntaxProperty::ScopeId {
            return self
                .node_scopes
                .get(&key)
                .and_then(|&sid| i64::try_from(sid).ok())
                .map_or(SyntaxValue::Absent, |val| SyntaxValue::Number(val.into()));
        }
        let Some(&occ) = self.occurrences.get(&key) else {
            return SyntaxValue::Absent;
        };
        if property == SyntaxProperty::BindingAccess {
            return SyntaxValue::BindingAccess(occ.access);
        }
        let Some(sym_idx) = occ.symbol else {
            if property == SyntaxProperty::BindingState {
                return SyntaxValue::BindingState(if occ.builtin == Flag::Raised {
                    BindingState::Builtin
                } else {
                    BindingState::Unbound
                });
            }
            return SyntaxValue::Absent;
        };
        let Some(sym) = self.symbols.get(sym_idx) else {
            return SyntaxValue::Absent;
        };
        if property == SyntaxProperty::BindingId {
            return SyntaxValue::Number(i64::from(u32::from(sym.primary.start)).into());
        }
        if property == SyntaxProperty::BindingKind {
            return SyntaxValue::Text(sym.kind.into());
        }
        if property == SyntaxProperty::BindingState {
            return SyntaxValue::BindingState(if sym.additional.is_empty() {
                BindingState::UniqueDeclaration
            } else {
                BindingState::AlternativeDeclarations
            });
        }
        if property == SyntaxProperty::BindingReads || property == SyntaxProperty::BindingValueReads
        {
            return SyntaxValue::Number(sym.reads.into());
        }
        if property == SyntaxProperty::BindingWrites {
            return SyntaxValue::Number(sym.writes.into());
        }
        if property == SyntaxProperty::BindingDepth {
            return self.scopes.get(sym.scope_id).map_or(
                SyntaxValue::Absent,
                |frame| SyntaxValue::Number(frame.depth.into()),
            );
        }
        if property == SyntaxProperty::BindingDeclaration {
            let mut items = Vec::with_capacity(1 + sym.additional.len());
            items.push(SyntaxItem {
                span: sym.primary,
                key: SyntaxItemKey::Text(PRIMARY.into()),
            });
            for &extra in &sym.additional {
                items.push(SyntaxItem {
                    span: extra,
                    key: SyntaxItemKey::Text(ADDITIONAL.into()),
                });
            }
            return SyntaxValue::Items(items.into_boxed_slice());
        }
        // Check `node` applicability for `BindingTarget` (not yet modeled for Python).
        let _ = node;
        SyntaxValue::Absent
    }
}

/// Convert a Ruff text range into a Ryo `ByteSpan`.
fn span_of(range: ruff_text_size::TextRange) -> ByteSpan {
    ByteSpan {
        start: Offset::from(range.start().to_u32()),
        end: Offset::from(range.end().to_u32()),
    }
}

/// Whether `key` (already NFKC-normalized) is a Python builtin name.
fn is_builtin(key: &str) -> Flag {
    if BUILTINS.binary_search_by_key(&key, |item| item.name.0).is_ok() || key == "WindowsError" {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Stateful AST walker building `PyBindings`.
struct BindingsBuilder {
    /// Arena of lexical scopes.
    scopes: Vec<ScopeFrame>,
    /// Arena of declared symbols.
    symbols: Vec<SymbolRecord>,
    /// Recorded binding occurrences keyed by `(start, end)`.
    occurrences: HashMap<(u32, u32), Occurrence>,
    /// Recorded owning lexical scope id keyed by `(start, end)`.
    node_scopes: HashMap<(u32, u32), usize>,
    /// Active lexical scope index.
    current_scope: usize,
}

impl BindingsBuilder {
    /// Allocate a child lexical scope under `parent`.
    fn push_scope(&mut self, kind: ScopeKind, parent: usize) -> usize {
        let depth = self.scopes.get(parent).map_or(0, |frame| frame.depth + 1);
        let id = self.scopes.len();
        self.scopes.push(ScopeFrame {
            kind,
            parent: Some(parent),
            depth,
            symbols: HashMap::new(),
            directives: HashMap::new(),
        });
        id
    }

    /// Record the active scope id for `range`.
    fn record_scope(&mut self, range: ruff_text_size::TextRange) {
        let _prev = self
            .node_scopes
            .entry((range.start().to_u32(), range.end().to_u32()))
            .or_insert(self.current_scope);
    }

    /// Declare or redeclare `name` at `span` in `scope_id`, respecting `global`/`nonlocal`.
    fn declare(&mut self, scope_id: usize, name: &str, span: ByteSpan, kind: &'static str) -> usize {
        let norm = nfkc_ident(name);
        let key = norm.as_ref();
        let target_scope = self.resolve_write_scope(scope_id, key);
        if let Some(&existing) = self
            .scopes
            .get(target_scope)
            .and_then(|frame| frame.symbols.get(key))
        {
            if let Some(sym) = self.symbols.get_mut(existing)
                && sym.primary != span
                && !sym.additional.contains(&span)
            {
                sym.additional.push(span);
            }
            return existing;
        }
        let id = self.symbols.len();
        self.symbols.push(SymbolRecord {
            primary: span,
            additional: Vec::new(),
            kind,
            scope_id: target_scope,
            reads: 0,
            writes: 0,
        });
        if let Some(frame) = self.scopes.get_mut(target_scope) {
            let _prev = frame
                .symbols
                .insert(norm.into_owned().into_boxed_str(), id);
        }
        id
    }

    /// Determine which lexical scope owns writes to `key` inside `scope_id`.
    fn resolve_write_scope(&self, scope_id: usize, key: &str) -> usize {
        let Some(dir) = self
            .scopes
            .get(scope_id)
            .and_then(|frame| frame.directives.get(key).copied())
        else {
            return scope_id;
        };
        match dir {
            ScopeDirective::Global => 0,
            ScopeDirective::Nonlocal => {
                let mut cur = self.scopes.get(scope_id).and_then(|frame| frame.parent);
                while let Some(sid) = cur {
                    if let Some(frame) = self.scopes.get(sid) {
                        if frame.kind != ScopeKind::Module
                            && frame.kind != ScopeKind::Class
                            && frame.symbols.contains_key(key)
                        {
                            return sid;
                        }
                        cur = frame.parent;
                    } else {
                        break;
                    }
                }
                scope_id
            }
        }
    }

    /// Resolve a reference to `name` from `scope_id` using `CPython` LEGB lookup.
    fn resolve_read(&self, scope_id: usize, name: &str) -> (Option<usize>, Flag) {
        let norm = nfkc_ident(name);
        let key = norm.as_ref();
        let mut cur = Some(scope_id);
        let mut skip_to_global = Flag::Lowered;
        let mut depth_steps = 0_usize;
        while let Some(sid) = cur {
            let Some(frame) = self.scopes.get(sid) else {
                break;
            };
            if skip_to_global == Flag::Raised && frame.kind != ScopeKind::Module {
                cur = frame.parent;
                depth_steps += 1;
                continue;
            }
            if depth_steps > 0 && frame.kind == ScopeKind::Class {
                cur = frame.parent;
                depth_steps += 1;
                continue;
            }
            if let Some(&dir) = frame.directives.get(key) {
                match dir {
                    ScopeDirective::Global => {
                        skip_to_global = Flag::Raised;
                        cur = frame.parent;
                        depth_steps += 1;
                        continue;
                    }
                    ScopeDirective::Nonlocal => {
                        cur = frame.parent;
                        depth_steps += 1;
                        continue;
                    }
                }
            }
            if let Some(&sym) = frame.symbols.get(key) {
                return (Some(sym), Flag::Lowered);
            }
            cur = frame.parent;
            depth_steps += 1;
        }
        (None, is_builtin(key))
    }

    /// Record a declaration occurrence at `range` for `sym`.
    fn record_decl_occ(&mut self, range: ruff_text_size::TextRange, sym: usize) {
        let span = span_of(range);
        let access = if self
            .symbols
            .get(sym)
            .is_some_and(|rec| rec.primary == span)
        {
            BindingAccess::Declaration
        } else {
            if let Some(rec) = self.symbols.get_mut(sym) {
                rec.writes += 1;
            }
            BindingAccess::Write
        };
        let _prev = self.occurrences.insert(
            (range.start().to_u32(), range.end().to_u32()),
            Occurrence {
                symbol: Some(sym),
                builtin: Flag::Lowered,
                access,
            },
        );
        self.record_scope(range);
    }

    /// Collect `global`/`nonlocal` directives and hoist all local bindings in `stmts` into `scope_id`.
    fn hoist_block(&mut self, stmts: &[Stmt], scope_id: usize, is_module: Flag) {
        self.collect_directives(stmts, scope_id);
        self.hoist_stmts(stmts, scope_id, is_module);
    }

    /// Collect `global` / `nonlocal` statements in `stmts` without crossing nested def/class scopes.
    fn collect_directives(&mut self, stmts: &[Stmt], scope_id: usize) {
        for stmt in stmts {
            match stmt {
                Stmt::Global(node) => {
                    for name in &node.names {
                        let key = nfkc_ident(name.as_str()).into_owned().into_boxed_str();
                        if let Some(frame) = self.scopes.get_mut(scope_id) {
                            let _prev = frame.directives.insert(key, ScopeDirective::Global);
                        }
                    }
                }
                Stmt::Nonlocal(node) => {
                    for name in &node.names {
                        let key = nfkc_ident(name.as_str()).into_owned().into_boxed_str();
                        if let Some(frame) = self.scopes.get_mut(scope_id) {
                            let _prev = frame.directives.insert(key, ScopeDirective::Nonlocal);
                        }
                    }
                }
                Stmt::If(node) => {
                    self.collect_directives(&node.body, scope_id);
                    for clause in &node.elif_else_clauses {
                        self.collect_directives(&clause.body, scope_id);
                    }
                }
                Stmt::For(node) => {
                    self.collect_directives(&node.body, scope_id);
                    self.collect_directives(&node.orelse, scope_id);
                }
                Stmt::While(node) => {
                    self.collect_directives(&node.body, scope_id);
                    self.collect_directives(&node.orelse, scope_id);
                }
                Stmt::With(node) => self.collect_directives(&node.body, scope_id),
                Stmt::Try(node) => {
                    self.collect_directives(&node.body, scope_id);
                    for ExceptHandler::ExceptHandler(handler) in &node.handlers {
                        self.collect_directives(&handler.body, scope_id);
                    }
                    self.collect_directives(&node.orelse, scope_id);
                    self.collect_directives(&node.finalbody, scope_id);
                }
                Stmt::Match(node) => {
                    for case in &node.cases {
                        self.collect_directives(&case.body, scope_id);
                    }
                }
                Stmt::FunctionDef(_)
                | Stmt::ClassDef(_)
                | Stmt::Return(_)
                | Stmt::Delete(_)
                | Stmt::TypeAlias(_)
                | Stmt::Assign(_)
                | Stmt::AugAssign(_)
                | Stmt::AnnAssign(_)
                | Stmt::Raise(_)
                | Stmt::Assert(_)
                | Stmt::Import(_)
                | Stmt::ImportFrom(_)
                | Stmt::Expr(_)
                | Stmt::Pass(_)
                | Stmt::Break(_)
                | Stmt::Continue(_)
                | Stmt::IpyEscapeCommand(_) => {}
            }
        }
    }

    /// Hoist all binding declarations in `stmts` into `scope_id`.
    fn hoist_stmts(&mut self, stmts: &[Stmt], scope_id: usize, is_module: Flag) {
        for stmt in stmts {
            match stmt {
                Stmt::FunctionDef(node) => {
                    let _ = self.declare(
                        scope_id,
                        node.name.as_str(),
                        span_of(node.name.range()),
                        "function",
                    );
                }
                Stmt::ClassDef(node) => {
                    let _ = self.declare(
                        scope_id,
                        node.name.as_str(),
                        span_of(node.name.range()),
                        "class",
                    );
                }
                Stmt::Import(node) => {
                    for alias in &node.names {
                        let (local, range) = if let Some(asname) = &alias.asname {
                            (asname.as_str(), asname.range())
                        } else {
                            let head = alias
                                .name
                                .as_str()
                                .split('.')
                                .next()
                                .unwrap_or(alias.name.as_str());
                            (head, alias.name.range())
                        };
                        let _ = self.declare(scope_id, local, span_of(range), "import");
                    }
                }
                Stmt::ImportFrom(node) => {
                    for alias in &node.names {
                        if alias.name.as_str() == "*" {
                            continue;
                        }
                        let (local, range) = if let Some(asname) = &alias.asname {
                            (asname.as_str(), asname.range())
                        } else {
                            (alias.name.as_str(), alias.name.range())
                        };
                        let _ = self.declare(scope_id, local, span_of(range), "import");
                    }
                }
                Stmt::Assign(node) => {
                    for target in &node.targets {
                        self.hoist_target(target, scope_id, "variable");
                    }
                    self.hoist_named_in_expr(&node.value, scope_id);
                }
                Stmt::AnnAssign(node) => {
                    if let Some(val) = &node.value {
                        self.hoist_target(&node.target, scope_id, "variable");
                        self.hoist_named_in_expr(val, scope_id);
                    } else if self
                        .scopes
                        .get(scope_id)
                        .is_some_and(|frame| frame.kind == ScopeKind::Function)
                    {
                        self.hoist_target(&node.target, scope_id, "annotation");
                    }
                }
                Stmt::AugAssign(node) => {
                    self.hoist_target(&node.target, scope_id, "variable");
                    self.hoist_named_in_expr(&node.value, scope_id);
                }
                Stmt::TypeAlias(node) => {
                    self.hoist_target(&node.name, scope_id, "type-alias");
                }
                Stmt::For(node) => {
                    self.hoist_target(&node.target, scope_id, "loop");
                    self.hoist_named_in_expr(&node.iter, scope_id);
                    self.hoist_stmts(&node.body, scope_id, is_module);
                    self.hoist_stmts(&node.orelse, scope_id, is_module);
                }
                Stmt::While(node) => {
                    self.hoist_named_in_expr(&node.test, scope_id);
                    self.hoist_stmts(&node.body, scope_id, is_module);
                    self.hoist_stmts(&node.orelse, scope_id, is_module);
                }
                Stmt::If(node) => {
                    self.hoist_named_in_expr(&node.test, scope_id);
                    self.hoist_stmts(&node.body, scope_id, is_module);
                    for clause in &node.elif_else_clauses {
                        if let Some(test) = &clause.test {
                            self.hoist_named_in_expr(test, scope_id);
                        }
                        self.hoist_stmts(&clause.body, scope_id, is_module);
                    }
                }
                Stmt::With(node) => {
                    for item in &node.items {
                        self.hoist_named_in_expr(&item.context_expr, scope_id);
                        if let Some(vars) = &item.optional_vars {
                            self.hoist_target(vars, scope_id, "variable");
                        }
                    }
                    self.hoist_stmts(&node.body, scope_id, is_module);
                }
                Stmt::Try(node) => {
                    self.hoist_stmts(&node.body, scope_id, is_module);
                    for ExceptHandler::ExceptHandler(handler) in &node.handlers {
                        if let Some(name) = &handler.name {
                            let _ = self.declare(
                                scope_id,
                                name.as_str(),
                                span_of(name.range()),
                                "exception",
                            );
                        }
                        self.hoist_stmts(&handler.body, scope_id, is_module);
                    }
                    self.hoist_stmts(&node.orelse, scope_id, is_module);
                    self.hoist_stmts(&node.finalbody, scope_id, is_module);
                }
                Stmt::Match(node) => {
                    self.hoist_named_in_expr(&node.subject, scope_id);
                    for case in &node.cases {
                        self.hoist_pattern(&case.pattern, scope_id);
                        if let Some(guard) = &case.guard {
                            self.hoist_named_in_expr(guard, scope_id);
                        }
                        self.hoist_stmts(&case.body, scope_id, is_module);
                    }
                }
                Stmt::Return(node) => {
                    if let Some(val) = &node.value {
                        self.hoist_named_in_expr(val, scope_id);
                    }
                }
                Stmt::Expr(node) => self.hoist_named_in_expr(&node.value, scope_id),
                Stmt::Assert(node) => {
                    self.hoist_named_in_expr(&node.test, scope_id);
                    if let Some(msg) = &node.msg {
                        self.hoist_named_in_expr(msg, scope_id);
                    }
                }
                Stmt::Raise(node) => {
                    if let Some(exc) = &node.exc {
                        self.hoist_named_in_expr(exc, scope_id);
                    }
                    if let Some(cause) = &node.cause {
                        self.hoist_named_in_expr(cause, scope_id);
                    }
                }
                Stmt::Delete(node) => {
                    if is_module == Flag::Lowered {
                        for target in &node.targets {
                            self.hoist_target(target, scope_id, "variable");
                        }
                    }
                }
                Stmt::Global(_)
                | Stmt::Nonlocal(_)
                | Stmt::Pass(_)
                | Stmt::Break(_)
                | Stmt::Continue(_)
                | Stmt::IpyEscapeCommand(_) => {}
            }
        }
    }

    /// Hoist assignment target names into `scope_id`.
    fn hoist_target(&mut self, target: &Expr, scope_id: usize, kind: &'static str) {
        if let Expr::Name(name) = target {
            let _ = self.declare(scope_id, name.id.as_str(), span_of(name.range()), kind);
        } else if let Expr::Tuple(tuple) = target {
            for elt in &tuple.elts {
                self.hoist_target(elt, scope_id, kind);
            }
        } else if let Expr::List(list) = target {
            for elt in &list.elts {
                self.hoist_target(elt, scope_id, kind);
            }
        } else if let Expr::Starred(starred) = target {
            self.hoist_target(&starred.value, scope_id, kind);
        } else {
            // Attribute/subscript targets do not introduce a lexical binding.
        }
    }

    /// Hoist pattern bindings from a `match ... case` pattern into `scope_id`.
    fn hoist_pattern(&mut self, pat: &Pattern, scope_id: usize) {
        match pat {
            Pattern::MatchAs(node) => {
                if let Some(name) = &node.name {
                    let _ = self.declare(
                        scope_id,
                        name.as_str(),
                        span_of(name.range()),
                        "variable",
                    );
                }
                if let Some(inner) = &node.pattern {
                    self.hoist_pattern(inner, scope_id);
                }
            }
            Pattern::MatchStar(node) => {
                if let Some(name) = &node.name {
                    let _ = self.declare(
                        scope_id,
                        name.as_str(),
                        span_of(name.range()),
                        "variable",
                    );
                }
            }
            Pattern::MatchSequence(node) => {
                for item in &node.patterns {
                    self.hoist_pattern(item, scope_id);
                }
            }
            Pattern::MatchMapping(node) => {
                for item in &node.patterns {
                    self.hoist_pattern(item, scope_id);
                }
                if let Some(rest) = &node.rest {
                    let _ = self.declare(
                        scope_id,
                        rest.as_str(),
                        span_of(rest.range()),
                        "variable",
                    );
                }
            }
            Pattern::MatchClass(node) => {
                for item in &node.arguments.patterns {
                    self.hoist_pattern(item, scope_id);
                }
                for kw in &node.arguments.keywords {
                    self.hoist_pattern(&kw.pattern, scope_id);
                }
            }
            Pattern::MatchOr(node) => {
                for item in &node.patterns {
                    self.hoist_pattern(item, scope_id);
                }
            }
            Pattern::MatchValue(_) | Pattern::MatchSingleton(_) => {}
        }
    }

    /// Hoist walrus (`:=`) targets inside `expr` into `scope_id` without entering lambdas.
    fn hoist_named_in_expr(&mut self, expr: &Expr, scope_id: usize) {
        struct WalrusCollector<'a> {
            builder: &'a mut BindingsBuilder,
            scope_id: usize,
        }
        impl<'a> Visitor<'a> for WalrusCollector<'_> {
            fn visit_expr(&mut self, expr: &'a Expr) {
                if let Expr::Lambda(_) = expr {
                    return;
                }
                if let Expr::Named(named) = expr {
                    self.builder
                        .hoist_target(&named.target, self.scope_id, "variable");
                }
                walk_expr(self, expr);
            }
        }
        let mut collector = WalrusCollector {
            builder: self,
            scope_id,
        };
        collector.visit_expr(expr);
    }

    /// Bind PEP 695 type parameters into `scope_id` and record declaration occurrences.
    fn bind_type_params(&mut self, params: &TypeParams, scope_id: usize) {
        for param in &params.type_params {
            let (name, range) = match param {
                TypeParam::TypeVar(node) => (node.name.as_str(), node.name.range()),
                TypeParam::TypeVarTuple(node) => (node.name.as_str(), node.name.range()),
                TypeParam::ParamSpec(node) => (node.name.as_str(), node.name.range()),
            };
            let sym = self.declare(scope_id, name, span_of(range), "type-param");
            self.record_decl_occ(range, sym);
        }
    }

    /// Bind function/lambda parameters into `scope_id` and record declaration occurrences.
    fn bind_params(&mut self, params: &Parameters, scope_id: usize) {
        for param in params
            .posonlyargs
            .iter()
            .chain(&params.args)
            .chain(&params.kwonlyargs)
        {
            let range = param.parameter.name.range();
            let sym = self.declare(
                scope_id,
                param.parameter.name.as_str(),
                span_of(range),
                "parameter",
            );
            self.record_decl_occ(range, sym);
            self.record_decl_occ(param.parameter.range(), sym);
        }
        if let Some(vararg) = &params.vararg {
            let range = vararg.name.range();
            let sym = self.declare(scope_id, vararg.name.as_str(), span_of(range), "parameter");
            self.record_decl_occ(range, sym);
            self.record_decl_occ(vararg.range(), sym);
        }
        if let Some(kwarg) = &params.kwarg {
            let range = kwarg.name.range();
            let sym = self.declare(scope_id, kwarg.name.as_str(), span_of(range), "parameter");
            self.record_decl_occ(range, sym);
            self.record_decl_occ(kwarg.range(), sym);
        }
    }

    /// Visit default values and annotations of `params` in the enclosing scope.
    fn visit_param_defaults_and_annotations(&mut self, params: &Parameters) {
        for param in params
            .posonlyargs
            .iter()
            .chain(&params.args)
            .chain(&params.kwonlyargs)
        {
            if let Some(default) = &param.default {
                self.visit_expr(default);
            }
            if let Some(ann) = &param.parameter.annotation {
                self.visit_expr(ann);
            }
        }
        if let Some(vararg) = &params.vararg
            && let Some(ann) = &vararg.annotation
        {
            self.visit_expr(ann);
        }
        if let Some(kwarg) = &params.kwarg
            && let Some(ann) = &kwarg.annotation
        {
            self.visit_expr(ann);
        }
    }

    /// Visit pattern occurrences (both expression values and bound pattern variable names).
    fn visit_pattern_occ(&mut self, pat: &Pattern) {
        self.record_scope(pat.range());
        match pat {
            Pattern::MatchValue(node) => self.visit_expr(&node.value),
            Pattern::MatchSingleton(_) => {}
            Pattern::MatchSequence(node) => {
                for item in &node.patterns {
                    self.visit_pattern_occ(item);
                }
            }
            Pattern::MatchMapping(node) => {
                for key in &node.keys {
                    self.visit_expr(key);
                }
                for item in &node.patterns {
                    self.visit_pattern_occ(item);
                }
                if let Some(rest) = &node.rest {
                    let sym = self.declare(
                        self.current_scope,
                        rest.as_str(),
                        span_of(rest.range()),
                        "variable",
                    );
                    self.record_decl_occ(rest.range(), sym);
                }
            }
            Pattern::MatchClass(node) => {
                self.visit_expr(&node.cls);
                for item in &node.arguments.patterns {
                    self.visit_pattern_occ(item);
                }
                for kw in &node.arguments.keywords {
                    self.visit_pattern_occ(&kw.pattern);
                }
            }
            Pattern::MatchStar(node) => {
                if let Some(name) = &node.name {
                    let sym = self.declare(
                        self.current_scope,
                        name.as_str(),
                        span_of(name.range()),
                        "variable",
                    );
                    self.record_decl_occ(name.range(), sym);
                }
            }
            Pattern::MatchAs(node) => {
                if let Some(inner) = &node.pattern {
                    self.visit_pattern_occ(inner);
                }
                if let Some(name) = &node.name {
                    let sym = self.declare(
                        self.current_scope,
                        name.as_str(),
                        span_of(name.range()),
                        "variable",
                    );
                    self.record_decl_occ(name.range(), sym);
                }
            }
            Pattern::MatchOr(node) => {
                for item in &node.patterns {
                    self.visit_pattern_occ(item);
                }
            }
        }
    }

    /// Visit a comprehension inside its own lexical scope frame.
    fn visit_comp<'a>(&mut self, generators: &'a [ruff_python_ast::Comprehension], outputs: &[&'a Expr]) {
        let outer = self.current_scope;
        let comp_scope = self.push_scope(ScopeKind::Comprehension, outer);
        for clause in generators {
            self.hoist_target(&clause.target, comp_scope, "comprehension");
        }
        for (idx, clause) in generators.iter().enumerate() {
            if idx == 0 {
                self.current_scope = outer;
                self.visit_expr(&clause.iter);
                self.current_scope = comp_scope;
            } else {
                self.current_scope = comp_scope;
                self.visit_expr(&clause.iter);
            }
            self.visit_expr(&clause.target);
            for cond in &clause.ifs {
                self.visit_expr(cond);
            }
        }
        self.current_scope = comp_scope;
        for output in outputs {
            self.visit_expr(output);
        }
        self.current_scope = outer;
    }
}

impl<'a> Visitor<'a> for BindingsBuilder {
    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        self.record_scope(stmt.range());
        match stmt {
            Stmt::FunctionDef(def) => {
                let outer = self.current_scope;
                let sym = self.declare(outer, def.name.as_str(), span_of(def.name.range()), "function");
                self.record_decl_occ(def.name.range(), sym);
                self.record_decl_occ(def.range(), sym);
                for dec in &def.decorator_list {
                    self.visit_expr(&dec.expression);
                }
                let enclosing_for_body = if let Some(tp) = &def.type_params {
                    let tp_scope = self.push_scope(ScopeKind::TypeParam, outer);
                    self.current_scope = tp_scope;
                    self.bind_type_params(tp, tp_scope);
                    tp_scope
                } else {
                    outer
                };
                self.visit_param_defaults_and_annotations(&def.parameters);
                if let Some(returns) = &def.returns {
                    self.visit_expr(returns);
                }
                let fn_scope = self.push_scope(ScopeKind::Function, enclosing_for_body);
                self.current_scope = fn_scope;
                self.bind_params(&def.parameters, fn_scope);
                self.hoist_block(&def.body, fn_scope, Flag::Lowered);
                walk_body(self, &def.body);
                self.current_scope = outer;
            }
            Stmt::ClassDef(cls) => {
                let outer = self.current_scope;
                let sym = self.declare(outer, cls.name.as_str(), span_of(cls.name.range()), "class");
                self.record_decl_occ(cls.name.range(), sym);
                self.record_decl_occ(cls.range(), sym);
                for dec in &cls.decorator_list {
                    self.visit_expr(&dec.expression);
                }
                let enclosing_for_body = if let Some(tp) = &cls.type_params {
                    let tp_scope = self.push_scope(ScopeKind::TypeParam, outer);
                    self.current_scope = tp_scope;
                    self.bind_type_params(tp, tp_scope);
                    tp_scope
                } else {
                    outer
                };
                if let Some(args) = &cls.arguments {
                    walk_arguments(self, args);
                }
                let cls_scope = self.push_scope(ScopeKind::Class, enclosing_for_body);
                self.current_scope = cls_scope;
                self.hoist_block(&cls.body, cls_scope, Flag::Lowered);
                walk_body(self, &cls.body);
                self.current_scope = outer;
            }
            Stmt::Import(node) => {
                for alias in &node.names {
                    let (local, range) = if let Some(asname) = &alias.asname {
                        (asname.as_str(), asname.range())
                    } else {
                        let head = alias
                            .name
                            .as_str()
                            .split('.')
                            .next()
                            .unwrap_or(alias.name.as_str());
                        (head, alias.name.range())
                    };
                    let sym = self.declare(self.current_scope, local, span_of(range), "import");
                    self.record_decl_occ(range, sym);
                    self.record_decl_occ(alias.range(), sym);
                }
            }
            Stmt::ImportFrom(node) => {
                for alias in &node.names {
                    if alias.name.as_str() == "*" {
                        continue;
                    }
                    let (local, range) = if let Some(asname) = &alias.asname {
                        (asname.as_str(), asname.range())
                    } else {
                        (alias.name.as_str(), alias.name.range())
                    };
                    let sym = self.declare(self.current_scope, local, span_of(range), "import");
                    self.record_decl_occ(range, sym);
                    self.record_decl_occ(alias.range(), sym);
                }
            }
            Stmt::AugAssign(node) => {
                if let Expr::Name(name) = node.target.as_ref() {
                    let (sym, builtin) = self.resolve_read(self.current_scope, name.id.as_str());
                    if let Some(sid) = sym
                        && let Some(rec) = self.symbols.get_mut(sid)
                    {
                        rec.reads += 1;
                        rec.writes += 1;
                    }
                    let _prev = self.occurrences.insert(
                        (name.start().to_u32(), name.end().to_u32()),
                        Occurrence {
                            symbol: sym,
                            builtin,
                            access: BindingAccess::ReadWrite,
                        },
                    );
                    self.record_scope(name.range());
                } else {
                    self.visit_expr(&node.target);
                }
                self.visit_expr(&node.value);
            }
            Stmt::Try(node) => {
                walk_body(self, &node.body);
                for ExceptHandler::ExceptHandler(handler) in &node.handlers {
                    self.record_scope(handler.range());
                    if let Some(ty) = &handler.type_ {
                        self.visit_expr(ty);
                    }
                    if let Some(name) = &handler.name {
                        let sym = self.declare(
                            self.current_scope,
                            name.as_str(),
                            span_of(name.range()),
                            "exception",
                        );
                        self.record_decl_occ(name.range(), sym);
                    }
                    walk_body(self, &handler.body);
                }
                walk_body(self, &node.orelse);
                walk_body(self, &node.finalbody);
            }
            Stmt::Match(node) => {
                self.visit_expr(&node.subject);
                for case in &node.cases {
                    self.visit_pattern_occ(&case.pattern);
                    if let Some(guard) = &case.guard {
                        self.visit_expr(guard);
                    }
                    walk_body(self, &case.body);
                }
            }
            Stmt::TypeAlias(node) => {
                self.visit_expr(&node.name);
                let outer = self.current_scope;
                if let Some(tp) = &node.type_params {
                    let tp_scope = self.push_scope(ScopeKind::TypeParam, outer);
                    self.current_scope = tp_scope;
                    self.bind_type_params(tp, tp_scope);
                }
                self.visit_expr(&node.value);
                self.current_scope = outer;
            }
            Stmt::Global(node) => {
                for name in &node.names {
                    self.record_scope(name.range());
                    let norm = nfkc_ident(name.as_str());
                    let sym = self
                        .scopes
                        .first()
                        .and_then(|frame| frame.symbols.get(norm.as_ref()).copied());
                    let key = (name.start().to_u32(), name.end().to_u32());
                    let _prev = self.occurrences.insert(
                        key,
                        Occurrence {
                            symbol: sym,
                            builtin: Flag::Lowered,
                            access: BindingAccess::Read,
                        },
                    );
                }
            }
            Stmt::Nonlocal(node) => {
                for name in &node.names {
                    self.record_scope(name.range());
                    let norm = nfkc_ident(name.as_str());
                    let mut cur = self
                        .scopes
                        .get(self.current_scope)
                        .and_then(|frame| frame.parent);
                    let mut sym = None;
                    while let Some(sid) = cur {
                        let Some(frame) = self.scopes.get(sid) else {
                            break;
                        };
                        if frame.kind != ScopeKind::Module && frame.kind != ScopeKind::Class {
                            if let Some(&found) = frame.symbols.get(norm.as_ref()) {
                                sym = Some(found);
                                break;
                            }
                        }
                        cur = frame.parent;
                    }
                    let key = (name.start().to_u32(), name.end().to_u32());
                    let _prev = self.occurrences.insert(
                        key,
                        Occurrence {
                            symbol: sym,
                            builtin: Flag::Lowered,
                            access: BindingAccess::Read,
                        },
                    );
                }
            }
            Stmt::AnnAssign(node) => {
                self.visit_expr(&node.annotation);
                if let Some(val) = &node.value {
                    self.visit_expr(val);
                    self.visit_expr(&node.target);
                } else if let Expr::Name(name) = node.target.as_ref() {
                    self.record_scope(name.range());
                    if self
                        .scopes
                        .get(self.current_scope)
                        .is_some_and(|frame| frame.kind == ScopeKind::Function)
                    {
                        let sym = self.declare(
                            self.current_scope,
                            name.id.as_str(),
                            span_of(name.range()),
                            "annotation",
                        );
                        self.record_decl_occ(name.range(), sym);
                    }
                } else {
                    self.visit_expr(&node.target);
                }
            }
            Stmt::Return(_)
            | Stmt::Delete(_)
            | Stmt::Assign(_)
            | Stmt::For(_)
            | Stmt::While(_)
            | Stmt::If(_)
            | Stmt::With(_)
            | Stmt::Raise(_)
            | Stmt::Assert(_)
            | Stmt::Expr(_)
            | Stmt::Pass(_)
            | Stmt::Break(_)
            | Stmt::Continue(_)
            | Stmt::IpyEscapeCommand(_) => walk_stmt(self, stmt),
        }
    }

    fn visit_expr(&mut self, expr: &'a Expr) {
        self.record_scope(expr.range());
        match expr {
            Expr::Name(name) => {
                let key = (name.start().to_u32(), name.end().to_u32());
                match name.ctx {
                    ExprContext::Load => {
                        let (sym, builtin) =
                            self.resolve_read(self.current_scope, name.id.as_str());
                        if let Some(sid) = sym
                            && let Some(rec) = self.symbols.get_mut(sid)
                        {
                            rec.reads += 1;
                        }
                        let _prev = self.occurrences.insert(
                            key,
                            Occurrence {
                                symbol: sym,
                                builtin,
                                access: BindingAccess::Read,
                            },
                        );
                    }
                    ExprContext::Store => {
                        let sym = self.declare(
                            self.current_scope,
                            name.id.as_str(),
                            span_of(name.range()),
                            "variable",
                        );
                        self.record_decl_occ(name.range(), sym);
                    }
                    ExprContext::Del => {
                        let (sym, builtin) =
                            self.resolve_read(self.current_scope, name.id.as_str());
                        if let Some(sid) = sym
                            && let Some(rec) = self.symbols.get_mut(sid)
                        {
                            rec.reads += 1;
                            rec.writes += 1;
                        }
                        let _prev = self.occurrences.insert(
                            key,
                            Occurrence {
                                symbol: sym,
                                builtin,
                                access: BindingAccess::ReadWrite,
                            },
                        );
                    }
                    ExprContext::Invalid => {}
                }
            }
            Expr::Lambda(lam) => {
                let outer = self.current_scope;
                if let Some(params) = &lam.parameters {
                    self.visit_param_defaults_and_annotations(params);
                }
                let lam_scope = self.push_scope(ScopeKind::Function, outer);
                self.current_scope = lam_scope;
                if let Some(params) = &lam.parameters {
                    self.bind_params(params, lam_scope);
                }
                self.hoist_named_in_expr(&lam.body, lam_scope);
                self.visit_expr(&lam.body);
                self.current_scope = outer;
            }
            Expr::ListComp(comp) => self.visit_comp(&comp.generators, &[&comp.elt]),
            Expr::SetComp(comp) => self.visit_comp(&comp.generators, &[&comp.elt]),
            Expr::Generator(comp) => self.visit_comp(&comp.generators, &[&comp.elt]),
            Expr::DictComp(comp) => {
                if let Some(key) = &comp.key {
                    self.visit_comp(&comp.generators, &[key, &comp.value]);
                } else {
                    self.visit_comp(&comp.generators, &[&comp.value]);
                }
            }
            Expr::Named(named) => {
                self.visit_expr(&named.value);
                // PEP 572: walrus target binds into nearest enclosing non-comprehension scope.
                let mut target_scope = self.current_scope;
                while let Some(frame) = self.scopes.get(target_scope) {
                    if frame.kind != ScopeKind::Comprehension {
                        break;
                    }
                    if let Some(parent) = frame.parent {
                        target_scope = parent;
                    } else {
                        break;
                    }
                }
                if let Expr::Name(name) = named.target.as_ref() {
                    let sym = self.declare(
                        target_scope,
                        name.id.as_str(),
                        span_of(name.range()),
                        "variable",
                    );
                    self.record_decl_occ(name.range(), sym);
                } else {
                    self.visit_expr(&named.target);
                }
            }
            Expr::BoolOp(_)
            | Expr::BinOp(_)
            | Expr::UnaryOp(_)
            | Expr::If(_)
            | Expr::Dict(_)
            | Expr::Set(_)
            | Expr::Await(_)
            | Expr::Yield(_)
            | Expr::YieldFrom(_)
            | Expr::Compare(_)
            | Expr::Call(_)
            | Expr::FString(_)
            | Expr::TString(_)
            | Expr::StringLiteral(_)
            | Expr::BytesLiteral(_)
            | Expr::NumberLiteral(_)
            | Expr::BooleanLiteral(_)
            | Expr::NoneLiteral(_)
            | Expr::EllipsisLiteral(_)
            | Expr::Attribute(_)
            | Expr::Subscript(_)
            | Expr::Starred(_)
            | Expr::List(_)
            | Expr::Tuple(_)
            | Expr::Slice(_)
            | Expr::IpyEscapeCommand(_) => walk_expr(self, expr),
        }
    }
}
