//! Pure fact-projection and metadata helpers for `OxcTreeReader`.

use super::super::constants::{ALLOCATOR_RETAIN_BYTES, ESCAPE_MARKER};
use super::super::types::{
    AccessCounts, CachedPattern, EarlySyntaxCheck, ImportCache, ImportTable, LazySemantic,
    NativeLookup, NodeKey, NumericExactSpec, OxcExpressionEffect, OxcFactMiss, OxcKind, OxcNode,
    PatternEvalCtx, ResolveCtx, ScopingRef, SourceText, StaticNameBytes,
};
use super::{children, expressions, flow, patterns, semantics, semantics_locate, token_mask};
use crate::domain::fields::types::Field;
use crate::domain::syntax::types::{self as syntax_types, DecodedDigits, Kind, WrittenDigits};
use oxc_allocator::{Address, Allocator, GetAddress as _};
use oxc_ast::AstKind;
use oxc_ast::ast::Program;
use oxc_cfg::InstructionKind;
use oxc_parser::ParserReturn;
use oxc_semantic::{NodeId, Scoping, Semantic, SemanticBuilder, Stats};
use oxc_span::GetSpan as _;
use rustc_hash::FxHashMap;
use ryo_language::author::concepts::decoded::interface::DecodedServicePort;
use ryo_language::author::concepts::decoded::types::FloatBits;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::walk::concepts::syntax_tree::schema::{
    FactBytesMatch, KindMask, NodeFacts, OperatorTag,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, SyntaxPropertyMask,
};
use ryo_language::{
    ByteSpan, CountName, FieldCode, Flag, KindBits, MeasurementCount, NameText, Offset,
    SyntaxProperty,
};

/// Typed per-file semantic construction counters reported through `Instruments::leave`.
#[derive(Clone, Copy)]
pub(in super::super) enum OxcTreeCount {
    /// Early `SemanticBuilder::build` executions performed during `EarlyErrors`.
    EarlySemanticBuilds,
    /// Scopes constructed by the early semantic pass.
    EarlySemanticScopes,
    /// Symbols constructed by the early semantic pass.
    EarlySemanticSymbols,
    /// References constructed by the early semantic pass.
    EarlySemanticReferences,
    /// Full `SemanticBuilder::build` executions (with `AstNodes`) performed lazily.
    FullSemanticBuilds,
    /// Full `SemanticBuilder::build` executions that also constructed a `ControlFlowGraph`.
    CfgBuilds,
}

impl From<OxcTreeCount> for CountName {
    fn from(count: OxcTreeCount) -> Self {
        match count {
            OxcTreeCount::EarlySemanticBuilds => "early_semantic_builds".into(),
            OxcTreeCount::EarlySemanticScopes => "early_semantic_scopes".into(),
            OxcTreeCount::EarlySemanticSymbols => "early_semantic_symbols".into(),
            OxcTreeCount::EarlySemanticReferences => "early_semantic_references".into(),
            OxcTreeCount::FullSemanticBuilds => "full_semantic_builds".into(),
            OxcTreeCount::CfgBuilds => "cfg_builds".into(),
        }
    }
}

/// Format exact `MeasurementCount` totals for one `EarlyErrors` semantic check.
pub(in super::super) fn early_semantic_counts(
    check: &EarlySyntaxCheck<'_>,
) -> [MeasurementCount; 4] {
    let (builds, scopes, symbols, refs) = match check {
        EarlySyntaxCheck::Empty => (0_u64, 0_u64, 0_u64, 0_u64),
        EarlySyntaxCheck::Accepted(sem) => {
            let stats = sem.stats();
            (
                1_u64,
                u64::from(stats.scopes),
                u64::from(stats.symbols),
                u64::from(stats.references),
            )
        }
        EarlySyntaxCheck::Rejected => (1_u64, 0_u64, 0_u64, 0_u64),
    };
    [
        MeasurementCount {
            name: OxcTreeCount::EarlySemanticBuilds.into(),
            value: builds.into(),
        },
        MeasurementCount {
            name: OxcTreeCount::EarlySemanticScopes.into(),
            value: scopes.into(),
        },
        MeasurementCount {
            name: OxcTreeCount::EarlySemanticSymbols.into(),
            value: symbols.into(),
        },
        MeasurementCount {
            name: OxcTreeCount::EarlySemanticReferences.into(),
            value: refs.into(),
        },
    ]
}

/// Format exact `MeasurementCount` totals for one lazy full `Semantic` + `Cfg` build.
pub(in super::super) fn full_semantic_counts() -> [MeasurementCount; 2] {
    [
        MeasurementCount {
            name: OxcTreeCount::FullSemanticBuilds.into(),
            value: 1_u64.into(),
        },
        MeasurementCount {
            name: OxcTreeCount::CfgBuilds.into(),
            value: 1_u64.into(),
        },
    ]
}

/// Reset the Oxc arena after every file and drop oversized chunks above `ALLOCATOR_RETAIN_BYTES`.
pub(in super::super) fn reset_arena(arena: &mut Allocator) {
    arena.reset();
    if arena.capacity() > ALLOCATOR_RETAIN_BYTES {
        *arena = Allocator::default();
    }
}

/// Project `NodeFacts` from an `OxcNode` handle.
#[inline]
pub(in super::super) fn node_facts_of(node: OxcNode<'_>) -> NodeFacts {
    NodeFacts {
        kind: syntax_types::kind_bits(Kind::Node(node.node)),
        field: node.field,
        tag: if node.tag_raw.0 == u16::MAX {
            OperatorTag::Absent
        } else {
            OperatorTag::Kind(KindBits(node.tag_raw.0))
        },
        span: node.span,
    }
}

/// Extract the underlying native `AstKind` for fact evaluation.
pub(in super::super) fn native_kind(kind: OxcKind<'_>) -> NativeLookup<'_> {
    match kind {
        OxcKind::Native(native) => NativeLookup::Native(native),
        OxcKind::AnnotatedParam(param) | OxcKind::AnnotatedParamBare(param) => {
            NativeLookup::Native(children::binding_kind(&param.pattern))
        }
        OxcKind::AnnotatedRest(rest) => {
            NativeLookup::Native(AstKind::BindingRestElement(&rest.rest))
        }
        OxcKind::AnnotatedCatch(param) => {
            NativeLookup::Native(children::binding_kind(&param.pattern))
        }
        OxcKind::AnnotatedVarDecl(decl) => NativeLookup::Native(children::binding_kind(&decl.id)),
        OxcKind::ParameterProperty(_)
        | OxcKind::ParameterDefault(_)
        | OxcKind::AssignTargetDefault(_)
        | OxcKind::SyntheticIdentifier(_) => NativeLookup::Synthetic,
    }
}

/// Resolve `NodeId` for any native `AstKind` in O(1) directly from Oxc's node slot.
pub(in super::super) fn resolve_node_id<'ast>(
    sem: &LazySemantic<'ast>,
    kind: AstKind<'ast>,
) -> Result<NodeId, OxcFactMiss> {
    let id = kind.node_id();
    let nodes = sem.semantic.nodes();
    if id.index() >= nodes.len() {
        return Err(OxcFactMiss::Dynamic);
    }
    let stored = nodes.get_node(id).kind();
    if stored.ty() == kind.ty() && stored.address() == kind.address() {
        Ok(id)
    } else {
        Err(OxcFactMiss::Dynamic)
    }
}

/// Build the exact per-file `KindMask` of lexical token kinds present in `parsed` and `source`.
pub(in super::super) fn build_token_kind_mask<'ast>(
    parsed: &'ast ParserReturn<'ast>,
    source: SourceText<'_>,
    source_len: Offset,
) -> KindMask {
    token_mask::collect_token_kinds(parsed, source, source_len)
}

/// Run `inspect` against the lazily populated shared-prefix ES import table for the active semantic model.
pub(in super::super) fn with_imports<R>(
    cache: &core::cell::RefCell<ImportCache>,
    program: &Program<'_>,
    inspect: impl FnOnce(&ImportTable) -> R,
) -> R {
    let mut guard = cache.borrow_mut();
    if matches!(*guard, ImportCache::Unbuilt) {
        *guard = ImportCache::Built(expressions::collect_imports(program));
    }
    match &*guard {
        ImportCache::Built(table) => inspect(table),
        ImportCache::Unbuilt => {
            let empty = ImportTable {
                modules: Vec::new(),
                by_symbol: FxHashMap::default(),
            };
            inspect(&empty)
        }
    }
}

/// Evaluate `SyntaxProperty::StaticName` as borrowed UTF-8 bytes without heap allocation.
#[inline]
pub(in super::super) fn with_static_name_fact_bytes<R>(
    source: SourceText<'_>,
    node: OxcNode<'_>,
    mut inspect: impl FnMut(&[u8]) -> R,
) -> FactBytesMatch<R> {
    if let NativeLookup::Native(native) = native_kind(node.kind) {
        match expressions::with_static_name_bytes(native, source, inspect) {
            StaticNameBytes::Found(value) => FactBytesMatch::Found(value),
            StaticNameBytes::Absent => FactBytesMatch::Absent,
        }
    } else if let OxcKind::SyntheticIdentifier(span) = node.kind {
        FactBytesMatch::Found(inspect(span.source_text(source.0).as_bytes()))
    } else {
        FactBytesMatch::Absent
    }
}

/// Evaluate `SyntaxProperty::NumericExact` through `decoder`.
pub(in super::super) fn numeric_exact_value<D>(
    source: SourceText<'_>,
    decoder: &D,
    native: AstKind<'_>,
) -> SyntaxValue
where
    D: DecodedServicePort,
{
    match numeric_exact_spec(source, native) {
        NumericExactSpec::Absent => SyntaxValue::Absent,
        NumericExactSpec::Exact => SyntaxValue::Number(1_i64.into()),
        NumericExactSpec::Check(raw, bits) => {
            let digits = WrittenDigits::from(NameText::from(raw.0));
            let exact = match DecodedDigits::from(&digits) {
                DecodedDigits::Text(text) => decoder.exact_digits(text, bits) == Flag::Raised,
                DecodedDigits::Unavailable => false,
            };
            SyntaxValue::Number(i64::from(exact).into())
        }
    }
}

/// Evaluate `ExpressionKey` or memoized `ExpressionPure` directly on the live AST.
pub(in super::super) fn eval_expression_fact<'ast>(
    source: SourceText<'_>,
    source_len: Offset,
    kind: AstKind<'ast>,
    property: SyntaxProperty,
    pure_cache: &mut FxHashMap<Address, OxcExpressionEffect>,
    scratch: &mut Vec<OxcNode<'ast>>,
) -> SyntaxValue {
    if property == SyntaxProperty::ExpressionPure {
        scratch.clear();
        let effect = expressions::expression_effect(kind, source_len, pure_cache, scratch);
        return SyntaxValue::Number(i64::from(effect == OxcExpressionEffect::Pure).into());
    }
    scratch.clear();
    expressions::expression_key_with(kind, source, source_len, scratch)
}

/// Evaluate `Pattern*` properties with carrier validation and `NodeKey`-keyed caching.
pub(in super::super) fn eval_pattern_fact<'ast>(
    ctx: PatternEvalCtx<'_, 'ast>,
    kind: AstKind<'ast>,
    property: SyntaxProperty,
    regex_cache: &mut FxHashMap<NodeKey, CachedPattern>,
    locate_cache: &mut semantics_locate::LocateCache<'ast>,
) -> SyntaxValue {
    if !matches!(
        kind,
        AstKind::RegExpLiteral(_)
            | AstKind::CallExpression(_)
            | AstKind::NewExpression(_)
            | AstKind::IdentifierReference(_)
    ) {
        return SyntaxValue::Absent;
    }
    let cache_key = NodeKey {
        ty: kind.ty(),
        addr: kind.address(),
    };
    if let Some(cached) = regex_cache.get(&cache_key) {
        return patterns::project_cached_pattern(cached, property);
    }
    let input = if let AstKind::RegExpLiteral(lit) = kind {
        let Ok(parsed) = patterns::literal_pattern_input(ctx.source, lit.span) else {
            return SyntaxValue::Absent;
        };
        parsed
    } else {
        let ScopingRef::Present(scopes) = ctx.scoping else {
            return SyntaxValue::Absent;
        };
        let resolve_ctx = ResolveCtx {
            scopes,
            root: ctx.root,
            source_len: ctx.source_len,
        };
        let Ok(resolved) =
            semantics_locate::resolve_target_from_scoping(resolve_ctx, kind, locate_cache)
        else {
            return SyntaxValue::Absent;
        };
        let Ok(parsed) = patterns::constructor_pattern_input(
            resolve_ctx,
            ctx.source,
            resolved.target,
            locate_cache,
        ) else {
            return SyntaxValue::Absent;
        };
        parsed
    };
    let cached = patterns::parse_pattern(ctx.arena, ctx.source, kind.span(), &input);
    let value = patterns::project_cached_pattern(&cached, property);
    drop(regex_cache.insert(cache_key, cached));
    value
}

/// Classify `SyntaxProperty::NumericExact` input for decoder verification.
pub(in super::super) fn numeric_exact_spec<'a>(
    source: SourceText<'a>,
    kind: AstKind<'_>,
) -> NumericExactSpec<'a> {
    let AstKind::NumericLiteral(lit) = kind else {
        return NumericExactSpec::Absent;
    };
    let raw = kind.span().source_text(source.0);
    if raw.len() <= 15 && raw.bytes().all(|byte| byte.is_ascii_digit()) {
        return NumericExactSpec::Exact;
    }
    NumericExactSpec::Check(SourceText(raw), FloatBits::from(lit.value.to_bits()))
}

/// Answer `StringDecoded`/`StringEscaped` directly on a literal without building semantics.
pub(in super::super) fn direct_string_fact(
    source: SourceText<'_>,
    kind: AstKind<'_>,
    property: SyntaxProperty,
) -> Result<SyntaxValue, OxcFactMiss> {
    let decoded = semantics::decoded_string(kind)?;
    Ok(if property == SyntaxProperty::StringDecoded {
        SyntaxValue::Text(decoded.0.into())
    } else {
        SyntaxValue::Number(
            i64::from(kind.span().source_text(source.0).contains(ESCAPE_MARKER)).into(),
        )
    })
}

/// Answer `StringDecoded`/`StringEscaped` across immutable `const` alias chains using `Scoping`.
pub(in super::super) fn resolved_string_fact<'ast>(
    source: SourceText<'ast>,
    ctx: ResolveCtx<'_, 'ast>,
    kind: AstKind<'ast>,
    property: SyntaxProperty,
    cache: &mut semantics_locate::LocateCache<'ast>,
) -> SyntaxValue {
    let Ok(resolved) = semantics_locate::resolve_target_from_scoping(ctx, kind, cache) else {
        return SyntaxValue::Absent;
    };
    let Ok(decoded) = semantics::decoded_string(resolved.target) else {
        return SyntaxValue::Absent;
    };
    if property == SyntaxProperty::StringDecoded {
        SyntaxValue::Text(decoded.0.into())
    } else {
        SyntaxValue::Number(
            i64::from(
                resolved
                    .target
                    .span()
                    .source_text(source.0)
                    .contains(ESCAPE_MARKER),
            )
            .into(),
        )
    }
}

/// Answer `FlowPath`, `FlowReachable`, or `FlowImplicitReturn` from `sem`.
pub(in super::super) fn flow_fact<'ast>(
    sem: &LazySemantic<'ast>,
    kind: AstKind<'ast>,
    property: SyntaxProperty,
) -> Result<SyntaxValue, WalkError> {
    let Ok(node_id) = resolve_node_id(sem, kind) else {
        return Ok(SyntaxValue::Absent);
    };
    let block = sem.semantic.nodes().cfg_id(node_id);
    if property == SyntaxProperty::FlowPath {
        return Ok(
            u32::try_from(block.index()).map_or(SyntaxValue::Absent, |idx| {
                SyntaxValue::Number(i64::from(idx).into())
            }),
        );
    }
    if property == SyntaxProperty::FlowReachable {
        let live = sem
            .live
            .get_or_init(|| flow::reachable_blocks(&sem.semantic))
            .as_ref()
            .map_err(|err| *err)?;
        return Ok(live
            .get(block.index())
            .map_or(SyntaxValue::Absent, |&flag| {
                SyntaxValue::Number(i64::from(flag == Flag::Raised).into())
            }));
    }
    let cfg = sem.semantic.cfg().ok_or(WalkError::Library)?;
    let implicit = cfg
        .basic_block(block)
        .instructions()
        .iter()
        .any(|inst| matches!(inst.kind, InstructionKind::ImplicitReturn));
    Ok(SyntaxValue::Number(i64::from(implicit).into()))
}

/// Answer `Scoping`-only `Binding*` facts directly without constructing `AstNodes` or `CFG`.
pub(in super::super) fn scoping_binding_fact(
    scoping: &Scoping,
    kind: AstKind<'_>,
    property: SyntaxProperty,
    counts: &mut AccessCounts,
) -> SyntaxValue {
    semantics::scoping_binding_fact(scoping, kind, property, counts).unwrap_or(SyntaxValue::Absent)
}

/// Answer `BindingDepth` or `BindingTarget` from `Scoping` + `LocateCache` (zero `AstNodes`/`CFG`).
pub(in super::super) fn target_binding_fact<'ast>(
    ctx: ResolveCtx<'_, 'ast>,
    kind: AstKind<'ast>,
    property: SyntaxProperty,
    cache: &mut semantics_locate::LocateCache<'ast>,
) -> SyntaxValue {
    let Ok(resolved) = semantics_locate::resolve_target_from_scoping(ctx, kind, cache) else {
        return SyntaxValue::Absent;
    };
    if property == SyntaxProperty::BindingDepth {
        return SyntaxValue::Number(resolved.depth.0.into());
    }
    semantics::target_value(resolved).unwrap_or(SyntaxValue::Absent)
}

/// Answer `ScopeId` from Oxc's lazy `AstNodes` table.
pub(in super::super) fn scope_id_fact<'ast>(
    sem: &LazySemantic<'ast>,
    kind: AstKind<'ast>,
) -> SyntaxValue {
    resolve_node_id(sem, kind).map_or(SyntaxValue::Absent, |id| {
        SyntaxValue::Number(
            i64::from(sem.semantic.nodes().get_node(id).scope_id().raw().get()).into(),
        )
    })
}

/// Push first-label diagnostic spans from a parsed `ParserReturn` into `out`.
pub(in super::super) fn collect_parse_diagnostics(
    parsed: &ParserReturn<'_>,
    out: &mut Vec<ByteSpan>,
) {
    for issue in &parsed.diagnostics {
        if let Some(label) = issue.labels.as_slice().first() {
            let start = label.offset();
            let end = label.offset().saturating_add(label.len());
            out.push(ByteSpan {
                start: Offset::from(start),
                end: Offset::from(end),
            });
        }
    }
}

/// Check ECMAScript early syntax errors without constructing `AstNodes` or a `ControlFlowGraph`.
pub(in super::super) fn collect_semantic_diagnostics<'ast>(
    program: &'ast Program<'ast>,
    source_bytes: Offset,
    out: &mut Vec<ByteSpan>,
) -> EarlySyntaxCheck<'ast> {
    if program.body.is_empty() && program.directives.is_empty() {
        return EarlySyntaxCheck::Empty;
    }
    let bytes = u32::from(source_bytes);
    let stats = Stats::new(
        (bytes / 12).max(16),
        (bytes / 120).max(4),
        (bytes / 48).max(8),
        (bytes / 24).max(8),
    );
    let analysis = SemanticBuilder::new()
        .with_check_syntax_error(true)
        .with_build_nodes(false)
        .with_cfg(false)
        .with_stats(stats)
        .build(program);
    if analysis.diagnostics.is_empty() {
        return EarlySyntaxCheck::Accepted(Box::new(analysis.semantic));
    }
    for issue in &analysis.diagnostics {
        if let Some(label) = issue.labels.as_slice().first() {
            let start = label.offset();
            let end = label.offset().saturating_add(label.len());
            out.push(ByteSpan {
                start: Offset::from(start),
                end: Offset::from(end),
            });
        }
    }
    EarlySyntaxCheck::Rejected
}

/// Observed `oxc_semantic::Stats` captured before dropping `EarlySemantic` on lazy full build.
#[derive(Clone, Copy)]
pub(in super::super) enum EarlyStats {
    /// Exact counts recorded from the dropped early `Scoping`-only semantic pass.
    Recorded(Stats),
    /// Program had no early semantic model (empty file).
    Unmeasured,
}

/// Lazily build the full `Semantic` model (with `AstNodes` and CFG) on first `ScopeId`/CFG query.
///
/// The caller drops `EarlySemantic` BEFORE calling `build_semantic`, so two `Semantic` models
/// are never retained in memory simultaneously.
pub(in super::super) fn build_semantic<'ast>(
    program: &'ast Program<'ast>,
    source_bytes: Offset,
    early: EarlyStats,
) -> Semantic<'ast> {
    let stats = match early {
        EarlyStats::Recorded(prev) => prev,
        EarlyStats::Unmeasured => {
            if program.body.is_empty() && program.directives.is_empty() {
                Stats::new(4, 1, 1, 1)
            } else {
                let bytes = u32::from(source_bytes);
                Stats::new(
                    (bytes / 12).max(16),
                    (bytes / 120).max(4),
                    (bytes / 48).max(8),
                    (bytes / 24).max(8),
                )
            }
        }
    };
    SemanticBuilder::new()
        .with_build_nodes(true)
        .with_cfg(true)
        .with_stats(stats)
        .build(program)
        .semantic
}

/// Whether `property` is unsupported by the TypeScript Oxc adapter (strict fail-loud refusal).
pub(in super::super) const fn property_supported(property: SyntaxProperty) -> Flag {
    match property {
        SyntaxProperty::NumericDigits
        | SyntaxProperty::NumericSuffix
        | SyntaxProperty::NumericFloat
        | SyntaxProperty::RangeStart
        | SyntaxProperty::NumericOrder
        | SyntaxProperty::RangeEnd
        | SyntaxProperty::StringRaw
        | SyntaxProperty::DecorationTarget
        | SyntaxProperty::DecorationArguments
        | SyntaxProperty::DecorationItem => Flag::Lowered,
        SyntaxProperty::ExpressionKey
        | SyntaxProperty::ExpressionPure
        | SyntaxProperty::StaticName
        | SyntaxProperty::QualifiedName
        | SyntaxProperty::NumericRadix
        | SyntaxProperty::NumericValue
        | SyntaxProperty::NumericExact
        | SyntaxProperty::StringDecoded
        | SyntaxProperty::StringEscaped
        | SyntaxProperty::PatternStatus
        | SyntaxProperty::PatternFlags
        | SyntaxProperty::PatternCharacter
        | SyntaxProperty::PatternClass
        | SyntaxProperty::PatternReference
        | SyntaxProperty::PatternIssue
        | SyntaxProperty::PatternSequence
        | SyntaxProperty::FlowPath
        | SyntaxProperty::FlowReachable
        | SyntaxProperty::FlowImplicitReturn
        | SyntaxProperty::BindingId
        | SyntaxProperty::BindingKind
        | SyntaxProperty::BindingState
        | SyntaxProperty::BindingAccess
        | SyntaxProperty::BindingReads
        | SyntaxProperty::BindingWrites
        | SyntaxProperty::ScopeId
        | SyntaxProperty::BindingDeclaration
        | SyntaxProperty::BindingValueReads
        | SyntaxProperty::BindingDepth
        | SyntaxProperty::BindingTarget => Flag::Raised,
    }
}

/// Immutable capability contract for the TypeScript/JavaScript Oxc adapter.
pub(in super::super) fn capabilities() -> ProviderCapabilities {
    let supported_properties = SyntaxPropertyMask::ALL
        .without(SyntaxProperty::NumericDigits)
        .without(SyntaxProperty::NumericSuffix)
        .without(SyntaxProperty::NumericFloat)
        .without(SyntaxProperty::RangeStart)
        .without(SyntaxProperty::NumericOrder)
        .without(SyntaxProperty::RangeEnd)
        .without(SyntaxProperty::StringRaw)
        .without(SyntaxProperty::DecorationTarget)
        .without(SyntaxProperty::DecorationArguments)
        .without(SyntaxProperty::DecorationItem);
    let mut multi_valued_fields = MultiValuedFields::EMPTY;
    for field in [
        Field::Arguments,
        Field::Attributes,
        Field::Body,
        Field::Cases,
        Field::Children,
        Field::Consequent,
        Field::Declarations,
        Field::Decorators,
        Field::ElementTypes,
        Field::Elements,
        Field::Expressions,
        Field::Extends,
        Field::Implements,
        Field::Members,
        Field::Parameters,
        Field::Params,
        Field::Properties,
        Field::Quasis,
        Field::Specifiers,
        Field::Types,
    ] {
        multi_valued_fields.insert(FieldCode::from(field));
    }
    ProviderCapabilities {
        supported_properties,
        token_properties: supported_properties,
        static_name_raw_bytes: RawNameNormalization::VerbatimOrBackslashEscaped,
        multi_valued_fields,
    }
}
