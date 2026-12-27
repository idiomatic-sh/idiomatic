//! Stateful AST driver populating [`SemanticArena`] and reusable worker-local semantic buffers.

use super::super::types::{
    AnnotationOrigin, AnnotationSource, IdentSlice, PackedOrigin, StringAnnotations,
};
use super::semantic_arena::{ArenaBuffers, ArenaReadResult, ArenaSymbol, OptIdent, SemanticArena};
use super::semantic_types::{
    self, ArenaBinding, ArenaBindingKind, ArenaHandleError, ArenaScope, ArenaScopeKind, BindingIdx,
    BranchAlias, BranchDepth, DeferredBody, DeferredExpr, DeferredScopePolicy, DirectiveLookup,
    FunctionRead, ImportPrefixEntry, NO_REGION_PARENT, OccResolution, OccSite, OptBinding,
    QualPrefix, RecordedOcc, ScopeRegion, SemanticAnchor, SemanticTarget,
};
use ruff_python_ast::{ExprName, PySourceType, PythonVersion};
use ruff_python_semantic::{BindingFlags, BindingId, ScopeId, SemanticModelFlags};
use ruff_text_size::TextRange;
use ryo_language::Flag;
use ryo_language::walk::concepts::syntax_stream::schema::BindingAccess;

/// Complete parameter bundle for [`SemanticDriver::bind_in_scope_with`].
#[derive(Clone, Copy)]
pub(super) struct BindSpec<'ast> {
    /// Target lexical scope receiving the binding.
    pub(super) target_scope: ScopeId,
    /// Bound identifier text.
    pub(super) name: IdentSlice<'ast>,
    /// Source byte range of the binding name.
    pub(super) range: TextRange,
    /// Binding classification.
    pub(super) kind: ArenaBindingKind,
    /// Additional semantic binding flags.
    pub(super) extra_flags: BindingFlags,
    /// Compact import/builtin prefix tag.
    pub(super) qual_prefix: QualPrefix,
    /// Top-level module name for submodule alias tracking.
    pub(super) import_module: OptIdent<'ast>,
    /// Final module segment for `import mod as alias` tracking.
    pub(super) import_last_segment: OptIdent<'ast>,
    /// AST node span and kind recorded as the binding occurrence.
    pub(super) occ: OccSite,
}

/// Stateful AST driver populating [`SemanticArena`] and reusable scratch tables.
pub(super) struct SemanticDriver<'ast, 's> {
    /// Compact flat scope and binding arena (zero per-scope `HashMap`s).
    pub(super) arena: SemanticArena<'ast, 's>,
    /// Per-file parsed PEP 484 stringized annotation sub-ASTs.
    pub(super) annotations: &'ast StringAnnotations,
    /// Active AST origin.
    pub(super) origin: AnnotationOrigin,
    /// Active deferred-annotation scope resolution policy.
    pub(super) deferred_policy: DeferredScopePolicy,
    /// Scope policy inherited by PEP 484 stringized literals inside an annotation expression.
    pub(super) string_ann_policy: DeferredScopePolicy,
    /// Recorded binding occurrences in walk order (reused across files).
    pub(super) occurrences: &'s mut Vec<(SemanticTarget, RecordedOcc)>,
    /// Contiguous scope-span regions for O(log S) `ScopeId` queries (reused across files).
    pub(super) scope_regions: &'s mut Vec<ScopeRegion>,
    /// Queued deferred function/lambda bodies.
    pub(super) deferred_bodies: Vec<DeferredBody<'ast>>,
    /// Queued deferred annotations and PEP 695 type-alias values.
    pub(super) deferred_exprs: Vec<DeferredExpr<'ast>>,
    /// Stack of per-function/lambda reads awaiting local-hoist fixup at scope exit.
    pub(super) function_reads: Vec<Vec<FunctionRead<'ast>>>,
    /// Proxy binding index -> target outer binding for `global`/`nonlocal` writes (reused).
    pub(super) directive_targets: &'s mut rustc_hash::FxHashMap<BindingIdx, BindingId>,
    /// Sibling-branch reaching-def links (reused).
    pub(super) branch_aliases: &'s mut Vec<BranchAlias>,
    /// Nesting depth inside branching statements (`if`/`for`/`while`/`try`/`match`).
    pub(super) branch_depth: BranchDepth,
    /// 256-bit bloom filter of identifier names that resolved to an import or builtin.
    pub(super) qual_head_bloom: [u64; 4],
    /// Per-`BindingId` flags marking bindings whose import-derived value was overwritten in their defining scope.
    pub(super) invalidated_qual: &'s mut Vec<Flag>,
    /// Per-`(ScopeId, BindingId)` set marking import bindings overwritten via `global`/`nonlocal` inside `ScopeId`.
    pub(super) invalidated_scope_qual: &'s mut rustc_hash::FxHashSet<(ScopeId, BindingId)>,
}

/// Disjoint reusable buffers lent into [`SemanticDriver::new`] so finalization can borrow remaining fields.
pub(super) struct DriverBuffers<'s> {
    /// Reusable flat scope arena.
    pub(super) scopes: &'s mut Vec<ArenaScope>,
    /// Reusable flat binding arena.
    pub(super) bindings: &'s mut Vec<ArenaBinding>,
    /// Reusable raw occurrence log.
    pub(super) occurrences: &'s mut Vec<(SemanticTarget, RecordedOcc)>,
    /// Reusable scope-span regions buffer.
    pub(super) scope_regions: &'s mut Vec<ScopeRegion>,
    /// Reusable `global`/`nonlocal` directive targets map.
    pub(super) directive_targets: &'s mut rustc_hash::FxHashMap<BindingIdx, BindingId>,
    /// Reusable sibling-branch alias log.
    pub(super) branch_aliases: &'s mut Vec<BranchAlias>,
    /// Reusable per-binding import invalidation flags.
    pub(super) invalidated_qual: &'s mut Vec<Flag>,
    /// Reusable per-scope import invalidation set.
    pub(super) invalidated_scope_qual: &'s mut rustc_hash::FxHashSet<(ScopeId, BindingId)>,
    /// Deduplicated module-prefix strings owned by `PySemantic`.
    pub(super) module_prefixes: &'s mut Vec<Box<str>>,
    /// Compact `O(K + L)` import prefixes buffer owned by `PySemantic`.
    pub(super) import_prefixes: &'s mut Vec<ImportPrefixEntry>,
}

impl<'ast, 's> SemanticDriver<'ast, 's> {
    /// Construct a `SemanticDriver` backed by reusable worker-local buffers.
    pub(super) fn new(
        source_type: PySourceType,
        target_version: PythonVersion,
        annotations: &'ast StringAnnotations,
        bufs: DriverBuffers<'s>,
    ) -> Self {
        let DriverBuffers {
            scopes,
            bindings,
            occurrences,
            scope_regions,
            directive_targets,
            branch_aliases,
            invalidated_qual,
            invalidated_scope_qual,
            module_prefixes,
            import_prefixes,
        } = bufs;
        occurrences.clear();
        directive_targets.clear();
        branch_aliases.clear();
        invalidated_qual.clear();
        invalidated_scope_qual.clear();
        scope_regions.clear();
        let arena = SemanticArena::new(
            source_type,
            target_version,
            ArenaBuffers {
                scopes,
                bindings,
                module_prefixes,
                import_prefixes,
            },
        );
        Self {
            arena,
            annotations,
            origin: AnnotationOrigin::Main,
            deferred_policy: DeferredScopePolicy::Standard,
            string_ann_policy: DeferredScopePolicy::Standard,
            occurrences,
            scope_regions,
            deferred_bodies: Vec::new(),
            deferred_exprs: Vec::new(),
            function_reads: Vec::new(),
            directive_targets,
            branch_aliases,
            branch_depth: BranchDepth(0),
            qual_head_bloom: [0; 4],
            invalidated_qual,
            invalidated_scope_qual,
        }
    }

    /// Record one contiguous scope-span region for O(log S) `SyntaxProperty::ScopeId` resolution.
    #[inline]
    pub(super) fn record_scope_region(&mut self, range: TextRange, scope_id: ScopeId) {
        self.record_origin_scope_region(self.origin, range, scope_id);
    }

    /// Record a scope-span region under an explicit `AnnotationOrigin`.
    #[inline]
    pub(super) fn record_origin_scope_region(
        &mut self,
        origin: AnnotationOrigin,
        range: TextRange,
        scope_id: ScopeId,
    ) {
        let seq = u32::try_from(self.scope_regions.len()).unwrap_or(u32::MAX);
        self.scope_regions.push(ScopeRegion {
            origin: PackedOrigin::from_origin(origin),
            start: range.start().to_u32(),
            end: range.end().to_u32(),
            scope_id: u32::try_from(scope_id.index()).unwrap_or(0),
            parent: NO_REGION_PARENT,
            seq,
        });
    }

    /// Record the canonical AST node target for `bid` directly on `ArenaBinding`.
    #[inline]
    pub(super) fn set_binding_node(
        &mut self,
        bid: BindingId,
        target: SemanticTarget,
    ) -> Result<(), ArenaHandleError> {
        self.arena
            .set_binding_node(bid, SemanticAnchor::Found(target))
    }

    /// Climb out of eagerly executed scopes (`Class`, `Type`, `DunderClassCell`) toward `defining_scope`.
    fn effective_write_scope(
        &self,
        write_scope: ScopeId,
        defining_scope: ScopeId,
    ) -> Result<ScopeId, ArenaHandleError> {
        for anc in self.arena.ancestor_ids(write_scope) {
            if anc == defining_scope {
                return Ok(defining_scope);
            }
            let is_eager = matches!(
                self.arena.scope_kind(anc)?,
                ArenaScopeKind::Class | ArenaScopeKind::Type | ArenaScopeKind::DunderClassCell
            );
            if !is_eager {
                return Ok(anc);
            }
        }
        Ok(write_scope)
    }

    /// Invalidate import-derived qualification for one concrete `BindingId` from `write_scope`.
    fn invalidate_binding_qual(
        &mut self,
        write_scope: ScopeId,
        target: BindingId,
    ) -> Result<(), ArenaHandleError> {
        let defining_scope = self.arena.binding(target)?.scope;
        let effective = self.effective_write_scope(write_scope, defining_scope)?;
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
        Ok(())
    }

    /// Invalidate import-derived qualification for `bid` (and any `global`/`nonlocal` target)
    /// after a write in `write_scope`, propagating out of eagerly executed scopes.
    pub(super) fn invalidate_qual(
        &mut self,
        write_scope: ScopeId,
        bid: BindingId,
    ) -> Result<(), ArenaHandleError> {
        self.invalidate_binding_qual(write_scope, bid)?;
        let direct_target = match self.arena.binding(bid)?.kind {
            ArenaBindingKind::Global(OptBinding::Some(target))
            | ArenaBindingKind::Nonlocal(target) => OptBinding::Some(target),
            ArenaBindingKind::Annotation
            | ArenaBindingKind::Argument
            | ArenaBindingKind::NamedExprAssignment
            | ArenaBindingKind::Assignment
            | ArenaBindingKind::TypeParam
            | ArenaBindingKind::LoopVar
            | ArenaBindingKind::WithItemVar
            | ArenaBindingKind::ClassDefinition
            | ArenaBindingKind::FunctionDefinition
            | ArenaBindingKind::FutureImport
            | ArenaBindingKind::Import
            | ArenaBindingKind::FromImport
            | ArenaBindingKind::SubmoduleImport
            | ArenaBindingKind::BoundException
            | ArenaBindingKind::Deletion
            | ArenaBindingKind::UnboundException(_)
            | ArenaBindingKind::Global(OptBinding::None)
            | ArenaBindingKind::DunderClassCell => OptBinding::None,
        };
        if let OptBinding::Some(target) = direct_target {
            self.invalidate_binding_qual(write_scope, target)?;
        }
        if let Some(&target) = self.directive_targets.get(&BindingIdx::from(bid)) {
            self.invalidate_binding_qual(write_scope, target)?;
        }
        Ok(())
    }

    /// Whether `bid` retains its original import-derived qualification at a load in `scope`.
    #[inline]
    pub(super) fn is_qual_eligible(
        &self,
        scope: ScopeId,
        bid: BindingId,
    ) -> Result<Flag, ArenaHandleError> {
        if self.invalidated_qual.is_empty() && self.invalidated_scope_qual.is_empty() {
            return Ok(Flag::Raised);
        }
        if self
            .invalidated_qual
            .get(bid.index())
            .copied()
            .unwrap_or(Flag::Lowered)
            == Flag::Raised
        {
            return Ok(Flag::Lowered);
        }
        let target_opt = match self.arena.binding(bid)?.kind {
            ArenaBindingKind::Global(OptBinding::Some(target))
            | ArenaBindingKind::Nonlocal(target) => {
                if self
                    .invalidated_qual
                    .get(target.index())
                    .copied()
                    .unwrap_or(Flag::Lowered)
                    == Flag::Raised
                {
                    return Ok(Flag::Lowered);
                }
                OptBinding::Some(target)
            }
            ArenaBindingKind::Annotation
            | ArenaBindingKind::Argument
            | ArenaBindingKind::NamedExprAssignment
            | ArenaBindingKind::Assignment
            | ArenaBindingKind::TypeParam
            | ArenaBindingKind::LoopVar
            | ArenaBindingKind::WithItemVar
            | ArenaBindingKind::ClassDefinition
            | ArenaBindingKind::FunctionDefinition
            | ArenaBindingKind::FutureImport
            | ArenaBindingKind::Import
            | ArenaBindingKind::FromImport
            | ArenaBindingKind::SubmoduleImport
            | ArenaBindingKind::BoundException
            | ArenaBindingKind::Deletion
            | ArenaBindingKind::UnboundException(_)
            | ArenaBindingKind::Global(OptBinding::None)
            | ArenaBindingKind::DunderClassCell => OptBinding::None,
        };
        if !self.invalidated_scope_qual.is_empty() {
            for anc in self.arena.ancestor_ids(scope) {
                if self.invalidated_scope_qual.contains(&(anc, bid)) {
                    return Ok(Flag::Lowered);
                }
                if let OptBinding::Some(target) = target_opt
                    && self.invalidated_scope_qual.contains(&(anc, target))
                {
                    return Ok(Flag::Lowered);
                }
            }
        }
        Ok(Flag::Raised)
    }

    /// Record a sibling-branch reaching-definition alias when `bid` shadows `shadowed` across branches.
    fn record_branch_alias(
        &mut self,
        shadowed: BindingId,
        bid: BindingId,
    ) -> Result<(), ArenaHandleError> {
        let shadowed_binding = *self.arena.binding(shadowed)?;
        let cur_binding = *self.arena.binding(bid)?;
        if self.branch_depth.0 > 0
            && !matches!(
                shadowed_binding.kind,
                ArenaBindingKind::Deletion | ArenaBindingKind::UnboundException(_)
            )
            && shadowed_binding.branch != cur_binding.branch
        {
            self.branch_aliases.push(BranchAlias {
                older: shadowed,
                newer: bid,
            });
        }
        Ok(())
    }

    /// Record one occurrence in walk order keyed by exact `SemanticTarget`.
    #[inline]
    pub(super) fn put_occ(&mut self, key: SemanticTarget, occ: RecordedOcc) {
        self.occurrences.push((key, occ));
    }

    /// Add `bid` to `scope_id` under `name`.
    #[inline]
    pub(super) fn add_to_scope(
        &mut self,
        scope_id: ScopeId,
        name: IdentSlice<'ast>,
        bid: BindingId,
    ) -> Result<(), ArenaHandleError> {
        let prev = self.arena.scope_add(scope_id, name.0, bid)?;
        debug_assert!(
            matches!(prev, OptBinding::None | OptBinding::Some(_)),
            "scope_add completed"
        );
        Ok(())
    }

    /// Whether `name` is a version-appropriate Python builtin or magic global.
    #[inline]
    pub(super) fn is_builtin(&self, name: IdentSlice<'_>) -> Flag {
        self.arena.is_builtin_name(name)
    }

    /// Inspect whether `name` has an active `global` or `nonlocal` directive in `scope_id`.
    #[inline]
    pub(super) fn directive_in_scope(
        &self,
        scope_id: ScopeId,
        name: IdentSlice<'_>,
    ) -> Result<DirectiveLookup, ArenaHandleError> {
        let existing = self.arena.scope_get(scope_id, name.0)?;
        self.directive_from_existing(scope_id, name, existing)
    }

    /// Classify directive status from an already-resolved `existing` slot in `scope_id`.
    fn directive_from_existing(
        &self,
        scope_id: ScopeId,
        name: IdentSlice<'_>,
        existing: OptBinding,
    ) -> Result<DirectiveLookup, ArenaHandleError> {
        if let OptBinding::Some(bid) = existing {
            let binding = self.arena.binding(bid)?;
            match binding.kind {
                ArenaBindingKind::Global(target) => return Ok(DirectiveLookup::Global(target)),
                ArenaBindingKind::Nonlocal(target) => return Ok(DirectiveLookup::Nonlocal(target)),
                ArenaBindingKind::Annotation
                | ArenaBindingKind::Argument
                | ArenaBindingKind::NamedExprAssignment
                | ArenaBindingKind::Assignment
                | ArenaBindingKind::TypeParam
                | ArenaBindingKind::LoopVar
                | ArenaBindingKind::WithItemVar
                | ArenaBindingKind::ClassDefinition
                | ArenaBindingKind::FunctionDefinition
                | ArenaBindingKind::FutureImport
                | ArenaBindingKind::Import
                | ArenaBindingKind::FromImport
                | ArenaBindingKind::SubmoduleImport
                | ArenaBindingKind::BoundException
                | ArenaBindingKind::Deletion
                | ArenaBindingKind::UnboundException(_)
                | ArenaBindingKind::DunderClassCell => {
                    if binding.is_global() == Flag::Raised {
                        let target =
                            match self.directive_targets.get(&BindingIdx::from(bid)).copied() {
                                Some(id) => OptBinding::Some(id),
                                None => OptBinding::None,
                            };
                        return Ok(DirectiveLookup::Global(target));
                    }
                    if binding.is_nonlocal() == Flag::Raised
                        && let Some(&target) = self.directive_targets.get(&BindingIdx::from(bid))
                    {
                        return Ok(DirectiveLookup::Nonlocal(target));
                    }
                }
            }
        }
        if !scope_id.is_global()
            && self.arena.scope_id == scope_id
            && self.arena.scope_has_global(scope_id, name.0)? == Flag::Raised
        {
            let target = self.arena.scope_get(ScopeId::global(), name.0)?;
            return Ok(DirectiveLookup::Global(target));
        }
        Ok(DirectiveLookup::Local)
    }

    /// Bind `name` at `range` in `target_scope` with no import prefix metadata.
    #[inline]
    pub(super) fn bind_in_scope(
        &mut self,
        target_scope: ScopeId,
        name: IdentSlice<'ast>,
        range: TextRange,
        kind: ArenaBindingKind,
        extra_flags: BindingFlags,
        occ: OccSite,
    ) -> Result<(), ArenaHandleError> {
        self.bind_in_scope_with(BindSpec {
            target_scope,
            name,
            range,
            kind,
            extra_flags,
            qual_prefix: QualPrefix::NONE,
            import_module: OptIdent::None,
            import_last_segment: OptIdent::None,
            occ,
        })
    }

    /// Bind `name` described by `spec` into `spec.target_scope` with full import metadata.
    pub(super) fn bind_in_scope_with(
        &mut self,
        spec: BindSpec<'ast>,
    ) -> Result<(), ArenaHandleError> {
        let BindSpec {
            target_scope,
            name,
            range,
            kind,
            extra_flags,
            qual_prefix,
            import_module,
            import_last_segment,
            occ,
        } = spec;
        let prev_scope = self.arena.scope_id;
        if qual_prefix != QualPrefix::NONE {
            super::semantic_qual::bloom_insert(&mut self.qual_head_bloom, name.0);
        }
        self.arena.scope_id = target_scope;
        let existing = self.arena.scope_get(target_scope, name.0)?;
        let directive = self.directive_from_existing(target_scope, name, existing)?;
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
        let had_prior_decl = match directive {
            DirectiveLookup::Global(_) | DirectiveLookup::Nonlocal(_) => Flag::Raised,
            DirectiveLookup::Local => match existing {
                OptBinding::Some(prev)
                    if !matches!(self.arena.binding(prev)?.kind, ArenaBindingKind::Annotation) =>
                {
                    Flag::Raised
                }
                OptBinding::Some(_) | OptBinding::None => Flag::Lowered,
            },
        };
        let is_import_kind = matches!(
            kind,
            ArenaBindingKind::Import
                | ArenaBindingKind::FromImport
                | ArenaBindingKind::SubmoduleImport
        );
        let bid = self.arena.push_binding(
            range,
            kind,
            flags,
            qual_prefix,
            import_module,
            import_last_segment,
        );
        if let OptBinding::Some(shadowed) = self.arena.scope_add(target_scope, name.0, bid)? {
            self.record_branch_alias(shadowed, bid)?;
        }
        if let OptBinding::Some(target) = cross_target {
            self.directive_targets
                .extend([(BindingIdx::from(bid), target)]);
            if !is_import_kind {
                self.invalidate_qual(target_scope, target)?;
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
        self.set_binding_node(bid, occ_target)?;
        self.put_occ(
            occ_target,
            RecordedOcc {
                resolution,
                access,
                use_site_reads: Flag::Raised,
                qual_eligible: Flag::Raised,
            },
        );
        self.arena.scope_id = prev_scope;
        Ok(())
    }

    /// Find the primary non-proxy local binding in `scope` starting from `local_head`.
    fn primary_local_binding(&self, local_head: BindingId) -> Result<BindingId, ArenaHandleError> {
        let mut primary = local_head;
        for shadowed in self.arena.shadowed_bindings(local_head) {
            let binding = self.arena.binding(shadowed)?;
            if !matches!(
                binding.kind,
                ArenaBindingKind::Global(_) | ArenaBindingKind::Nonlocal(_)
            ) {
                primary = shadowed;
            }
        }
        Ok(primary)
    }

    /// Re-attribute pre-assignment reads inside a function/lambda to the local variable per `CPython`.
    pub(super) fn apply_local_hoist_fixup(
        &mut self,
        scope_id: ScopeId,
        reads: &[FunctionRead<'ast>],
    ) -> Result<(), ArenaHandleError> {
        for read in reads {
            let OptBinding::Some(local_head) = self.arena.scope_get(scope_id, read.name.0)? else {
                continue;
            };
            let head_binding = *self.arena.binding(local_head)?;
            if head_binding.is_global() == Flag::Raised
                || head_binding.is_nonlocal() == Flag::Raised
                || matches!(
                    head_binding.kind,
                    ArenaBindingKind::Global(_) | ArenaBindingKind::Nonlocal(_)
                )
            {
                continue;
            }
            let primary = self.primary_local_binding(local_head)?;
            let primary_start = self.arena.binding(primary)?.range.start().to_u32();
            if primary_start <= read.occ_start {
                continue;
            }
            if let OptBinding::Some(outer_bid) = read.prev_outer {
                self.arena.suppress_load(outer_bid)?;
            }
            if let Some((_, occ)) = self.occurrences.get_mut(read.occ_idx) {
                occ.resolution = OccResolution::Binding(primary);
            }
        }
        Ok(())
    }

    /// Queue a PEP 695 type-parameter bound or default expression for deferred resolution.
    pub(super) fn defer_type_param_expr(&mut self, expr: &'ast ruff_python_ast::Expr) {
        self.deferred_exprs.push(DeferredExpr {
            expr,
            snapshot: self.arena.snapshot(),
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

    /// Resolve a `Load` `ExprName` against [`SemanticArena`], returning `(OccResolution, hit_in_current_scope)`.
    pub(super) fn resolve_name_load_tracked(
        &mut self,
        name: &'ast ExprName,
    ) -> Result<(OccResolution, Flag), ArenaHandleError> {
        if self.deferred_policy == DeferredScopePolicy::MethodSkipClass
            && let OptBinding::Some(enclosing_bid) =
                self.enclosing_non_class_binding(name.id.as_str())?
        {
            self.arena.add_ref_load(enclosing_bid)?;
            return Ok((OccResolution::Binding(enclosing_bid), Flag::Lowered));
        }
        if self.is_decoded_origin() == Flag::Raised {
            return Ok(match self.arena.lookup_symbol(name.id.as_str())? {
                ArenaSymbol::Binding(bid) => {
                    self.arena.add_ref_load(bid)?;
                    let local = if self.arena.binding(bid)?.scope == self.arena.scope_id {
                        Flag::Raised
                    } else {
                        Flag::Lowered
                    };
                    (OccResolution::Binding(bid), local)
                }
                ArenaSymbol::Builtin => {
                    super::semantic_qual::bloom_insert(&mut self.qual_head_bloom, name.id.as_str());
                    (OccResolution::Builtin, Flag::Lowered)
                }
                ArenaSymbol::Unbound => (OccResolution::Unbound, Flag::Lowered),
            });
        }
        Ok(match self.arena.resolve_load(name)? {
            ArenaReadResult::ResolvedLocal(bid) => (OccResolution::Binding(bid), Flag::Raised),
            ArenaReadResult::ResolvedOuter(bid) => (OccResolution::Binding(bid), Flag::Lowered),
            ArenaReadResult::Builtin => {
                super::semantic_qual::bloom_insert(&mut self.qual_head_bloom, name.id.as_str());
                (OccResolution::Builtin, Flag::Lowered)
            }
            ArenaReadResult::Unbound => (OccResolution::Unbound, Flag::Lowered),
        })
    }

    /// Resolve a `Load` `ExprName` against [`SemanticArena`].
    #[inline]
    pub(super) fn resolve_name_load(
        &mut self,
        name: &'ast ExprName,
    ) -> Result<OccResolution, ArenaHandleError> {
        Ok(self.resolve_name_load_tracked(name)?.0)
    }

    /// Look up a non-builtin enclosing binding skipping the method's owning `ArenaScopeKind::Class`.
    fn enclosing_non_class_binding(&self, name: &str) -> Result<OptBinding, ArenaHandleError> {
        let mut saw_class = Flag::Lowered;
        for sid in self.arena.ancestor_ids(self.arena.scope_id) {
            let kind = self.arena.scope_kind(sid)?;
            if saw_class == Flag::Lowered {
                if kind == ArenaScopeKind::Class {
                    saw_class = Flag::Raised;
                    continue;
                }
                if !matches!(self.arena.scope_get(sid, name)?, OptBinding::None) {
                    return Ok(OptBinding::None);
                }
                continue;
            }
            if kind == ArenaScopeKind::Class {
                continue;
            }
            if let OptBinding::Some(bid) = self.arena.scope_get(sid, name)? {
                let binding = self.arena.binding(bid)?;
                if binding.is_unbound() == Flag::Lowered {
                    if kind == ArenaScopeKind::Function
                        && let OptBinding::Some(glob_bid) =
                            self.arena.scope_get(ScopeId::global(), name)?
                        && self.arena.binding(glob_bid)?.is_unbound() == Flag::Lowered
                    {
                        return Ok(OptBinding::Some(glob_bid));
                    }
                    return Ok(OptBinding::Some(bid));
                }
            }
        }
        Ok(OptBinding::None)
    }

    /// Whether `name` resolved to a `Deletion` of a global binding (unshadowing a builtin).
    pub(super) fn is_deleted_global_builtin(
        &self,
        name: IdentSlice<'_>,
    ) -> Result<Flag, ArenaHandleError> {
        if let OptBinding::Some(bid) = self.arena.scope_get(self.arena.scope_id, name.0)? {
            let binding = self.arena.binding(bid)?;
            if matches!(binding.kind, ArenaBindingKind::Deletion)
                && (self.arena.scope_id.is_global()
                    || self.arena.scope_has_global(self.arena.scope_id, name.0)? == Flag::Raised)
            {
                return Ok(Flag::Raised);
            }
            return Ok(Flag::Lowered);
        }
        if let OptBinding::Some(bid) = self.arena.scope_get(ScopeId::global(), name.0)?
            && matches!(self.arena.binding(bid)?.kind, ArenaBindingKind::Deletion)
        {
            return Ok(Flag::Raised);
        }
        Ok(Flag::Lowered)
    }
}
