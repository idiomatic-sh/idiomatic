//! Stateless `SyntaxProperty` fact dispatch and lazy scoping guards for `OxcTreeReader`.

use super::super::constants::NEW_PREFIX;
use super::super::types::{
    NativeLookup, NodeKey, NumericExactSpec, OxcKind, OxcNode, PatternEvalCtx, ResolveCtx,
    ScopingRef, SemanticEdgeQuery, SourceText, StaticNameBytes,
};
use super::expressions::{self, ExprEvalBuffers, StaticNameLookup};
use super::expressions_key::ExprKeyBuffers;
use super::facts::{self, PatternEvalCaches};
use super::imports::{
    self as import_pass, ImportBindings, ImportNameLookup, ImportNext, ImportSymbolMatch,
    LocalImportName, QNameRoot,
};
use super::patterns_carrier::DirectPatternCheck;
use super::scratch::{LazyScoping, OxcFactBytes, OxcReaderScratch};
use super::semantics::TargetBytes;
use super::{patterns, patterns_carrier, semantics, semantics_locate};
use core::cell::{OnceCell, Ref};
use core::fmt::Write as _;
use oxc_allocator::{Allocator, GetAddress as _};
use oxc_ast::AstKind;
use oxc_ast::ast::Program;
use oxc_semantic::Scoping;
use ryo_language::author::types::ByteSlice;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::walk::concepts::syntax_tree::schema::{
    SEMANTIC_SUMMARY_HAS_IMPLICIT_RETURN, SEMANTIC_SUMMARY_HAS_UNREACHABLE_FLOW, SemanticEdge,
    SemanticSummaryMask, SyntaxFactBytes, SyntaxFactOwnedBytes,
};
use ryo_language::{Flag, Offset, SyntaxProperty};
use semantics_locate::BindingKindCtx;

/// Active `Scoping` borrow guard avoiding callback parameters on `OxcTreeReader`.
pub(in super::super) enum ActiveScoping<'a, 'ast> {
    /// Borrowed from the already-built full semantic model (`OnceCell`).
    Full(&'a Scoping),
    /// Borrowed from the lazily-built `Scoping`-only semantic model (`RefCell`).
    Lazy(Ref<'a, LazyScoping<'ast>>),
    /// Program is empty and has no scoping model.
    Absent,
}

impl ActiveScoping<'_, '_> {
    /// Borrow the underlying `ScopingRef` for the lifetime of this guard.
    #[inline]
    pub(in super::super) fn get(&self) -> ScopingRef<'_> {
        match self {
            Self::Full(scoping) => ScopingRef::Present(scoping),
            Self::Lazy(guard) => match &**guard {
                LazyScoping::Built(sem) => ScopingRef::Present(sem.scoping()),
                LazyScoping::Unbuilt => ScopingRef::Absent,
            },
            Self::Absent => ScopingRef::Absent,
        }
    }
}

/// File-level read-only context passed into stateless fact helpers.
#[derive(Clone, Copy)]
pub(in super::super) struct FileFactCtx<'a, 'ast> {
    /// Live Oxc arena (used for regex ASTs when queried).
    pub arena: &'ast Allocator,
    /// Validated UTF-8 source text.
    pub source: SourceText<'ast>,
    /// Source byte length.
    pub source_len: Offset,
    /// Precomputed root `OxcNode`.
    pub root: OxcNode<'ast>,
    /// Parsed Oxc program root.
    pub program: &'ast Program<'ast>,
    /// Lazy pure-AST ES import table.
    pub imports: &'a OnceCell<ImportBindings<'ast>>,
}

/// Outcome of attempting scoping-free `SyntaxFactBytes` resolution.
pub(in super::super) enum LocalBytesOutcome<'ast> {
    /// Resolved directly without invoking `oxc_semantic`.
    Resolved(SyntaxFactBytes<'ast>),
    /// Requires lazy `Scoping` (`QualifiedName`, alias `StringDecoded`, `BindingKind`, `BindingTarget`, `PatternFlags`).
    NeedsScoping(AstKind<'ast>),
}

/// Outcome of attempting scoping-free `SyntaxValue` evaluation.
pub(in super::super) enum LocalFactOutcome<'ast> {
    /// Resolved directly without invoking `oxc_semantic` or `decoder`.
    Resolved(SyntaxValue),
    /// Needs `DecodedServicePort` verification for `NumericExact`.
    NeedsDecoder(NumericExactSpec<'ast>),
    /// Needs pure-AST `flow_reach::analyze` for `FlowReachable`.
    NeedsFlowReach(AstKind<'ast>),
    /// Needs full `Semantic` + CFG model (`FlowPath`, `FlowImplicitReturn`, `ScopeId`).
    NeedsSemantic(AstKind<'ast>),
    /// Needs lazy `Scoping` (`QualifiedName`, alias strings, scoping patterns, `Binding*`).
    NeedsScoping(AstKind<'ast>),
}

/// Outcome of scoping-free `Pattern*` evaluation.
pub(super) enum DirectPatternResult {
    /// Property answered directly from cache or literal regex.
    Resolved(SyntaxValue),
    /// Node requires lazy `Scoping` to resolve a `RegExp` variable or non-literal argument.
    NeedsScoping,
}

/// Outcome of scoping-free `QualifiedName` evaluation.
pub(super) enum LocalQNameResult<'ast> {
    /// Resolved directly without `Scoping` (root identifier is not imported).
    Resolved(OxcFactBytes<'ast>),
    /// Root identifier matches an ES import name and requires `Scoping` to verify shadowing.
    NeedsScoping,
}

/// Resolve `SyntaxProperty::QualifiedName` into `OxcFactBytes` using `imports`, `scoping`, and `scratch`.
pub(in super::super) fn eval_qualified_name_bytes<'ast>(
    file: FileFactCtx<'_, 'ast>,
    scoping: ScopingRef<'_>,
    native: AstKind<'ast>,
    scratch: &mut OxcReaderScratch<'ast>,
) -> OxcFactBytes<'ast> {
    let QNameRoot::Ident(root) = import_pass::extract_qname_root(native, &mut scratch.qname_parts)
    else {
        scratch.reset_qname_parts();
        return OxcFactBytes::Absent;
    };
    let imports = file
        .imports
        .get_or_init(|| import_pass::collect_imports(file.program));
    let import_match =
        match import_pass::lookup_import_name(imports, LocalImportName(root.name.as_str())) {
            ImportNameLookup::Absent => ImportSymbolMatch::Absent,
            ImportNameLookup::Head(head) => match scoping {
                ScopingRef::Absent => ImportSymbolMatch::Absent,
                ScopingRef::Present(scopes) => root
                    .reference_id
                    .get()
                    .and_then(|ref_id| scopes.get_reference(ref_id).symbol_id())
                    .map_or(ImportSymbolMatch::Absent, |sym| {
                        import_pass::match_import_symbol(imports, ImportNext::Index(head), sym)
                    }),
            },
        };
    if scratch.qname_parts.is_empty()
        && let StaticNameBytes::Found(text) =
            import_pass::direct_qualified_name_str(root, import_match, imports)
    {
        scratch.reset_qname_parts();
        return OxcFactBytes::Borrowed(text);
    }
    let mut text = scratch.take_text_scratch();
    import_pass::write_qualified_name_str(
        root,
        &scratch.qname_parts,
        import_match,
        imports,
        &mut text,
    );
    scratch.reset_qname_parts();
    OxcFactBytes::Scratch(text)
}

/// Evaluate a `Pattern*` property directly when no `Scoping` is required.
pub(super) fn eval_pattern_direct<'ast>(
    file: FileFactCtx<'_, 'ast>,
    native: AstKind<'ast>,
    property: SyntaxProperty,
    scratch: &mut OxcReaderScratch<'ast>,
) -> DirectPatternResult {
    if !matches!(
        native,
        AstKind::RegExpLiteral(_)
            | AstKind::CallExpression(_)
            | AstKind::NewExpression(_)
            | AstKind::IdentifierReference(_)
    ) {
        return DirectPatternResult::Resolved(SyntaxValue::Absent);
    }
    let cache_key = NodeKey {
        ty: native.ty(),
        addr: native.address(),
    };
    if let Some(cached) = scratch.regex_cache.get(&cache_key) {
        return DirectPatternResult::Resolved(patterns::project_cached_pattern(cached, property));
    }
    if let AstKind::RegExpLiteral(lit) = native {
        let Ok(input) = patterns_carrier::literal_pattern_input(file.source, lit.span) else {
            return DirectPatternResult::Resolved(SyntaxValue::Absent);
        };
        return DirectPatternResult::Resolved(facts::cache_and_project_pattern(
            file.arena,
            file.source,
            native,
            property,
            &input,
            scratch.regex_cache,
        ));
    }
    if matches!(
        native,
        AstKind::CallExpression(_) | AstKind::NewExpression(_)
    ) {
        match patterns_carrier::check_direct_constructor(file.source, native) {
            DirectPatternCheck::NotCarrier => {
                return DirectPatternResult::Resolved(SyntaxValue::Absent);
            }
            DirectPatternCheck::Resolved(input) => {
                return DirectPatternResult::Resolved(facts::cache_and_project_pattern(
                    file.arena,
                    file.source,
                    native,
                    property,
                    &input,
                    scratch.regex_cache,
                ));
            }
            DirectPatternCheck::NeedsScoping => {}
        }
    }
    DirectPatternResult::NeedsScoping
}

/// Resolve `SyntaxProperty::QualifiedName` without `Scoping` when the root identifier is not imported.
pub(super) fn try_eval_local_qname<'ast>(
    file: FileFactCtx<'_, 'ast>,
    native: AstKind<'ast>,
    scratch: &mut OxcReaderScratch<'ast>,
) -> LocalQNameResult<'ast> {
    let QNameRoot::Ident(root) = import_pass::extract_qname_root(native, &mut scratch.qname_parts)
    else {
        scratch.reset_qname_parts();
        return LocalQNameResult::Resolved(OxcFactBytes::Absent);
    };
    let imports = file
        .imports
        .get_or_init(|| import_pass::collect_imports(file.program));
    if matches!(
        import_pass::lookup_import_name(imports, LocalImportName(root.name.as_str())),
        ImportNameLookup::Head(_)
    ) {
        scratch.reset_qname_parts();
        return LocalQNameResult::NeedsScoping;
    }
    if scratch.qname_parts.is_empty() {
        return LocalQNameResult::Resolved(OxcFactBytes::Borrowed(SourceText(root.name.as_str())));
    }
    let mut text = scratch.take_text_scratch();
    import_pass::write_qualified_name_str(
        root,
        &scratch.qname_parts,
        ImportSymbolMatch::Absent,
        imports,
        &mut text,
    );
    scratch.reset_qname_parts();
    LocalQNameResult::Resolved(OxcFactBytes::Scratch(text))
}

/// Attempt scoping-free `SyntaxFactBytes` resolution for `fact_bytes`.
pub(in super::super) fn eval_local_fact_bytes<'ast>(
    file: FileFactCtx<'_, 'ast>,
    node: OxcNode<'ast>,
    property: SyntaxProperty,
    scratch: &mut OxcReaderScratch<'ast>,
) -> LocalBytesOutcome<'ast> {
    if property == SyntaxProperty::StaticName {
        return LocalBytesOutcome::Resolved(
            match facts::lookup_static_name_fact(file.source, node) {
                StaticNameLookup::Borrowed(text) => {
                    SyntaxFactBytes::Borrowed(ByteSlice::from(text.0.as_bytes()))
                }
                StaticNameLookup::Absent => SyntaxFactBytes::Absent,
                StaticNameLookup::Numeric(value) => {
                    let mut text = scratch.take_text_scratch();
                    text.0.clear();
                    if let Err(err) = write!(text.0, "{}", value.0) {
                        debug_assert!(!err.to_string().is_empty(), "String write never fails");
                    }
                    let out = SyntaxFactBytes::from(text.0.as_str());
                    scratch.restore_text_scratch(text);
                    out
                }
            },
        );
    }
    let NativeLookup::Native(native) = facts::native_kind(node.kind) else {
        return LocalBytesOutcome::Resolved(SyntaxFactBytes::Absent);
    };
    match property {
        SyntaxProperty::QualifiedName => match try_eval_local_qname(file, native, scratch) {
            LocalQNameResult::Resolved(bytes) => {
                LocalBytesOutcome::Resolved(scratch.into_syntax_fact_bytes(bytes))
            }
            LocalQNameResult::NeedsScoping => LocalBytesOutcome::NeedsScoping(native),
        },
        SyntaxProperty::ExpressionKey => {
            let mut buffers = ExprKeyBuffers {
                scratch: &mut scratch.expr_scratch,
                stack: &mut scratch.expr_key_stack,
            };
            let digest = facts::eval_expression_key_digest(
                file.source,
                file.source_len,
                native,
                &mut buffers,
            );
            let bytes = match core::str::from_utf8(&digest.0) {
                Ok(text) => SyntaxFactBytes::from(text),
                Err(_) => SyntaxFactBytes::Owned(SyntaxFactOwnedBytes(digest.0.as_slice().into())),
            };
            LocalBytesOutcome::Resolved(bytes)
        }
        SyntaxProperty::StringDecoded => {
            if let Ok(decoded) = facts::direct_string_decoded(native) {
                return LocalBytesOutcome::Resolved(SyntaxFactBytes::Borrowed(ByteSlice::from(
                    decoded.0.as_bytes(),
                )));
            }
            if matches!(native, AstKind::IdentifierReference(_)) {
                LocalBytesOutcome::NeedsScoping(native)
            } else {
                LocalBytesOutcome::Resolved(SyntaxFactBytes::Absent)
            }
        }
        SyntaxProperty::PatternFlags => {
            match eval_pattern_direct(file, native, property, scratch) {
                DirectPatternResult::Resolved(SyntaxValue::Text(flag_text)) => {
                    LocalBytesOutcome::Resolved(SyntaxFactBytes::Text(flag_text))
                }
                DirectPatternResult::Resolved(
                    SyntaxValue::Absent
                    | SyntaxValue::Number(_)
                    | SyntaxValue::PatternStatus(_)
                    | SyntaxValue::BindingState(_)
                    | SyntaxValue::BindingAccess(_)
                    | SyntaxValue::Expression(_)
                    | SyntaxValue::FloatOrder { .. }
                    | SyntaxValue::Items(_),
                ) => LocalBytesOutcome::Resolved(SyntaxFactBytes::Absent),
                DirectPatternResult::NeedsScoping => LocalBytesOutcome::NeedsScoping(native),
            }
        }
        SyntaxProperty::BindingKind | SyntaxProperty::BindingTarget => {
            LocalBytesOutcome::NeedsScoping(native)
        }
        SyntaxProperty::StaticName
        | SyntaxProperty::ExpressionPure
        | SyntaxProperty::NumericRadix
        | SyntaxProperty::NumericValue
        | SyntaxProperty::NumericExact
        | SyntaxProperty::NumericDigits
        | SyntaxProperty::NumericSuffix
        | SyntaxProperty::NumericFloat
        | SyntaxProperty::RangeStart
        | SyntaxProperty::NumericOrder
        | SyntaxProperty::RangeEnd
        | SyntaxProperty::StringRaw
        | SyntaxProperty::StringEscaped
        | SyntaxProperty::DecorationTarget
        | SyntaxProperty::DecorationArguments
        | SyntaxProperty::DecorationItem
        | SyntaxProperty::PatternStatus
        | SyntaxProperty::PatternCharacter
        | SyntaxProperty::PatternClass
        | SyntaxProperty::PatternReference
        | SyntaxProperty::PatternIssue
        | SyntaxProperty::PatternSequence
        | SyntaxProperty::FlowPath
        | SyntaxProperty::FlowReachable
        | SyntaxProperty::FlowImplicitReturn
        | SyntaxProperty::BindingId
        | SyntaxProperty::BindingState
        | SyntaxProperty::BindingAccess
        | SyntaxProperty::BindingReads
        | SyntaxProperty::BindingWrites
        | SyntaxProperty::ScopeId
        | SyntaxProperty::BindingDeclaration
        | SyntaxProperty::BindingValueReads
        | SyntaxProperty::BindingDepth
        | SyntaxProperty::ConstantKey => LocalBytesOutcome::Resolved(SyntaxFactBytes::Absent),
    }
}

/// Evaluate scoping-backed `SyntaxFactBytes` properties after `eval_local_fact_bytes` returned `NeedsScoping`.
pub(in super::super) fn eval_scoping_fact_bytes<'ast>(
    file: FileFactCtx<'_, 'ast>,
    scoping: ScopingRef<'_>,
    native: AstKind<'ast>,
    property: SyntaxProperty,
    scratch: &mut OxcReaderScratch<'ast>,
) -> SyntaxFactBytes<'ast> {
    if property == SyntaxProperty::QualifiedName {
        let resolved = eval_qualified_name_bytes(file, scoping, native, scratch);
        return scratch.into_syntax_fact_bytes(resolved);
    }
    if property == SyntaxProperty::PatternFlags {
        let mut caches = PatternEvalCaches {
            regex_cache: scratch.regex_cache,
            locate_cache: &mut scratch.locate_cache,
        };
        let val = facts::eval_scoping_pattern_fact(
            PatternEvalCtx {
                arena: file.arena,
                source: file.source,
                scoping,
                root: file.root,
                source_len: file.source_len,
            },
            native,
            SyntaxProperty::PatternFlags,
            &mut caches,
        );
        return match val {
            SyntaxValue::Text(flag_text) => SyntaxFactBytes::Text(flag_text),
            SyntaxValue::Absent
            | SyntaxValue::Number(_)
            | SyntaxValue::PatternStatus(_)
            | SyntaxValue::BindingState(_)
            | SyntaxValue::BindingAccess(_)
            | SyntaxValue::Expression(_)
            | SyntaxValue::FloatOrder { .. }
            | SyntaxValue::Items(_) => SyntaxFactBytes::Absent,
        };
    }
    let ScopingRef::Present(scopes) = scoping else {
        return SyntaxFactBytes::Absent;
    };
    if property == SyntaxProperty::StringDecoded {
        let ctx = ResolveCtx {
            scopes,
            root: file.root,
            source_len: file.source_len,
        };
        return match facts::resolved_string_decoded(ctx, native, &mut scratch.locate_cache) {
            Ok(decoded) => SyntaxFactBytes::Borrowed(ByteSlice::from(decoded.0.as_bytes())),
            Err(_) => SyntaxFactBytes::Absent,
        };
    }
    if property == SyntaxProperty::BindingKind {
        if !matches!(
            native,
            AstKind::IdentifierReference(_) | AstKind::BindingIdentifier(_)
        ) {
            return SyntaxFactBytes::Absent;
        }
        let bk_ctx = BindingKindCtx {
            root: file.root,
            source: file.source,
            source_len: file.source_len,
            program: file.program,
            imports: file.imports,
        };
        return match semantics_locate::scoping_binding_kind_str(
            scopes,
            bk_ctx,
            native,
            &mut scratch.locate_cache,
        ) {
            Ok(label) => SyntaxFactBytes::Borrowed(ByteSlice::from(label.0.as_bytes())),
            Err(_) => SyntaxFactBytes::Absent,
        };
    }
    if property == SyntaxProperty::BindingTarget {
        if !matches!(native, AstKind::IdentifierReference(_)) {
            return SyntaxFactBytes::Absent;
        }
        let ctx = ResolveCtx {
            scopes,
            root: file.root,
            source_len: file.source_len,
        };
        let target = match semantics_locate::resolve_target_from_scoping(
            ctx,
            native,
            &mut scratch.locate_cache,
        ) {
            Ok(resolved) => semantics::target_bytes(resolved),
            Err(_) => TargetBytes::Absent,
        };
        return match target {
            TargetBytes::Absent => SyntaxFactBytes::Absent,
            TargetBytes::Direct(name) => {
                SyntaxFactBytes::Borrowed(ByteSlice::from(name.0.as_bytes()))
            }
            TargetBytes::NewCtor(name) => {
                let mut text = scratch.take_text_scratch();
                text.0.clear();
                text.0.push_str(NEW_PREFIX);
                text.0.push_str(name.0);
                let out = SyntaxFactBytes::from(text.0.as_str());
                scratch.restore_text_scratch(text);
                out
            }
        };
    }
    SyntaxFactBytes::Absent
}

/// Attempt scoping-free `SyntaxValue` evaluation for `SyntaxTreeServicePort::fact`.
pub(in super::super) fn eval_local_fact<'ast>(
    file: FileFactCtx<'_, 'ast>,
    node: OxcNode<'ast>,
    property: SyntaxProperty,
    scratch: &mut OxcReaderScratch<'ast>,
) -> LocalFactOutcome<'ast> {
    let NativeLookup::Native(native) = facts::native_kind(node.kind) else {
        if let OxcKind::SyntheticIdentifier(span) = node.kind
            && property == SyntaxProperty::StaticName
        {
            return LocalFactOutcome::Resolved(SyntaxValue::Text(
                span.source_text(file.source.0).into(),
            ));
        }
        return LocalFactOutcome::Resolved(SyntaxValue::Absent);
    };
    if matches!(
        property,
        SyntaxProperty::ExpressionKey | SyntaxProperty::ExpressionPure
    ) {
        let mut buffers = ExprEvalBuffers {
            pure_cache: scratch.pure_cache,
            scratch: &mut scratch.expr_scratch,
            effect_stack: &mut scratch.effect_stack,
            key_stack: &mut scratch.expr_key_stack,
        };
        return LocalFactOutcome::Resolved(facts::eval_expression_fact(
            file.source,
            file.source_len,
            native,
            property,
            &mut buffers,
        ));
    }
    if property == SyntaxProperty::QualifiedName {
        return match try_eval_local_qname(file, native, scratch) {
            LocalQNameResult::Resolved(OxcFactBytes::Borrowed(text)) => {
                LocalFactOutcome::Resolved(SyntaxValue::Text(text.0.into()))
            }
            LocalQNameResult::Resolved(OxcFactBytes::Scratch(text)) => {
                let val = SyntaxValue::Text(text.0.as_str().into());
                scratch.restore_text_scratch(text);
                LocalFactOutcome::Resolved(val)
            }
            LocalQNameResult::Resolved(OxcFactBytes::Absent) => {
                LocalFactOutcome::Resolved(SyntaxValue::Absent)
            }
            LocalQNameResult::NeedsScoping => LocalFactOutcome::NeedsScoping(native),
        };
    }
    if property == SyntaxProperty::NumericExact {
        return LocalFactOutcome::NeedsDecoder(facts::numeric_exact_spec(file.source, native));
    }
    if matches!(
        property,
        SyntaxProperty::StaticName | SyntaxProperty::NumericRadix | SyntaxProperty::NumericValue
    ) {
        return LocalFactOutcome::Resolved(expressions::literal_or_name_fact(
            file.source,
            native,
            property,
        ));
    }
    if matches!(
        property,
        SyntaxProperty::StringDecoded | SyntaxProperty::StringEscaped
    ) {
        if let Ok(direct) = facts::direct_string_fact(file.source, native, property) {
            return LocalFactOutcome::Resolved(direct);
        }
        return if matches!(native, AstKind::IdentifierReference(_)) {
            LocalFactOutcome::NeedsScoping(native)
        } else {
            LocalFactOutcome::Resolved(SyntaxValue::Absent)
        };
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
        return match eval_pattern_direct(file, native, property, scratch) {
            DirectPatternResult::Resolved(val) => LocalFactOutcome::Resolved(val),
            DirectPatternResult::NeedsScoping => LocalFactOutcome::NeedsScoping(native),
        };
    }
    if property == SyntaxProperty::FlowReachable {
        return LocalFactOutcome::NeedsFlowReach(native);
    }
    if matches!(
        property,
        SyntaxProperty::FlowPath | SyntaxProperty::FlowImplicitReturn | SyntaxProperty::ScopeId
    ) {
        return LocalFactOutcome::NeedsSemantic(native);
    }
    LocalFactOutcome::NeedsScoping(native)
}

/// Evaluate scoping-backed `SyntaxValue` properties after `eval_local_fact` returned `NeedsScoping`.
pub(in super::super) fn eval_scoping_fact<'ast>(
    file: FileFactCtx<'_, 'ast>,
    scoping: ScopingRef<'_>,
    native: AstKind<'ast>,
    property: SyntaxProperty,
    scratch: &mut OxcReaderScratch<'ast>,
) -> SyntaxValue {
    if property == SyntaxProperty::QualifiedName {
        return match eval_qualified_name_bytes(file, scoping, native, scratch) {
            OxcFactBytes::Borrowed(text) => SyntaxValue::Text(text.0.into()),
            OxcFactBytes::Scratch(text) => {
                let val = SyntaxValue::Text(text.0.as_str().into());
                scratch.restore_text_scratch(text);
                val
            }
            OxcFactBytes::Absent => SyntaxValue::Absent,
        };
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
        let mut caches = PatternEvalCaches {
            regex_cache: scratch.regex_cache,
            locate_cache: &mut scratch.locate_cache,
        };
        return facts::eval_scoping_pattern_fact(
            PatternEvalCtx {
                arena: file.arena,
                source: file.source,
                scoping,
                root: file.root,
                source_len: file.source_len,
            },
            native,
            property,
            &mut caches,
        );
    }
    let ScopingRef::Present(scopes) = scoping else {
        return SyntaxValue::Absent;
    };
    if matches!(
        property,
        SyntaxProperty::StringDecoded | SyntaxProperty::StringEscaped
    ) {
        let ctx = ResolveCtx {
            scopes,
            root: file.root,
            source_len: file.source_len,
        };
        return facts::resolved_string_fact(
            file.source,
            ctx,
            native,
            property,
            &mut scratch.locate_cache,
        );
    }
    if matches!(
        property,
        SyntaxProperty::BindingDepth | SyntaxProperty::BindingTarget
    ) {
        if !matches!(native, AstKind::IdentifierReference(_)) {
            return SyntaxValue::Absent;
        }
        let ctx = ResolveCtx {
            scopes,
            root: file.root,
            source_len: file.source_len,
        };
        return facts::target_binding_fact(ctx, native, property, &mut scratch.locate_cache);
    }
    if !matches!(
        native,
        AstKind::IdentifierReference(_) | AstKind::BindingIdentifier(_)
    ) {
        return SyntaxValue::Absent;
    }
    if property == SyntaxProperty::BindingKind {
        let bk_ctx = BindingKindCtx {
            root: file.root,
            source: file.source,
            source_len: file.source_len,
            program: file.program,
            imports: file.imports,
        };
        return semantics_locate::scoping_binding_kind_str(
            scopes,
            bk_ctx,
            native,
            &mut scratch.locate_cache,
        )
        .map_or(SyntaxValue::Absent, |label| {
            SyntaxValue::Text(label.0.into())
        });
    }
    facts::scoping_binding_fact(scopes, native, property, scratch.access_counts)
}

/// Build a `SemanticEdgeQuery` ignoring ancestor collection.
#[inline]
pub(in super::super) const fn edge_query_ignore_ancestors(
    root: OxcNode<'_>,
    source_len: Offset,
    edge: SemanticEdge,
) -> SemanticEdgeQuery<'_> {
    SemanticEdgeQuery {
        root,
        source_len,
        edge,
        track_ancestors: Flag::Lowered,
    }
}

/// Build a `SemanticEdgeQuery` collecting root-to-target ancestors.
#[inline]
pub(in super::super) const fn edge_query_with_ancestors(
    root: OxcNode<'_>,
    source_len: Offset,
    edge: SemanticEdge,
) -> SemanticEdgeQuery<'_> {
    SemanticEdgeQuery {
        root,
        source_len,
        edge,
        track_ancestors: Flag::Raised,
    }
}

/// Resolve the file-level semantic summary mask from an active scoping reference.
#[inline]
pub(in super::super) fn resolve_semantic_summary(scoping: ScopingRef<'_>) -> SemanticSummaryMask {
    match scoping {
        ScopingRef::Present(scopes) => semantics::compute_semantic_summary(scopes),
        ScopingRef::Absent => {
            SEMANTIC_SUMMARY_HAS_UNREACHABLE_FLOW | SEMANTIC_SUMMARY_HAS_IMPLICIT_RETURN
        }
    }
}
