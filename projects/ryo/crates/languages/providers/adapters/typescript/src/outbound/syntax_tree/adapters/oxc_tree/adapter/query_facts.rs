//! Lazy semantic model and `SyntaxProperty` fact evaluation for `OxcTreeReader`.

use super::super::constants::{NEW_PREFIX, TEXT_SCRATCH_RETAIN_BYTES};
use super::super::passes::imports::{
    self as import_pass, ImportNameLookup, ImportNext, ImportSymbolMatch,
};
use super::super::passes::{
    expressions, facts, flow_reach, patterns, patterns_carrier, semantics, semantics_locate,
};
use super::super::types::{
    ImportTable, LazySemantic, NativeLookup, NodeKey, OxcKind, OxcNode, OxcTreePoint,
    PatternEvalCtx, ResolveCtx, ScopingRef, StaticNameBytes,
};
use super::{LazyScoping, OxcTreeReader};
use core::fmt::Write as _;
use oxc_allocator::GetAddress as _;
use oxc_ast::AstKind;
use ryo_language::author::concepts::decoded::interface::DecodedServicePort;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort as _;
use ryo_language::walk::concepts::syntax_tree::schema::FactBytesMatch;
use ryo_language::{Flag, Instruments, SyntaxProperty};

impl<'ast, I, D> OxcTreeReader<'ast, I, D>
where
    I: Instruments,
    D: DecodedServicePort,
{
    /// Borrow or lazily compute the pure-AST reachability map for `SyntaxProperty::FlowReachable`.
    fn ensure_flow_reach(
        &self,
    ) -> Result<&super::super::passes::flow_reach_scan::ReachabilityMap, WalkError> {
        if let Some(cached) = self.flow_reach.get() {
            return Ok(cached);
        }
        let built = flow_reach::analyze(&self.parsed.program)?;
        if self.flow_reach.set(built).is_err() {
            return Err(WalkError::Library);
        }
        self.flow_reach.get().ok_or(WalkError::Library)
    }

    /// Borrow or lazily build the pure-AST ES import table without invoking `oxc_semantic`.
    fn ensure_imports(&self) -> &ImportTable<'ast> {
        self.imports
            .get_or_init(|| import_pass::collect_imports(&self.parsed.program))
    }

    /// Borrow the active `Scoping`, lazily building a `Scoping`-only model when no full model exists.
    pub(super) fn with_scoping<R>(&self, inspect: impl FnOnce(ScopingRef<'_>) -> R) -> R {
        if let Some(full) = self.semantic.get() {
            return inspect(ScopingRef::Present(full.semantic.scoping()));
        }
        if self.parsed.program.body.is_empty() && self.parsed.program.directives.is_empty() {
            return inspect(ScopingRef::Absent);
        }
        {
            let mut slot = self.scoping.borrow_mut();
            if matches!(*slot, LazyScoping::Unbuilt) {
                let tok = self.instruments.enter(OxcTreePoint::Semantic.into());
                let built = facts::build_scoping_semantic(&self.parsed.program, self.source_len);
                let counts = facts::scoping_semantic_counts(&built);
                self.instruments.leave(tok, &counts);
                *slot = LazyScoping::Built(Box::new(built));
            }
        }
        let guard = self.scoping.borrow();
        let scoping = match &*guard {
            LazyScoping::Built(sem) => ScopingRef::Present(sem.scoping()),
            LazyScoping::Unbuilt => ScopingRef::Absent,
        };
        inspect(scoping)
    }

    /// Build or borrow the single lazy full semantic + CFG model (dropping any prior `LazyScoping` first).
    pub(super) fn ensure_semantic(&self) -> &LazySemantic<'ast> {
        self.semantic.get_or_init(|| {
            let (prev_stats, had_scoping) = {
                let mut slot = self.scoping.borrow_mut();
                let state = match &*slot {
                    LazyScoping::Built(prev) => {
                        (facts::ScopingStats::Recorded(prev.stats()), Flag::Raised)
                    }
                    LazyScoping::Unbuilt => (facts::ScopingStats::Unmeasured, Flag::Lowered),
                };
                *slot = LazyScoping::Unbuilt;
                state
            };
            let tok = self.instruments.enter(OxcTreePoint::Cfg.into());
            let semantic = facts::build_semantic(&self.parsed.program, self.source_len, prev_stats);
            let counts = facts::full_semantic_counts();
            self.instruments.leave(tok, &counts);
            if had_scoping == Flag::Raised {
                let mut access_counts = self.access_counts.borrow_mut();
                access_counts.reads.clear();
                access_counts.reads.shrink_to(0);
                access_counts.writes.clear();
                access_counts.writes.shrink_to(0);
                self.locate_cache.borrow_mut().clear_symbol_caches();
            }
            LazySemantic { semantic }
        })
    }

    /// Return a member-segment buffer to `self.qname_parts` with bounded retained capacity.
    fn restore_qname_parts(&self, mut parts: Vec<&'ast str>) {
        parts.clear();
        if parts.capacity() > import_pass::QNAME_PARTS_RETAIN_CAP {
            parts.shrink_to(import_pass::QNAME_PARTS_RETAIN_CAP);
        }
        *self.qname_parts.borrow_mut() = parts;
    }

    /// Return a UTF-8 formatting buffer to `self.text_scratch` with bounded retained capacity.
    fn restore_text_scratch(&self, mut scratch: String) {
        scratch.clear();
        if scratch.capacity() > TEXT_SCRATCH_RETAIN_BYTES {
            scratch.shrink_to(TEXT_SCRATCH_RETAIN_BYTES);
        }
        **self.text_scratch.borrow_mut() = scratch;
    }

    /// Take the reusable worker-local UTF-8 scratch buffer out of its `RefCell` (zero borrow across callbacks).
    fn take_text_scratch(&self) -> String {
        core::mem::take(*self.text_scratch.borrow_mut())
    }

    /// Inspect `SyntaxProperty::QualifiedName` as `&str`, never holding a `RefCell` borrow across `inspect`.
    pub(super) fn eval_qualified_name_str<R>(
        &self,
        native: AstKind<'ast>,
        mut inspect: impl FnMut(&str) -> R,
    ) -> FactBytesMatch<R> {
        let mut parts = core::mem::take(&mut *self.qname_parts.borrow_mut());
        let import_pass::QNameRoot::Ident(root) =
            import_pass::extract_qname_root(native, &mut parts)
        else {
            self.restore_qname_parts(parts);
            return FactBytesMatch::Absent;
        };
        let imports = self.ensure_imports();
        let import_match = match import_pass::lookup_import_name(imports, root.name.as_str()) {
            ImportNameLookup::Absent => ImportSymbolMatch::Absent,
            ImportNameLookup::Head(head) => self.with_scoping(|scoping_ref| {
                let ScopingRef::Present(scoping) = scoping_ref else {
                    return ImportSymbolMatch::Absent;
                };
                root.reference_id
                    .get()
                    .and_then(|ref_id| scoping.get_reference(ref_id).symbol_id())
                    .map_or(ImportSymbolMatch::Absent, |sym| {
                        import_pass::match_import_symbol(imports, ImportNext::Index(head), sym)
                    })
            }),
        };
        if parts.is_empty()
            && let StaticNameBytes::Found(text) =
                import_pass::direct_qualified_name_str(root, import_match, imports)
        {
            self.restore_qname_parts(parts);
            return FactBytesMatch::Found(inspect(text));
        }
        let mut scratch = self.take_text_scratch();
        import_pass::write_qualified_name_str(root, &parts, import_match, imports, &mut scratch);
        self.restore_qname_parts(parts);
        let result = inspect(scratch.as_str());
        self.restore_text_scratch(scratch);
        FactBytesMatch::Found(result)
    }

    /// Inspect `SyntaxProperty::StaticName` bytes without heap allocation (using worker-local scratch for `f64`).
    pub(super) fn with_static_name_bytes<R>(
        &self,
        node: OxcNode<'ast>,
        mut inspect: impl FnMut(&[u8]) -> R,
    ) -> FactBytesMatch<R> {
        match facts::with_static_name_fact_bytes(self.source, node, &mut inspect) {
            expressions::StaticNameLookup::Found(value) => FactBytesMatch::Found(value),
            expressions::StaticNameLookup::Absent => FactBytesMatch::Absent,
            expressions::StaticNameLookup::Numeric(value) => {
                let mut scratch = self.take_text_scratch();
                scratch.clear();
                if let Err(err) = write!(scratch, "{value}") {
                    debug_assert!(!err.to_string().is_empty(), "String write never fails");
                }
                let result = inspect(scratch.as_bytes());
                self.restore_text_scratch(scratch);
                FactBytesMatch::Found(result)
            }
        }
    }

    /// Inspect `SyntaxProperty::StringDecoded` bytes without heap allocation.
    pub(super) fn with_string_decoded_bytes<R>(
        &self,
        node: OxcNode<'ast>,
        mut inspect: impl FnMut(&[u8]) -> R,
    ) -> FactBytesMatch<R> {
        let NativeLookup::Native(native) = facts::native_kind(node.kind) else {
            return FactBytesMatch::Absent;
        };
        if let Ok(decoded) = facts::direct_string_decoded(native) {
            return FactBytesMatch::Found(inspect(decoded.0.as_bytes()));
        }
        if !matches!(native, AstKind::IdentifierReference(_)) {
            return FactBytesMatch::Absent;
        }
        let resolved = self.with_scoping(|scoping_ref| {
            let ScopingRef::Present(scopes) = scoping_ref else {
                return Err(super::super::types::OxcFactMiss::Binding);
            };
            let ctx = ResolveCtx {
                scopes,
                root: self.root(),
                source_len: self.source_len,
            };
            let mut cache = self.locate_cache.borrow_mut();
            facts::resolved_string_decoded(ctx, native, &mut cache)
        });
        match resolved {
            Ok(decoded) => FactBytesMatch::Found(inspect(decoded.0.as_bytes())),
            Err(_) => FactBytesMatch::Absent,
        }
    }

    /// Inspect `SyntaxProperty::ExpressionKey` bytes directly from the stack-allocated inline digest.
    pub(super) fn with_expression_key_bytes<R>(
        &self,
        node: OxcNode<'ast>,
        mut inspect: impl FnMut(&[u8]) -> R,
    ) -> FactBytesMatch<R> {
        let NativeLookup::Native(native) = facts::native_kind(node.kind) else {
            return FactBytesMatch::Absent;
        };
        let digest = {
            let mut scratch = self.expr_scratch.borrow_mut();
            let mut stack = self.expr_key_stack.borrow_mut();
            let mut buffers = expressions::ExprKeyBuffers {
                scratch: &mut scratch,
                stack: &mut stack,
            };
            facts::eval_expression_key_digest(self.source, self.source_len, native, &mut buffers)
        };
        FactBytesMatch::Found(inspect(&digest.0))
    }

    /// Inspect `SyntaxProperty::BindingKind` static label bytes without heap allocation.
    pub(super) fn with_binding_kind_bytes<R>(
        &self,
        node: OxcNode<'ast>,
        mut inspect: impl FnMut(&[u8]) -> R,
    ) -> FactBytesMatch<R> {
        let NativeLookup::Native(native) = facts::native_kind(node.kind) else {
            return FactBytesMatch::Absent;
        };
        if !matches!(
            native,
            AstKind::IdentifierReference(_) | AstKind::BindingIdentifier(_)
        ) {
            return FactBytesMatch::Absent;
        }
        let label = self.with_scoping(|scoping_ref| {
            let ScopingRef::Present(scoping) = scoping_ref else {
                return Err(super::super::types::OxcFactMiss::Binding);
            };
            let mut cache = self.locate_cache.borrow_mut();
            semantics_locate::scoping_binding_kind_str(
                scoping,
                self.root(),
                self.source_len,
                &self.parsed.program,
                &self.imports,
                native,
                &mut cache,
            )
        });
        match label {
            Ok(text) => FactBytesMatch::Found(inspect(text.as_bytes())),
            Err(_) => FactBytesMatch::Absent,
        }
    }

    /// Inspect `SyntaxProperty::BindingTarget` bytes without per-call heap allocations.
    pub(super) fn with_binding_target_bytes<R>(
        &self,
        node: OxcNode<'ast>,
        mut inspect: impl FnMut(&[u8]) -> R,
    ) -> FactBytesMatch<R> {
        let NativeLookup::Native(native) = facts::native_kind(node.kind) else {
            return FactBytesMatch::Absent;
        };
        if !matches!(native, AstKind::IdentifierReference(_)) {
            return FactBytesMatch::Absent;
        }
        let target = self.with_scoping(|scoping_ref| {
            let ScopingRef::Present(scopes) = scoping_ref else {
                return semantics::TargetBytes::Absent;
            };
            let ctx = ResolveCtx {
                scopes,
                root: self.root(),
                source_len: self.source_len,
            };
            let mut cache = self.locate_cache.borrow_mut();
            match semantics_locate::resolve_target_from_scoping(ctx, native, &mut cache) {
                Ok(resolved) => semantics::target_bytes(resolved),
                Err(_) => semantics::TargetBytes::Absent,
            }
        });
        match target {
            semantics::TargetBytes::Absent => FactBytesMatch::Absent,
            semantics::TargetBytes::Direct(name) => FactBytesMatch::Found(inspect(name.as_bytes())),
            semantics::TargetBytes::NewCtor(name) => {
                let mut scratch = self.take_text_scratch();
                scratch.clear();
                scratch.push_str(NEW_PREFIX);
                scratch.push_str(name);
                let result = inspect(scratch.as_bytes());
                self.restore_text_scratch(scratch);
                FactBytesMatch::Found(result)
            }
        }
    }

    /// Inspect `SyntaxProperty::PatternFlags` bytes without `SyntaxValue::Text` allocation.
    pub(super) fn with_pattern_flags_bytes<R>(
        &self,
        node: OxcNode<'ast>,
        mut inspect: impl FnMut(&[u8]) -> R,
    ) -> FactBytesMatch<R> {
        let NativeLookup::Native(native) = facts::native_kind(node.kind) else {
            return FactBytesMatch::Absent;
        };
        if !matches!(
            native,
            AstKind::RegExpLiteral(_)
                | AstKind::CallExpression(_)
                | AstKind::NewExpression(_)
                | AstKind::IdentifierReference(_)
        ) {
            return FactBytesMatch::Absent;
        }
        let cache_key = NodeKey {
            ty: native.ty(),
            addr: native.address(),
        };
        let mut scratch = self.take_text_scratch();
        scratch.clear();
        let found = if let Some(cached) = self.regex_cache.borrow().get(&cache_key) {
            scratch.push_str(cached.flags.0.as_str());
            Flag::Raised
        } else {
            let val = self.pattern_fact(native, SyntaxProperty::PatternFlags);
            if let SyntaxValue::Text(text) = val {
                scratch.push_str(text.as_str());
                Flag::Raised
            } else {
                Flag::Lowered
            }
        };
        if found == Flag::Raised {
            let result = inspect(scratch.as_bytes());
            self.restore_text_scratch(scratch);
            FactBytesMatch::Found(result)
        } else {
            self.restore_text_scratch(scratch);
            FactBytesMatch::Absent
        }
    }

    /// Inspect `SyntaxProperty::QualifiedName` bytes via a bounded scratch buffer.
    pub(super) fn with_qualified_name_bytes<R>(
        &self,
        node: OxcNode<'ast>,
        mut inspect: impl FnMut(&[u8]) -> R,
    ) -> FactBytesMatch<R> {
        let NativeLookup::Native(native) = facts::native_kind(node.kind) else {
            return FactBytesMatch::Absent;
        };
        self.eval_qualified_name_str(native, |text| inspect(text.as_bytes()))
    }

    /// Dispatch one `SyntaxProperty` query on a live `OxcNode` with strict fail-loud refusal on unsupported properties.
    pub(super) fn query_fact(
        &self,
        node: OxcNode<'ast>,
        property: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        if facts::property_supported(property) == Flag::Lowered {
            return Err(WalkError::Unsupported);
        }
        let NativeLookup::Native(native) = facts::native_kind(node.kind) else {
            if let OxcKind::SyntheticIdentifier(span) = node.kind
                && property == SyntaxProperty::StaticName
            {
                return Ok(SyntaxValue::Text(span.source_text(self.source.0).into()));
            }
            return Ok(SyntaxValue::Absent);
        };
        self.native_fact(native, property)
    }

    /// Evaluate a supported `SyntaxProperty` against a native `AstKind`.
    fn native_fact(
        &self,
        native: AstKind<'ast>,
        property: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        if matches!(
            property,
            SyntaxProperty::ExpressionKey | SyntaxProperty::ExpressionPure
        ) {
            let mut pure_cache = self.pure_cache.borrow_mut();
            let mut scratch = self.expr_scratch.borrow_mut();
            let mut effect_stack = self.effect_stack.borrow_mut();
            let mut key_stack = self.expr_key_stack.borrow_mut();
            let mut buffers = expressions::ExprEvalBuffers {
                pure_cache: &mut pure_cache,
                scratch: &mut scratch,
                effect_stack: &mut effect_stack,
                key_stack: &mut key_stack,
            };
            return Ok(facts::eval_expression_fact(
                self.source,
                self.source_len,
                native,
                property,
                &mut buffers,
            ));
        }
        if property == SyntaxProperty::QualifiedName {
            return Ok(
                match self.eval_qualified_name_str(native, |text| SyntaxValue::Text(text.into())) {
                    FactBytesMatch::Found(val) => val,
                    FactBytesMatch::Absent => SyntaxValue::Absent,
                },
            );
        }
        if property == SyntaxProperty::NumericExact {
            return Ok(facts::numeric_exact_value(
                self.source,
                self.decoder,
                native,
            ));
        }
        if matches!(
            property,
            SyntaxProperty::StaticName
                | SyntaxProperty::NumericRadix
                | SyntaxProperty::NumericValue
        ) {
            return Ok(expressions::literal_or_name_fact(
                self.source,
                native,
                property,
            ));
        }
        if matches!(
            property,
            SyntaxProperty::StringDecoded | SyntaxProperty::StringEscaped
        ) {
            return Ok(self.string_fact(native, property));
        }
        if matches!(
            property,
            SyntaxProperty::PatternStatus
                | SyntaxProperty::PatternFlags
                | SyntaxProperty::PatternCharacter
                | SyntaxProperty::PatternClass
                | SyntaxProperty::PatternReference
                | SyntaxProperty::PatternIssue
                | SyntaxProperty::PatternSequence
        ) {
            return Ok(self.pattern_fact(native, property));
        }
        if property == SyntaxProperty::FlowReachable {
            let reach = self.ensure_flow_reach()?;
            return Ok(SyntaxValue::Number(
                i64::from(reach.is_reachable(native)? == Flag::Raised).into(),
            ));
        }
        if matches!(
            property,
            SyntaxProperty::FlowPath | SyntaxProperty::FlowImplicitReturn
        ) {
            return facts::flow_fact(self.ensure_semantic(), native, property);
        }
        Ok(self.binding_fact(native, property))
    }

    /// Evaluate `Pattern*` properties, skipping `oxc_semantic` for regex literals and literal `RegExp(...)` calls.
    fn pattern_fact(&self, native: AstKind<'ast>, property: SyntaxProperty) -> SyntaxValue {
        if !matches!(
            native,
            AstKind::RegExpLiteral(_)
                | AstKind::CallExpression(_)
                | AstKind::NewExpression(_)
                | AstKind::IdentifierReference(_)
        ) {
            return SyntaxValue::Absent;
        }
        let cache_key = NodeKey {
            ty: native.ty(),
            addr: native.address(),
        };
        if let Some(cached) = self.regex_cache.borrow().get(&cache_key) {
            return patterns::project_cached_pattern(cached, property);
        }
        if let AstKind::RegExpLiteral(lit) = native {
            let Ok(input) = patterns_carrier::literal_pattern_input(self.source, lit.span) else {
                return SyntaxValue::Absent;
            };
            let mut regex_cache = self.regex_cache.borrow_mut();
            return facts::cache_and_project_pattern(
                self.arena,
                self.source,
                native,
                property,
                &input,
                &mut regex_cache,
            );
        }
        if matches!(
            native,
            AstKind::CallExpression(_) | AstKind::NewExpression(_)
        ) {
            match patterns_carrier::check_direct_constructor(self.source, native) {
                patterns_carrier::DirectPatternCheck::NotCarrier => return SyntaxValue::Absent,
                patterns_carrier::DirectPatternCheck::Resolved(input) => {
                    let mut regex_cache = self.regex_cache.borrow_mut();
                    return facts::cache_and_project_pattern(
                        self.arena,
                        self.source,
                        native,
                        property,
                        &input,
                        &mut regex_cache,
                    );
                }
                patterns_carrier::DirectPatternCheck::NeedsScoping => {}
            }
        }
        self.with_scoping(|scoping| {
            let mut regex_cache = self.regex_cache.borrow_mut();
            let mut locate_cache = self.locate_cache.borrow_mut();
            let mut caches = facts::PatternEvalCaches {
                regex_cache: &mut regex_cache,
                locate_cache: &mut locate_cache,
            };
            facts::eval_scoping_pattern_fact(
                PatternEvalCtx {
                    arena: self.arena,
                    source: self.source,
                    scoping,
                    root: self.root(),
                    source_len: self.source_len,
                },
                native,
                property,
                &mut caches,
            )
        })
    }

    /// Evaluate `Binding*` and `ScopeId` properties, preferring lazy `Scoping` when sufficient.
    fn binding_fact(&self, native: AstKind<'ast>, property: SyntaxProperty) -> SyntaxValue {
        if property == SyntaxProperty::ScopeId {
            return facts::scope_id_fact(self.ensure_semantic(), native);
        }
        if matches!(
            property,
            SyntaxProperty::BindingDepth | SyntaxProperty::BindingTarget
        ) {
            if !matches!(native, AstKind::IdentifierReference(_)) {
                return SyntaxValue::Absent;
            }
            return self.with_scoping(|scoping_ref| {
                let ScopingRef::Present(scopes) = scoping_ref else {
                    return SyntaxValue::Absent;
                };
                let ctx = ResolveCtx {
                    scopes,
                    root: self.root(),
                    source_len: self.source_len,
                };
                let mut cache = self.locate_cache.borrow_mut();
                facts::target_binding_fact(ctx, native, property, &mut cache)
            });
        }
        if !matches!(
            native,
            AstKind::IdentifierReference(_) | AstKind::BindingIdentifier(_)
        ) {
            return SyntaxValue::Absent;
        }
        self.with_scoping(|scoping_ref| {
            let ScopingRef::Present(scoping) = scoping_ref else {
                return SyntaxValue::Absent;
            };
            if property == SyntaxProperty::BindingKind {
                let mut cache = self.locate_cache.borrow_mut();
                return semantics_locate::scoping_binding_kind_fact(
                    scoping,
                    self.root(),
                    self.source_len,
                    &self.parsed.program,
                    &self.imports,
                    native,
                    &mut cache,
                )
                .unwrap_or(SyntaxValue::Absent);
            }
            let mut counts = self.access_counts.borrow_mut();
            facts::scoping_binding_fact(scoping, native, property, &mut counts)
        })
    }

    /// Answer `StringDecoded`/`StringEscaped` directly or across immutable `const` alias chains.
    fn string_fact(&self, kind: AstKind<'ast>, property: SyntaxProperty) -> SyntaxValue {
        if let Ok(direct) = facts::direct_string_fact(self.source, kind, property) {
            return direct;
        }
        if !matches!(kind, AstKind::IdentifierReference(_)) {
            return SyntaxValue::Absent;
        }
        self.with_scoping(|scoping_ref| {
            let ScopingRef::Present(scopes) = scoping_ref else {
                return SyntaxValue::Absent;
            };
            let ctx = ResolveCtx {
                scopes,
                root: self.root(),
                source_len: self.source_len,
            };
            let mut cache = self.locate_cache.borrow_mut();
            facts::resolved_string_fact(self.source, ctx, kind, property, &mut cache)
        })
    }
}
