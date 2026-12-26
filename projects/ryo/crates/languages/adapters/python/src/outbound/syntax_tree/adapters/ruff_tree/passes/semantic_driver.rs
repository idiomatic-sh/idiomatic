//! Stateful AST driver populating `ruff_python_semantic::SemanticModel`.

use super::super::constants::{
    EMPTY_SOURCE, MODULE_PATH_NAME, RELATIVE_IMPORT_PREFIX, STUB_PATH_NAME,
};
use super::super::types::{
    AnnotationOrigin, AnnotationSource, IdentSlice, QualifiedText, ScopeIdx, ScopedSpan,
    SourceMode, StringAnnotations,
};
use super::binding_target::{self, BindingInit, InitCapture};
use super::semantic_types::{
    self, BindingIdx, BranchAlias, BranchDepth, DeferredBody, DeferredExpr, DeferredScopePolicy,
    DirectiveLookup, DriverOutput, FunctionRead, OccResolution, OptBinding, RawCount, RecordedOcc,
};
use ruff_python_ast::name::{QualifiedName, UnqualifiedName};
use ruff_python_ast::{Expr, ExprAttribute, ExprContext, ExprName, Mod, PySourceType, PythonVersion};
use ruff_python_semantic::{
    BindingFlags, BindingId, BindingKind, FromImport, Import, Module, ModuleKind, ModuleSource,
    ReadResult, ScopeId, ScopeKind, SemanticModel, SemanticModelFlags, SubmoduleImport, Symbol,
};
use ruff_python_stdlib::builtins;
use ruff_text_size::{Ranged as _, TextRange};
use rustc_hash::FxHashMap;
use ryo_language::Flag;
use ryo_language::walk::concepts::syntax_stream::schema::BindingAccess;
use std::path::Path;

/// Closed optional `ExprName` reference for root-name extraction.
enum HeadName<'a> {
    /// Expression is not rooted at a simple `ExprName`.
    Absent,
    /// Root `ExprName` of the chain.
    Found(&'a ExprName),
}

/// Closed optional `QualifiedName` for decoded stringized annotation resolution.
enum DecodedQualified<'a> {
    /// Name does not resolve to an imported or builtin symbol.
    Absent,
    /// Resolved qualified name.
    Found(QualifiedName<'a>),
}

/// Stateful AST driver populating `SemanticModel`.
pub(super) struct SemanticDriver<'ast> {
    /// Astral's semantic model.
    pub(super) semantic: SemanticModel<'ast>,
    /// Target Python version for builtin queries.
    pub(super) target_version: PythonVersion,
    /// Source type (`Python` or `Stub`).
    pub(super) source_type: PySourceType,
    /// Per-file parsed PEP 484 stringized annotation sub-ASTs.
    pub(super) annotations: &'ast StringAnnotations,
    /// Active AST origin.
    pub(super) origin: AnnotationOrigin,
    /// Active deferred-annotation scope resolution policy.
    pub(super) deferred_policy: DeferredScopePolicy,
    /// Scope policy inherited by PEP 484 stringized literals inside an annotation expression.
    pub(super) string_ann_policy: DeferredScopePolicy,
    /// Recorded binding occurrences.
    pub(super) occurrences: FxHashMap<ScopedSpan, RecordedOcc>,
    /// Deterministic insertion order of unique occurrence keys.
    pub(super) occurrence_keys: Vec<ScopedSpan>,
    /// Owning scope per AST span.
    pub(super) node_scopes: FxHashMap<ScopedSpan, ScopeIdx>,
    /// Resolved qualified names.
    pub(super) qualified: FxHashMap<ScopedSpan, QualifiedText>,
    /// Queued deferred function/lambda bodies.
    pub(super) deferred_bodies: Vec<DeferredBody<'ast>>,
    /// Queued deferred annotations and PEP 695 type-alias values.
    pub(super) deferred_exprs: Vec<DeferredExpr<'ast>>,
    /// Stack of per-function/lambda reads awaiting local-hoist fixup at scope exit.
    pub(super) function_reads: Vec<Vec<FunctionRead<'ast>>>,
    /// Suppressed outer reads caused by `CPython` local variable hoisting.
    pub(super) suppressed_reads: Vec<RawCount>,
    /// Extra reads recorded outside `SemanticModel::resolve_load` (decoded sub-ASTs).
    pub(super) extra_reads: Vec<RawCount>,
    /// Extra writes from `AugAssign`.
    pub(super) extra_writes: Vec<RawCount>,
    /// Proxy binding index -> target outer binding for `global`/`nonlocal` writes.
    pub(super) directive_targets: FxHashMap<BindingIdx, BindingId>,
    /// Binding index -> canonical AST node `ScopedSpan`.
    pub(super) binding_nodes: FxHashMap<BindingIdx, ScopedSpan>,
    /// Binding index -> captured RHS initializer for `SyntaxProperty::BindingTarget`.
    pub(super) binding_inits: FxHashMap<BindingIdx, BindingInit>,
    /// Sibling-branch reaching-def links.
    pub(super) branch_aliases: Vec<BranchAlias>,
    /// Nesting depth inside branching statements (`if`/`for`/`while`/`try`/`match`).
    pub(super) branch_depth: BranchDepth,
    /// Active attribute ancestor stack during expression traversal.
    pub(super) active_attrs: Vec<ScopedSpan>,
}

/// Extract the root `ExprName` of an `Expr::Name` or `Expr::Attribute` chain.
const fn head_name(expr: &Expr) -> HeadName<'_> {
    match expr {
        Expr::Attribute(ExprAttribute { value, .. }) => head_name(value),
        Expr::Name(name) => HeadName::Found(name),
        Expr::BoolOp(_)
        | Expr::Named(_)
        | Expr::BinOp(_)
        | Expr::UnaryOp(_)
        | Expr::Lambda(_)
        | Expr::If(_)
        | Expr::Dict(_)
        | Expr::Set(_)
        | Expr::ListComp(_)
        | Expr::SetComp(_)
        | Expr::DictComp(_)
        | Expr::Generator(_)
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
        | Expr::Subscript(_)
        | Expr::Starred(_)
        | Expr::List(_)
        | Expr::Tuple(_)
        | Expr::Slice(_)
        | Expr::IpyEscapeCommand(_) => HeadName::Absent,
    }
}

impl<'ast> SemanticDriver<'ast> {
    /// Construct a fresh `SemanticDriver` backed by a new `SemanticModel`.
    pub(super) fn new(
        module: &'ast Mod,
        source_mode: SourceMode,
        target_version: PythonVersion,
        annotations: &'ast StringAnnotations,
    ) -> Self {
        let (source_type, path_name) = match source_mode {
            SourceMode::Module => (PySourceType::Python, MODULE_PATH_NAME),
            SourceMode::Stub => (PySourceType::Stub, STUB_PATH_NAME),
        };
        let body = match module {
            Mod::Module(mod_body) => mod_body.body.as_slice(),
            Mod::Expression(_) => &[],
        };
        let mod_def = Module {
            kind: ModuleKind::Module,
            source: ModuleSource::File(Path::new(path_name)),
            python_ast: body,
            name: None,
        };
        let semantic = SemanticModel::new(
            &[],
            &[],
            target_version,
            source_type,
            Path::new(path_name),
            mod_def,
        );
        Self {
            semantic,
            target_version,
            source_type,
            annotations,
            origin: AnnotationOrigin::Main,
            deferred_policy: DeferredScopePolicy::Standard,
            string_ann_policy: DeferredScopePolicy::Standard,
            occurrences: FxHashMap::default(),
            occurrence_keys: Vec::new(),
            node_scopes: FxHashMap::default(),
            qualified: FxHashMap::default(),
            deferred_bodies: Vec::new(),
            deferred_exprs: Vec::new(),
            function_reads: Vec::new(),
            suppressed_reads: Vec::new(),
            extra_reads: Vec::new(),
            extra_writes: Vec::new(),
            directive_targets: FxHashMap::default(),
            binding_nodes: FxHashMap::default(),
            binding_inits: FxHashMap::default(),
            branch_aliases: Vec::new(),
            branch_depth: BranchDepth(0),
            active_attrs: Vec::new(),
        }
    }

    /// Consume the driver and hand its populated arenas and tables to `semantic::finalize`.
    pub(super) fn into_output(self) -> DriverOutput<'ast> {
        DriverOutput {
            semantic: self.semantic,
            occurrences: self.occurrences,
            occurrence_keys: self.occurrence_keys,
            node_scopes: self.node_scopes,
            qualified: self.qualified,
            suppressed_reads: self.suppressed_reads,
            extra_reads: self.extra_reads,
            extra_writes: self.extra_writes,
            directive_targets: self.directive_targets,
            binding_nodes: self.binding_nodes,
            binding_inits: self.binding_inits,
            branch_aliases: self.branch_aliases,
        }
    }

    /// Insert one occurrence while preserving deterministic key insertion order.
    pub(super) fn put_occ(&mut self, key: ScopedSpan, occ: RecordedOcc) {
        if self.occurrences.insert(key, occ).is_none() {
            self.occurrence_keys.push(key);
        }
    }

    /// Push a `SemanticModel` branch frame.
    pub(super) fn enter_branch(&mut self) {
        let branch = self.semantic.push_branch();
        debug_assert!(branch.is_some(), "branch frame created");
    }

    /// Add `bid` to `scope_id` under `name`.
    pub(super) fn add_to_scope(
        &mut self,
        scope_id: ScopeId,
        name: IdentSlice<'ast>,
        bid: BindingId,
    ) {
        if let Some(scope) = self.semantic.scopes.get_mut(scope_id) {
            let prev = scope.add(name.0, bid);
            debug_assert!(prev.is_none() || prev.is_some(), "scope binding added");
        }
    }

    /// Record the current scope id for `range`.
    pub(super) fn record_scope(&mut self, range: TextRange) {
        let key = semantic_types::scoped_span(self.origin, range);
        if !self.node_scopes.contains_key(&key) {
            let prev = self
                .node_scopes
                .insert(key, ScopeIdx(self.semantic.scope_id.index()));
            debug_assert!(prev.is_none(), "fresh node scope key");
        }
    }

    /// Whether `name` is a version-appropriate Python builtin or magic global.
    pub(super) fn is_builtin(&self, name: IdentSlice<'_>) -> Flag {
        if builtins::is_python_builtin(
            name.0,
            self.target_version.minor,
            self.source_type.is_ipynb(),
        ) || builtins::python_magic_globals(self.target_version.minor)
            .any(|builtin| builtin == name.0)
        {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }

    /// Inspect whether `name` has an active `global` or `nonlocal` directive in `scope_id`.
    pub(super) fn directive_in_scope(
        &self,
        scope_id: ScopeId,
        name: IdentSlice<'_>,
    ) -> DirectiveLookup {
        if let Some(scope) = self.semantic.scopes.get(scope_id)
            && let Some(bid) = scope.get(name.0)
        {
            let binding = self.semantic.binding(bid);
            match binding.kind {
                BindingKind::Global(target) => {
                    return DirectiveLookup::Global(match target {
                        Some(id) => OptBinding::Some(id),
                        None => OptBinding::None,
                    });
                }
                BindingKind::Nonlocal(target, _) => return DirectiveLookup::Nonlocal(target),
                BindingKind::Annotation
                | BindingKind::Argument
                | BindingKind::NamedExprAssignment
                | BindingKind::Assignment
                | BindingKind::TypeParam
                | BindingKind::LoopVar
                | BindingKind::WithItemVar
                | BindingKind::ClassDefinition(_)
                | BindingKind::FunctionDefinition(_)
                | BindingKind::Export(_)
                | BindingKind::FutureImport
                | BindingKind::Import(_)
                | BindingKind::FromImport(_)
                | BindingKind::SubmoduleImport(_)
                | BindingKind::BoundException
                | BindingKind::Builtin
                | BindingKind::Deletion
                | BindingKind::UnboundException(_)
                | BindingKind::DunderClassCell => {
                    if binding.is_global() {
                        let target = match self.directive_targets.get(&BindingIdx::from(bid)).copied()
                        {
                            Some(id) => OptBinding::Some(id),
                            None => OptBinding::None,
                        };
                        return DirectiveLookup::Global(target);
                    }
                    if binding.is_nonlocal()
                        && let Some(&target) = self.directive_targets.get(&BindingIdx::from(bid))
                    {
                        return DirectiveLookup::Nonlocal(target);
                    }
                }
            }
        }
        if !scope_id.is_global()
            && self.semantic.scope_id == scope_id
            && self.semantic.global(name.0).is_some()
        {
            let target = match self.semantic.global_scope().get(name.0) {
                Some(id) if !self.semantic.binding(id).kind.is_builtin() => OptBinding::Some(id),
                _ => OptBinding::None,
            };
            return DirectiveLookup::Global(target);
        }
        DirectiveLookup::Local
    }

    /// Bind `name` at `range` in `target_scope`, recording occurrence access and branch aliases.
    pub(super) fn bind_in_scope(
        &mut self,
        target_scope: ScopeId,
        name: IdentSlice<'ast>,
        range: TextRange,
        kind: BindingKind<'ast>,
        extra_flags: BindingFlags,
        occ_range: TextRange,
    ) {
        let prev_scope = self.semantic.scope_id;
        self.semantic.scope_id = target_scope;
        let directive = self.directive_in_scope(target_scope, name);
        let mut flags = extra_flags;
        let mut cross_target = OptBinding::None;
        match directive {
            DirectiveLookup::Local => {}
            DirectiveLookup::Global(target) => {
                flags.insert(BindingFlags::GLOBAL);
                cross_target = target;
            }
            DirectiveLookup::Nonlocal(target) => {
                flags.insert(BindingFlags::NONLOCAL);
                cross_target = OptBinding::Some(target);
            }
        }
        let existing = self
            .semantic
            .scopes
            .get(target_scope)
            .and_then(|scope| scope.get(name.0));
        let had_prior_decl = match directive {
            DirectiveLookup::Global(_) | DirectiveLookup::Nonlocal(_) => Flag::Raised,
            DirectiveLookup::Local => match existing {
                Some(prev)
                    if !matches!(
                        self.semantic.binding(prev).kind,
                        BindingKind::Builtin | BindingKind::Annotation
                    ) =>
                {
                    Flag::Raised
                }
                _ => Flag::Lowered,
            },
        };
        let bid = self.semantic.push_binding(name.0, range, kind, flags);
        let shadowed_opt = self
            .semantic
            .scopes
            .get_mut(target_scope)
            .and_then(|scope| scope.add(name.0, bid));
        if let Some(shadowed) = shadowed_opt
            && self.branch_depth.0 > 0
            && !matches!(
                self.semantic.binding(shadowed).kind,
                BindingKind::Builtin | BindingKind::Deletion | BindingKind::UnboundException(_)
            )
            && let (Some(prev_src), Some(new_src)) = (
                self.semantic.binding(shadowed).source,
                self.semantic.binding(bid).source,
            )
            && !self.semantic.same_branch(prev_src, new_src)
        {
            self.branch_aliases.push(BranchAlias {
                older: shadowed,
                newer: bid,
            });
        }
        if let OptBinding::Some(target) = cross_target {
            let prev = self
                .directive_targets
                .insert(BindingIdx::from(bid), target);
            debug_assert!(prev.is_none() || prev.is_some(), "directive target stored");
        }
        let access = if had_prior_decl == Flag::Raised {
            BindingAccess::Write
        } else {
            BindingAccess::Declaration
        };
        let resolution = match directive {
            DirectiveLookup::Global(OptBinding::None) => OccResolution::ExternalGlobal,
            DirectiveLookup::Local
            | DirectiveLookup::Global(OptBinding::Some(_))
            | DirectiveLookup::Nonlocal(_) => OccResolution::Binding(bid),
        };
        let occ_key = semantic_types::scoped_span(self.origin, occ_range);
        let prev_bn = self.binding_nodes.insert(BindingIdx::from(bid), occ_key);
        debug_assert!(prev_bn.is_none() || prev_bn.is_some(), "binding node stored");
        self.record_scope(occ_range);
        self.put_occ(
            occ_key,
            RecordedOcc {
                resolution,
                access,
                use_site_reads: Flag::Raised,
            },
        );
        self.semantic.scope_id = prev_scope;
    }

    /// Record a `BindingInit` for the latest binding of `name` in `scope_id` if `rhs` is trackable.
    pub(super) fn record_init_for_name(&mut self, name: IdentSlice<'_>, rhs: &Expr) {
        let InitCapture::Captured(init) = binding_target::classify_init(self.origin, rhs) else {
            return;
        };
        if let Some(bid) = self.semantic.current_scope().get(name.0) {
            let prev = self.binding_inits.insert(BindingIdx::from(bid), init);
            debug_assert!(prev.is_none() || prev.is_some(), "binding init recorded");
        }
    }

    /// Record a `BindingInit` for the latest binding of `name` in `scope_id` if `rhs` is trackable.
    pub(super) fn record_init_in_scope(
        &mut self,
        scope_id: ScopeId,
        name: IdentSlice<'_>,
        rhs: &Expr,
    ) {
        let InitCapture::Captured(init) = binding_target::classify_init(self.origin, rhs) else {
            return;
        };
        if let Some(bid) = self
            .semantic
            .scopes
            .get(scope_id)
            .and_then(|scope| scope.get(name.0))
        {
            let prev = self.binding_inits.insert(BindingIdx::from(bid), init);
            debug_assert!(prev.is_none() || prev.is_some(), "binding init recorded");
        }
    }

    /// Re-attribute pre-assignment reads inside a function/lambda to the local variable per `CPython`.
    pub(super) fn apply_local_hoist_fixup(
        &mut self,
        scope_id: ScopeId,
        reads: Vec<FunctionRead<'ast>>,
    ) {
        for read in reads {
            let Some(scope) = self.semantic.scopes.get(scope_id) else {
                continue;
            };
            let Some(local_head) = scope.get(read.name.0) else {
                continue;
            };
            let head_binding = self.semantic.binding(local_head);
            if head_binding.is_global()
                || head_binding.is_nonlocal()
                || matches!(
                    head_binding.kind,
                    BindingKind::Global(_) | BindingKind::Nonlocal(_, _)
                )
            {
                continue;
            }
            let mut primary = local_head;
            for shadowed in scope.shadowed_bindings(local_head) {
                let binding = self.semantic.binding(shadowed);
                if !matches!(
                    binding.kind,
                    BindingKind::Global(_) | BindingKind::Nonlocal(_, _) | BindingKind::Builtin
                ) {
                    primary = shadowed;
                }
            }
            let primary_start = self.semantic.binding(primary).range.start().to_u32();
            if primary_start <= u32::from(read.occ_key.span.start) {
                continue;
            }
            if let OptBinding::Some(outer_bid) = read.prev_outer {
                semantic_types::bump_vec(&mut self.suppressed_reads, BindingIdx::from(outer_bid));
            }
            if let Some(occ) = self.occurrences.get_mut(&read.occ_key) {
                occ.resolution = OccResolution::Binding(primary);
            }
            drop(self.qualified.remove(&read.occ_key));
            for attr_key in read.attr_spans {
                drop(self.qualified.remove(&attr_key));
            }
        }
    }

    /// Queue a PEP 695 type-parameter bound or default expression for deferred resolution.
    pub(super) fn defer_type_param_expr(&mut self, expr: &'ast Expr) {
        self.deferred_exprs.push(DeferredExpr {
            expr,
            snapshot: self.semantic.snapshot(),
            origin: self.origin,
            extra_flags: SemanticModelFlags::TYPE_PARAM_DEFINITION,
            scope_policy: DeferredScopePolicy::Standard,
        });
    }

    /// Whether the active AST origin uses a decoded/relocated offset buffer.
    pub(super) fn is_decoded_origin(&self) -> Flag {
        match self.origin {
            AnnotationOrigin::Main => Flag::Lowered,
            AnnotationOrigin::SubAst(idx) => self
                .annotations
                .entries
                .get(idx.0)
                .map_or(Flag::Lowered, |entry| match entry.source {
                    AnnotationSource::Direct => Flag::Lowered,
                    AnnotationSource::Decoded { .. } => Flag::Raised,
                }),
        }
    }

    /// Resolve a `Load` `ExprName` against `SemanticModel` without offset-0 collisions on decoded sub-ASTs.
    pub(super) fn resolve_name_load(&mut self, name: &'ast ExprName) -> OccResolution {
        if self.deferred_policy == DeferredScopePolicy::MethodSkipClass
            && let OptBinding::Some(enclosing_bid) = self.enclosing_non_class_binding(name.id.as_str())
        {
            if self.is_decoded_origin() == Flag::Raised {
                semantic_types::bump_vec(&mut self.extra_reads, BindingIdx::from(enclosing_bid));
            } else {
                self.semantic
                    .add_local_reference(enclosing_bid, ExprContext::Load, name.range());
            }
            return OccResolution::Binding(enclosing_bid);
        }
        if self.is_decoded_origin() == Flag::Raised {
            return match self.semantic.lookup_symbol(name.id.as_str()) {
                Symbol::Binding(bid) => {
                    if self.semantic.binding(bid).kind.is_builtin() {
                        OccResolution::Builtin
                    } else {
                        semantic_types::bump_vec(&mut self.extra_reads, BindingIdx::from(bid));
                        OccResolution::Binding(bid)
                    }
                }
                Symbol::Builtin => OccResolution::Builtin,
                Symbol::Unbound => OccResolution::Unbound,
            };
        }
        match self.semantic.resolve_load(name) {
            ReadResult::Resolved(bid) => {
                if self.semantic.binding(bid).kind.is_builtin() {
                    OccResolution::Builtin
                } else {
                    OccResolution::Binding(bid)
                }
            }
            ReadResult::ImplicitGlobal => OccResolution::Builtin,
            ReadResult::UnboundLocal(_) | ReadResult::WildcardImport | ReadResult::NotFound => {
                OccResolution::Unbound
            }
        }
    }

    /// Look up a non-builtin enclosing binding skipping the method's owning `ScopeKind::Class`.
    ///
    /// Returns `OptBinding::None` if `name` is bound in an inner non-class scope (e.g. PEP 695
    /// `ScopeKind::Type`, `Lambda`, or comprehension) or if no non-builtin enclosing binding exists.
    fn enclosing_non_class_binding(&self, name: &str) -> OptBinding {
        let mut saw_class = Flag::Lowered;
        for sid in self.semantic.scopes.ancestor_ids(self.semantic.scope_id) {
            let Some(scope) = self.semantic.scopes.get(sid) else {
                continue;
            };
            if saw_class == Flag::Lowered {
                if scope.kind.is_class() {
                    saw_class = Flag::Raised;
                    continue;
                }
                if scope.get(name).is_some() {
                    return OptBinding::None;
                }
                continue;
            }
            if scope.kind.is_class() {
                continue;
            }
            if let Some(bid) = scope.get(name) {
                let binding = self.semantic.binding(bid);
                if !binding.kind.is_builtin() && !binding.is_unbound() {
                    if matches!(scope.kind, ScopeKind::Function(_))
                        && let Some(glob_bid) = self.semantic.global_scope().get(name)
                    {
                        let glob = self.semantic.binding(glob_bid);
                        if !glob.kind.is_builtin() && !glob.is_unbound() {
                            return OptBinding::Some(glob_bid);
                        }
                    }
                    return OptBinding::Some(bid);
                }
            }
        }
        OptBinding::None
    }

    /// Record `QualifiedName` for `expr` (`Expr::Name` or `Expr::Attribute`).
    pub(super) fn record_qualified(&mut self, expr: &'ast Expr, key: ScopedSpan) {
        if self.is_decoded_origin() == Flag::Raised {
            if let DecodedQualified::Found(qname) = self.resolve_qualified_decoded(expr) {
                drop(
                    self.qualified
                        .insert(key, semantic_types::format_qualified_name(&qname)),
                );
            }
            return;
        }
        if let Some(qname) = self.semantic.resolve_qualified_name(expr) {
            drop(
                self.qualified
                    .insert(key, semantic_types::format_qualified_name(&qname)),
            );
            return;
        }
        if let HeadName::Found(head) = head_name(expr)
            && self.is_builtin(IdentSlice(head.id.as_str())) == Flag::Raised
            && self.is_deleted_global_builtin(IdentSlice(head.id.as_str())) == Flag::Raised
            && let Some(unqual) = UnqualifiedName::from_expr(expr)
        {
            drop(
                self.qualified
                    .insert(key, semantic_types::format_builtin_unqualified(&unqual)),
            );
        }
    }

    /// Whether `name` resolved to a `Deletion` of a global binding (unshadowing a builtin).
    fn is_deleted_global_builtin(&self, name: IdentSlice<'_>) -> Flag {
        if let Some(bid) = self.semantic.current_scope().get(name.0) {
            let binding = self.semantic.binding(bid);
            if matches!(binding.kind, BindingKind::Deletion)
                && (self.semantic.scope_id.is_global() || self.semantic.global(name.0).is_some())
            {
                return Flag::Raised;
            }
            return Flag::Lowered;
        }
        if let Some(bid) = self.semantic.global_scope().get(name.0)
            && matches!(self.semantic.binding(bid).kind, BindingKind::Deletion)
        {
            return Flag::Raised;
        }
        Flag::Lowered
    }

    /// Resolve `QualifiedName` for a decoded stringized annotation without consulting `resolved_names`.
    fn resolve_qualified_decoded(&self, expr: &'ast Expr) -> DecodedQualified<'ast> {
        let HeadName::Found(head) = head_name(expr) else {
            return DecodedQualified::Absent;
        };
        let symbol = self.semantic.lookup_symbol(head.id.as_str());
        let Some(unqual) = UnqualifiedName::from_expr(expr) else {
            return DecodedQualified::Absent;
        };
        let Some((first_seg, tail)) = unqual.segments().split_first() else {
            return DecodedQualified::Absent;
        };
        debug_assert!(!first_seg.is_empty(), "non-empty head segment");
        match symbol {
            Symbol::Builtin => {
                if expr.is_name_expr() {
                    DecodedQualified::Found(QualifiedName::builtin(head.id.as_str()))
                } else {
                    DecodedQualified::Found(
                        std::iter::once(EMPTY_SOURCE)
                            .chain(unqual.segments().iter().copied())
                            .collect(),
                    )
                }
            }
            Symbol::Unbound => DecodedQualified::Absent,
            Symbol::Binding(bid) => match &self.semantic.binding(bid).kind {
                BindingKind::Import(Import { qualified_name }) => DecodedQualified::Found(
                    qualified_name
                        .segments()
                        .iter()
                        .chain(tail)
                        .copied()
                        .collect(),
                ),
                BindingKind::SubmoduleImport(SubmoduleImport { qualified_name }) => {
                    DecodedQualified::Found(
                        qualified_name
                            .segments()
                            .iter()
                            .take(1)
                            .chain(tail)
                            .copied()
                            .collect(),
                    )
                }
                BindingKind::FromImport(FromImport { qualified_name }) => {
                    if qualified_name.segments().first().copied() == Some(RELATIVE_IMPORT_PREFIX) {
                        DecodedQualified::Absent
                    } else {
                        DecodedQualified::Found(
                            qualified_name
                                .segments()
                                .iter()
                                .chain(tail)
                                .copied()
                                .collect(),
                        )
                    }
                }
                BindingKind::Builtin => DecodedQualified::Found(
                    std::iter::once(EMPTY_SOURCE)
                        .chain(unqual.segments().iter().copied())
                        .collect(),
                ),
                BindingKind::Annotation
                | BindingKind::Argument
                | BindingKind::NamedExprAssignment
                | BindingKind::Assignment
                | BindingKind::TypeParam
                | BindingKind::LoopVar
                | BindingKind::WithItemVar
                | BindingKind::ClassDefinition(_)
                | BindingKind::FunctionDefinition(_)
                | BindingKind::Export(_)
                | BindingKind::FutureImport
                | BindingKind::BoundException
                | BindingKind::Deletion
                | BindingKind::UnboundException(_)
                | BindingKind::Global(_)
                | BindingKind::Nonlocal(_, _)
                | BindingKind::DunderClassCell => DecodedQualified::Absent,
            },
        }
    }
}
