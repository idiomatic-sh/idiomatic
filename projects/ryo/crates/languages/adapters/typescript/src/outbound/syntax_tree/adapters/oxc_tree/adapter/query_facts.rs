//! Lazy semantic model and `SyntaxProperty` fact evaluation for `OxcTreeReader`.

use super::super::passes::{expressions, facts, semantics_locate};
use super::super::types::{
    EarlySemantic, ImportCache, LazySemantic, NativeLookup, OxcKind, OxcNode, OxcTreePoint,
    PatternEvalCtx, ResolveCtx, ScopingRef, StaticNameBytes,
};
use super::OxcTreeReader;
use core::cell::OnceCell;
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
    /// Borrow the active `Scoping` without triggering a second `SemanticBuilder` run.
    pub(super) fn with_scoping<R>(&self, inspect: impl FnOnce(ScopingRef<'_>) -> R) -> R {
        if let Some(full) = self.semantic.get() {
            return inspect(ScopingRef::Present(full.semantic.scoping()));
        }
        let guard = self.early_semantic.borrow();
        let scoping = match &*guard {
            EarlySemantic::Scoping(early) => ScopingRef::Present(early.scoping()),
            EarlySemantic::Empty => ScopingRef::Absent,
        };
        inspect(scoping)
    }

    /// Build or borrow the single lazy semantic model (dropping `early_semantic` first to halve peak memory).
    pub(super) fn ensure_semantic(&self) -> &LazySemantic<'ast> {
        self.semantic.get_or_init(|| {
            let early_stats = {
                let mut slot = self.early_semantic.borrow_mut();
                let stats = match &*slot {
                    EarlySemantic::Scoping(prev) => facts::EarlyStats::Recorded(prev.stats()),
                    EarlySemantic::Empty => facts::EarlyStats::Unmeasured,
                };
                *slot = EarlySemantic::Empty;
                stats
            };
            let tok = self.instruments.enter(OxcTreePoint::Cfg.into());
            let semantic =
                facts::build_semantic(&self.parsed.program, self.source_len, early_stats);
            let counts = facts::full_semantic_counts();
            self.instruments.leave(tok, &counts);
            let mut access_counts = self.early_counts.borrow_mut();
            access_counts.reads.clear();
            access_counts.reads.shrink_to(0);
            access_counts.writes.clear();
            access_counts.writes.shrink_to(0);
            self.locate_cache.borrow_mut().clear_symbol_caches();
            *self.imports.borrow_mut() = ImportCache::Unbuilt;
            LazySemantic {
                semantic,
                live: OnceCell::new(),
            }
        })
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
        self.with_scoping(|scoping_ref| {
            let ScopingRef::Present(scoping) = scoping_ref else {
                return FactBytesMatch::Absent;
            };
            facts::with_imports(&self.imports, &self.parsed.program, |imports| {
                let mut scratch = self.qname_scratch.borrow_mut();
                match expressions::with_qualified_name_str(
                    native,
                    scoping,
                    imports,
                    &mut scratch,
                    |text| inspect(text.as_bytes()),
                ) {
                    StaticNameBytes::Found(val) => FactBytesMatch::Found(val),
                    StaticNameBytes::Absent => FactBytesMatch::Absent,
                }
            })
        })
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
            return Ok(facts::eval_expression_fact(
                self.source,
                self.source_len,
                native,
                property,
                &mut pure_cache,
                &mut scratch,
            ));
        }
        if property == SyntaxProperty::QualifiedName {
            return Ok(self.with_scoping(|scoping_ref| {
                let ScopingRef::Present(scoping) = scoping_ref else {
                    return SyntaxValue::Absent;
                };
                facts::with_imports(&self.imports, &self.parsed.program, |imports| {
                    let mut scratch = self.qname_scratch.borrow_mut();
                    expressions::qualified_name_fact(native, scoping, imports, &mut scratch)
                })
            }));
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
            let mut regex_cache = self.regex_cache.borrow_mut();
            let mut locate_cache = self.locate_cache.borrow_mut();
            return Ok(self.with_scoping(|scoping| {
                facts::eval_pattern_fact(
                    PatternEvalCtx {
                        arena: self.arena,
                        source: self.source,
                        scoping,
                        root: self.root(),
                        source_len: self.source_len,
                    },
                    native,
                    property,
                    &mut regex_cache,
                    &mut locate_cache,
                )
            }));
        }
        if matches!(
            property,
            SyntaxProperty::FlowPath
                | SyntaxProperty::FlowReachable
                | SyntaxProperty::FlowImplicitReturn
        ) {
            return facts::flow_fact(self.ensure_semantic(), native, property);
        }
        Ok(self.binding_fact(native, property))
    }

    /// Evaluate `Binding*` and `ScopeId` properties, preferring `early_semantic` scoping when sufficient.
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
                return facts::with_imports(&self.imports, &self.parsed.program, |imports| {
                    semantics_locate::scoping_binding_kind_fact(
                        scoping,
                        self.root(),
                        self.source_len,
                        imports,
                        native,
                        &mut cache,
                    )
                })
                .unwrap_or(SyntaxValue::Absent);
            }
            let mut counts = self.early_counts.borrow_mut();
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
