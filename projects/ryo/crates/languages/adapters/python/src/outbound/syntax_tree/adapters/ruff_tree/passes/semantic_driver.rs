//! Stateful AST driver populating `ruff_python_semantic::SemanticModel`.

use super::super::constants::{MODULE_PATH_NAME, STUB_PATH_NAME};
use super::super::types::{
    AnnotationOrigin, AnnotationSource, IdentSlice, ScopeIdx, ScopedSpan, StringAnnotations,
};
use super::binding_target::{self, BindingInit, InitCapture};
use super::semantic_types::{
    self, BindingIdx, BranchAlias, BranchDepth, DeferredBody, DeferredExpr, DeferredScopePolicy,
    DirectiveLookup, DriverOutput, FunctionRead, OccResolution, OccSite, OptBinding, RawCount,
    RecordedOcc, SemanticAnchor, SemanticTarget,
};
use ruff_python_ast::{Expr, ExprContext, ExprName, Mod, PySourceType, PythonVersion};
use ruff_python_semantic::{
    BindingFlags, BindingId, BindingKind, Module, ModuleKind, ModuleSource, ReadResult, ScopeId,
    ScopeKind, SemanticModel, SemanticModelFlags, Symbol,
};
use ruff_python_stdlib::builtins;
use ruff_text_size::{Ranged as _, TextRange};
use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};
use ryo_language::Flag;
use ryo_language::walk::concepts::syntax_stream::schema::BindingAccess;
use std::path::Path;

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
    /// Recorded binding occurrences in walk order.
    pub(super) occurrences: Vec<(SemanticTarget, RecordedOcc)>,
    /// Owning scope per AST span.
    pub(super) node_scopes: FxHashMap<ScopedSpan, ScopeIdx>,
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
    /// Dense `BindingId::index()` -> canonical AST node anchor.
    pub(super) binding_nodes: Vec<SemanticAnchor>,
    /// Binding index -> captured RHS initializer for `SyntaxProperty::BindingTarget`.
    pub(super) binding_inits: FxHashMap<BindingIdx, BindingInit>,
    /// Sibling-branch reaching-def links.
    pub(super) branch_aliases: Vec<BranchAlias>,
    /// Nesting depth inside branching statements (`if`/`for`/`while`/`try`/`match`).
    pub(super) branch_depth: BranchDepth,
    /// 256-bit bloom filter of identifier names that resolved to an import or builtin.
    pub(super) qual_head_bloom: [u64; 4],
    /// Per-`BindingId` flags marking bindings whose import-derived value was overwritten in their defining scope.
    pub(super) invalidated_qual: Vec<Flag>,
    /// Per-`(ScopeId, BindingId)` set marking import bindings overwritten via `global`/`nonlocal` inside `ScopeId`.
    pub(super) invalidated_scope_qual: FxHashSet<(ScopeId, BindingId)>,
}

impl<'ast> SemanticDriver<'ast> {
    /// Construct a fresh `SemanticDriver` backed by a new `SemanticModel`.
    pub(super) fn new(
        module: &'ast Mod,
        source_type: PySourceType,
        target_version: PythonVersion,
        annotations: &'ast StringAnnotations,
    ) -> Self {
        let path_name = match source_type {
            PySourceType::Stub => STUB_PATH_NAME,
            PySourceType::Python | PySourceType::Ipynb => MODULE_PATH_NAME,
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
            occurrences: Vec::with_capacity(64),
            node_scopes: FxHashMap::with_capacity_and_hasher(128, FxBuildHasher),
            deferred_bodies: Vec::new(),
            deferred_exprs: Vec::new(),
            function_reads: Vec::new(),
            suppressed_reads: Vec::new(),
            extra_reads: Vec::new(),
            extra_writes: Vec::new(),
            directive_targets: FxHashMap::default(),
            binding_nodes: Vec::with_capacity(64),
            binding_inits: FxHashMap::default(),
            branch_aliases: Vec::new(),
            branch_depth: BranchDepth(0),
            qual_head_bloom: [0; 4],
            invalidated_qual: Vec::new(),
            invalidated_scope_qual: FxHashSet::default(),
        }
    }

    /// Consume the driver and hand its populated arenas and tables to `semantic::finalize`.
    pub(super) fn into_output(self) -> DriverOutput<'ast> {
        DriverOutput {
            semantic: self.semantic,
            occurrences: self.occurrences,
            node_scopes: self.node_scopes,
            suppressed_reads: self.suppressed_reads,
            extra_reads: self.extra_reads,
            extra_writes: self.extra_writes,
            directive_targets: self.directive_targets,
            binding_nodes: self.binding_nodes,
            binding_inits: self.binding_inits,
            branch_aliases: self.branch_aliases,
            qual_head_bloom: self.qual_head_bloom,
        }
    }

    /// Record the canonical AST node target for `bid` in the dense `binding_nodes` table.
    #[inline]
    pub(super) fn set_binding_node(&mut self, bid: BindingId, target: SemanticTarget) {
        let idx = bid.index();
        if self.binding_nodes.len() <= idx {
            self.binding_nodes.resize(idx + 1, SemanticAnchor::Absent);
        }
        if let Some(slot) = self.binding_nodes.get_mut(idx) {
            *slot = SemanticAnchor::Found(target);
        }
    }

    /// Climb out of eagerly executed scopes (`Class`, `Type`, `DunderClassCell`) toward `defining_scope`.
    fn effective_write_scope(&self, write_scope: ScopeId, defining_scope: ScopeId) -> ScopeId {
        for anc in self.semantic.scopes.ancestor_ids(write_scope) {
            if anc == defining_scope {
                return defining_scope;
            }
            let is_eager = self.semantic.scopes.get(anc).is_some_and(|scope| {
                matches!(
                    scope.kind,
                    ScopeKind::Class(_) | ScopeKind::Type | ScopeKind::DunderClassCell
                )
            });
            if !is_eager {
                return anc;
            }
        }
        write_scope
    }

    /// Invalidate import-derived qualification for one concrete `BindingId` from `write_scope`.
    fn invalidate_binding_qual(&mut self, write_scope: ScopeId, target: BindingId) {
        let defining_scope = self.semantic.binding(target).scope;
        let effective = self.effective_write_scope(write_scope, defining_scope);
        if effective == defining_scope {
            let idx = target.index();
            if self.invalidated_qual.len() <= idx {
                self.invalidated_qual.resize(idx + 1, Flag::Lowered);
            }
            if let Some(slot) = self.invalidated_qual.get_mut(idx) {
                *slot = Flag::Raised;
            }
        } else {
            self.invalidated_scope_qual.extend([(effective, target)]);
        }
    }

    /// Invalidate import-derived qualification for `bid` (and any `global`/`nonlocal` target)
    /// after a write in `write_scope`, propagating out of eagerly executed scopes.
    pub(super) fn invalidate_qual(&mut self, write_scope: ScopeId, bid: BindingId) {
        self.invalidate_binding_qual(write_scope, bid);
        let direct_target = if let BindingKind::Global(Some(target))
        | BindingKind::Nonlocal(target, _) = self.semantic.binding(bid).kind
        {
            OptBinding::Some(target)
        } else {
            OptBinding::None
        };
        if let OptBinding::Some(target) = direct_target {
            self.invalidate_binding_qual(write_scope, target);
        }
        if let Some(&target) = self.directive_targets.get(&BindingIdx::from(bid)) {
            self.invalidate_binding_qual(write_scope, target);
        }
    }

    /// Whether `bid` retains its original import-derived qualification at a load in `scope`.
    pub(super) fn is_qual_eligible(&self, scope: ScopeId, bid: BindingId) -> Flag {
        if self
            .invalidated_qual
            .get(bid.index())
            .copied()
            .unwrap_or(Flag::Lowered)
            == Flag::Raised
        {
            return Flag::Lowered;
        }
        let target_opt = if let BindingKind::Global(Some(target))
        | BindingKind::Nonlocal(target, _) = self.semantic.binding(bid).kind
        {
            if self
                .invalidated_qual
                .get(target.index())
                .copied()
                .unwrap_or(Flag::Lowered)
                == Flag::Raised
            {
                return Flag::Lowered;
            }
            OptBinding::Some(target)
        } else {
            OptBinding::None
        };
        if !self.invalidated_scope_qual.is_empty() {
            for anc in self.semantic.scopes.ancestor_ids(scope) {
                if self.invalidated_scope_qual.contains(&(anc, bid)) {
                    return Flag::Lowered;
                }
                if let OptBinding::Some(target) = target_opt
                    && self.invalidated_scope_qual.contains(&(anc, target))
                {
                    return Flag::Lowered;
                }
            }
        }
        Flag::Raised
    }

    /// Record a sibling-branch reaching-definition alias when `bid` shadows `shadowed` across branches.
    fn record_branch_alias(&mut self, shadowed: BindingId, bid: BindingId) {
        if self.branch_depth.0 > 0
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
    }

    /// Record one occurrence in walk order keyed by exact `SemanticTarget`.
    #[inline]
    pub(super) fn put_occ(&mut self, key: SemanticTarget, occ: RecordedOcc) {
        self.occurrences.push((key, occ));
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
        if let Some(scope) = self.semantic.scopes.get_mut(scope_id)
            && scope.add(name.0, bid).is_some()
        {
            // Shadowing an earlier binding in the same scope is expected in Python.
        }
    }

    /// Record the current scope id for `range`.
    pub(super) fn record_scope(&mut self, range: TextRange) {
        let key = semantic_types::scoped_span(self.origin, range);
        let sid = ScopeIdx(self.semantic.scope_id.index());
        if !self.node_scopes.contains_key(&key) {
            self.node_scopes.extend([(key, sid)]);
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
                        let target =
                            match self.directive_targets.get(&BindingIdx::from(bid)).copied() {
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
        occ: OccSite,
    ) {
        let prev_scope = self.semantic.scope_id;
        if matches!(
            kind,
            BindingKind::Import(_)
                | BindingKind::FromImport(_)
                | BindingKind::SubmoduleImport(_)
                | BindingKind::Builtin
        ) {
            super::semantic_qual::bloom_insert(&mut self.qual_head_bloom, name.0);
        }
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
        let is_import_kind = matches!(
            kind,
            BindingKind::Import(_) | BindingKind::FromImport(_) | BindingKind::SubmoduleImport(_)
        );
        let bid = self.semantic.push_binding(name.0, range, kind, flags);
        let shadowed_opt = self
            .semantic
            .scopes
            .get_mut(target_scope)
            .and_then(|scope| scope.add(name.0, bid));
        if let Some(shadowed) = shadowed_opt {
            self.record_branch_alias(shadowed, bid);
        }
        if let OptBinding::Some(target) = cross_target {
            self.directive_targets
                .extend([(BindingIdx::from(bid), target)]);
            if !is_import_kind {
                self.invalidate_qual(target_scope, target);
            }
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
        let occ_target = semantic_types::target(self.origin, occ.range, occ.kind);
        self.set_binding_node(bid, occ_target);
        self.record_scope(occ.range);
        self.put_occ(
            occ_target,
            RecordedOcc {
                resolution,
                access,
                use_site_reads: Flag::Raised,
                qual_eligible: Flag::Raised,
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
            drop(self.binding_inits.insert(BindingIdx::from(bid), init));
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
            drop(self.binding_inits.insert(BindingIdx::from(bid), init));
        }
    }

    /// Find the primary non-proxy local binding in `scope` starting from `local_head`.
    fn primary_local_binding(
        &self,
        scope: &ruff_python_semantic::Scope<'_>,
        local_head: BindingId,
    ) -> BindingId {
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
        primary
    }

    /// Re-attribute pre-assignment reads inside a function/lambda to the local variable per `CPython`.
    pub(super) fn apply_local_hoist_fixup(
        &mut self,
        scope_id: ScopeId,
        reads: &[FunctionRead<'ast>],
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
            let primary = self.primary_local_binding(scope, local_head);
            let primary_start = self.semantic.binding(primary).range.start().to_u32();
            if primary_start <= read.occ_start {
                continue;
            }
            if let OptBinding::Some(outer_bid) = read.prev_outer {
                semantic_types::bump_vec(&mut self.suppressed_reads, BindingIdx::from(outer_bid));
            }
            if let Some((_, occ)) = self.occurrences.get_mut(read.occ_idx) {
                occ.resolution = OccResolution::Binding(primary);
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
            AnnotationOrigin::SubAst(idx) => {
                self.annotations
                    .entries
                    .get(idx.0)
                    .map_or(Flag::Lowered, |entry| match entry.source {
                        AnnotationSource::Direct => Flag::Lowered,
                        AnnotationSource::Decoded { .. } => Flag::Raised,
                    })
            }
        }
    }

    /// Resolve a `Load` `ExprName` against `SemanticModel` without offset-0 collisions on decoded sub-ASTs.
    pub(super) fn resolve_name_load(&mut self, name: &'ast ExprName) -> OccResolution {
        if self.deferred_policy == DeferredScopePolicy::MethodSkipClass
            && let OptBinding::Some(enclosing_bid) =
                self.enclosing_non_class_binding(name.id.as_str())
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
                        super::semantic_qual::bloom_insert(
                            &mut self.qual_head_bloom,
                            name.id.as_str(),
                        );
                        OccResolution::Builtin
                    } else {
                        semantic_types::bump_vec(&mut self.extra_reads, BindingIdx::from(bid));
                        OccResolution::Binding(bid)
                    }
                }
                Symbol::Builtin => {
                    super::semantic_qual::bloom_insert(&mut self.qual_head_bloom, name.id.as_str());
                    OccResolution::Builtin
                }
                Symbol::Unbound => OccResolution::Unbound,
            };
        }
        match self.semantic.resolve_load(name) {
            ReadResult::Resolved(bid) => {
                if self.semantic.binding(bid).kind.is_builtin() {
                    super::semantic_qual::bloom_insert(&mut self.qual_head_bloom, name.id.as_str());
                    OccResolution::Builtin
                } else {
                    OccResolution::Binding(bid)
                }
            }
            ReadResult::ImplicitGlobal => {
                super::semantic_qual::bloom_insert(&mut self.qual_head_bloom, name.id.as_str());
                OccResolution::Builtin
            }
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

    /// Whether `name` resolved to a `Deletion` of a global binding (unshadowing a builtin).
    pub(super) fn is_deleted_global_builtin(&self, name: IdentSlice<'_>) -> Flag {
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
}
