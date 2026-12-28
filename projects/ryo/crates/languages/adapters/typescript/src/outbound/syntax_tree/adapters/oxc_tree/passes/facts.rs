//! Pure fact-projection and metadata helpers for `OxcTreeReader`.

mod nesting;

pub(in super::super) use self::nesting::{NestingCheck, check_delimiter_nesting};

use super::super::constants::{ALLOCATOR_RETAIN_BYTES, ESCAPE_MARKER};
use super::super::schemas;
use super::super::types::{
    AccessCounts, CachedPattern, DeferredFacts, InlineDigest, LazySemantic, NativeLookup, NodeKey,
    NumericExactSpec, OxcExpressionEffect, OxcFactMiss, OxcKind, OxcNode, PatternEvalCtx,
    ResolveCtx, ScopingRef, SourceText,
};
use super::{
    children, expressions, patterns, patterns_carrier, semantics, semantics_locate, token_mask,
};
use crate::domain::fields::types::Field;
use crate::domain::syntax::types::{self as syntax_types, DecodedDigits, Kind, WrittenDigits};
use oxc_allocator::{Allocator, GetAddress as _};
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
use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, NodeFacts, OperatorTag};
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers,
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxPropertyMask,
};
use ryo_language::{
    ByteSpan, CountName, FieldCode, Flag, KindBits, MeasurementCount, NameText, Offset,
    SyntaxProperty,
};

/// Typed per-file semantic construction counters reported through `Instruments::leave`.
#[derive(Clone, Copy)]
pub(in super::super) enum OxcTreeCount {
    /// Lazy `Scoping`-only `SemanticBuilder::build` executions performed on demand.
    ScopingSemanticBuilds,
    /// Scopes constructed by the lazy `Scoping`-only semantic pass.
    ScopingSemanticScopes,
    /// Symbols constructed by the lazy `Scoping`-only semantic pass.
    ScopingSemanticSymbols,
    /// References constructed by the lazy `Scoping`-only semantic pass.
    ScopingSemanticReferences,
    /// Full `SemanticBuilder::build` executions (with `AstNodes`) performed lazily.
    FullSemanticBuilds,
    /// Full `SemanticBuilder::build` executions that also constructed a `ControlFlowGraph`.
    CfgBuilds,
}

impl From<OxcTreeCount> for CountName {
    fn from(count: OxcTreeCount) -> Self {
        match count {
            OxcTreeCount::ScopingSemanticBuilds => "scoping_semantic_builds".into(),
            OxcTreeCount::ScopingSemanticScopes => "scoping_semantic_scopes".into(),
            OxcTreeCount::ScopingSemanticSymbols => "scoping_semantic_symbols".into(),
            OxcTreeCount::ScopingSemanticReferences => "scoping_semantic_references".into(),
            OxcTreeCount::FullSemanticBuilds => "full_semantic_builds".into(),
            OxcTreeCount::CfgBuilds => "cfg_builds".into(),
        }
    }
}

/// Format exact `MeasurementCount` totals for one lazy `Scoping`-only semantic build.
pub(in super::super) fn scoping_semantic_counts(sem: &Semantic<'_>) -> [MeasurementCount; 4] {
    let stats = sem.stats();
    [
        MeasurementCount {
            name: OxcTreeCount::ScopingSemanticBuilds.into(),
            value: 1_u64.into(),
        },
        MeasurementCount {
            name: OxcTreeCount::ScopingSemanticScopes.into(),
            value: u64::from(stats.scopes).into(),
        },
        MeasurementCount {
            name: OxcTreeCount::ScopingSemanticSymbols.into(),
            value: u64::from(stats.symbols).into(),
        },
        MeasurementCount {
            name: OxcTreeCount::ScopingSemanticReferences.into(),
            value: u64::from(stats.references).into(),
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

/// Project `NodeFacts` from an already-materialized `OxcNode` handle.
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

/// Resolve the exact `ByteSpan` of `node`, materializing deferred spans on demand.
#[inline]
pub(in super::super) fn resolve_node_span(node: OxcNode<'_>, source_len: Offset) -> ByteSpan {
    if node.facts_state == DeferredFacts::Materialized {
        return node.span;
    }
    if let OxcKind::Native(kind) = node.kind {
        let mut raw = kind.span();
        if let AstKind::TemplateElement(elem) = kind {
            raw.start = raw.start.saturating_sub(1);
            raw.end = (raw.end + if elem.tail { 1 } else { 2 }).min(u32::from(source_len));
        }
        schemas::byte_span(raw)
    } else {
        node.span
    }
}

/// Project `NodeFacts` from any `OxcNode` handle, resolving deferred span/tag on demand.
#[inline]
pub(in super::super) fn node_facts_of_resolved(node: OxcNode<'_>, source_len: Offset) -> NodeFacts {
    if node.facts_state == DeferredFacts::Materialized {
        return node_facts_of(node);
    }
    NodeFacts {
        kind: syntax_types::kind_bits(Kind::Node(node.node)),
        field: node.field,
        tag: schemas::operator_tag(node.node, node.kind),
        span: resolve_node_span(node, source_len),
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

/// Evaluate `SyntaxProperty::StaticName` as borrowed UTF-8 bytes without heap allocation.
#[inline]
pub(in super::super) fn with_static_name_fact_bytes<R>(
    source: SourceText<'_>,
    node: OxcNode<'_>,
    mut inspect: impl FnMut(&[u8]) -> R,
) -> expressions::StaticNameLookup<R> {
    if let NativeLookup::Native(native) = native_kind(node.kind) {
        expressions::with_static_name_bytes(native, source, inspect)
    } else if let OxcKind::SyntheticIdentifier(span) = node.kind {
        expressions::StaticNameLookup::Found(inspect(span.source_text(source.0).as_bytes()))
    } else {
        expressions::StaticNameLookup::Absent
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
    buffers: &mut expressions::ExprEvalBuffers<'_, 'ast>,
) -> SyntaxValue {
    if property == SyntaxProperty::ExpressionPure {
        buffers.scratch.clear();
        let effect = expressions::expression_effect(kind, source_len, buffers);
        return SyntaxValue::Number(i64::from(effect == OxcExpressionEffect::Pure).into());
    }
    buffers.scratch.clear();
    let mut key_bufs = expressions::ExprKeyBuffers {
        scratch: buffers.scratch,
        stack: buffers.key_stack,
    };
    expressions::expression_key_with(kind, source, source_len, &mut key_bufs)
}

/// Evaluate `ExpressionKey` directly into a stack-allocated 22-byte UTF-8 digest.
pub(in super::super) fn eval_expression_key_digest<'ast>(
    source: SourceText<'_>,
    source_len: Offset,
    kind: AstKind<'ast>,
    buffers: &mut expressions::ExprKeyBuffers<'_, 'ast>,
) -> InlineDigest {
    buffers.scratch.clear();
    expressions::expression_key_digest(kind, source, source_len, buffers)
}

/// Bundled mutable regex and target-location caches for scoping-backed pattern evaluation.
pub(in super::super) struct PatternEvalCaches<'a, 'ast> {
    /// Cached parsed regex patterns keyed by node address.
    pub(in super::super) regex_cache: &'a mut FxHashMap<NodeKey, CachedPattern>,
    /// Lazy target-location cache for symbol and initializer resolution.
    pub(in super::super) locate_cache: &'a mut semantics_locate::LocateCache<'ast>,
}

/// Parse and cache one already-prepared regex `OxcPatternInput` without invoking `oxc_semantic`.
pub(in super::super) fn cache_and_project_pattern(
    arena: &Allocator,
    source: SourceText<'_>,
    kind: AstKind<'_>,
    property: SyntaxProperty,
    input: &super::super::types::OxcPatternInput<'_>,
    regex_cache: &mut FxHashMap<NodeKey, CachedPattern>,
) -> SyntaxValue {
    let cache_key = NodeKey {
        ty: kind.ty(),
        addr: kind.address(),
    };
    let cached = patterns::parse_pattern(arena, source, kind.span(), input);
    let value = patterns::project_cached_pattern(&cached, property);
    drop(regex_cache.insert(cache_key, cached));
    value
}

/// Evaluate `Pattern*` properties that require `Scoping` (global receiver check or alias resolution).
pub(in super::super) fn eval_scoping_pattern_fact<'ast>(
    ctx: PatternEvalCtx<'_, 'ast>,
    kind: AstKind<'ast>,
    property: SyntaxProperty,
    caches: &mut PatternEvalCaches<'_, 'ast>,
) -> SyntaxValue {
    let ScopingRef::Present(scopes) = ctx.scoping else {
        return SyntaxValue::Absent;
    };
    let resolve_ctx = ResolveCtx {
        scopes,
        root: ctx.root,
        source_len: ctx.source_len,
    };
    let Ok(resolved) =
        semantics_locate::resolve_target_from_scoping(resolve_ctx, kind, caches.locate_cache)
    else {
        return SyntaxValue::Absent;
    };
    let Ok(input) = patterns_carrier::constructor_pattern_input(
        resolve_ctx,
        ctx.source,
        resolved.target,
        caches.locate_cache,
    ) else {
        return SyntaxValue::Absent;
    };
    cache_and_project_pattern(
        ctx.arena,
        ctx.source,
        kind,
        property,
        &input,
        caches.regex_cache,
    )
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

/// Answer `StringDecoded` directly as borrowed `&str` on a literal without building semantics.
#[inline]
pub(in super::super) fn direct_string_decoded(
    kind: AstKind<'_>,
) -> Result<SourceText<'_>, OxcFactMiss> {
    semantics::decoded_string(kind)
}

/// Answer `StringDecoded` across immutable `const` alias chains as borrowed `&str` using `Scoping`.
pub(in super::super) fn resolved_string_decoded<'ast>(
    ctx: ResolveCtx<'_, 'ast>,
    kind: AstKind<'ast>,
    cache: &mut semantics_locate::LocateCache<'ast>,
) -> Result<SourceText<'ast>, OxcFactMiss> {
    let resolved = semantics_locate::resolve_target_from_scoping(ctx, kind, cache)?;
    semantics::decoded_string(resolved.target)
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

/// Answer `FlowPath` or `FlowImplicitReturn` from `sem`.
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

/// Whether `oxc_semantic::SemanticBuilder` will allocate `AstNodes`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum NodePrealloc {
    /// `with_build_nodes(false)`: preallocate zero `AstNodes` entries.
    SkipNodes,
    /// `with_build_nodes(true)`: preallocate estimated `AstNodes` entries.
    BuildNodes,
}

/// Estimate `oxc_semantic::Stats` from source byte size to skip `Stats::count`'s extra AST pass.
fn estimated_stats(program: &Program<'_>, source_bytes: Offset, nodes_mode: NodePrealloc) -> Stats {
    if program.body.is_empty() && program.directives.is_empty() {
        let nodes = if nodes_mode == NodePrealloc::BuildNodes {
            4_u32
        } else {
            0_u32
        };
        Stats::new(nodes, 1, 1, 1)
    } else {
        let bytes = u32::from(source_bytes);
        let nodes = if nodes_mode == NodePrealloc::BuildNodes {
            (bytes / 18).max(16)
        } else {
            0_u32
        };
        Stats::new(
            nodes,
            (bytes / 240).max(4),
            (bytes / 140).max(8),
            (bytes / 48).max(8),
        )
    }
}

/// Lazily build a lightweight `Scoping`-only `Semantic` model (zero `AstNodes`, zero `CFG`).
pub(in super::super) fn build_scoping_semantic<'ast>(
    program: &'ast Program<'ast>,
    source_bytes: Offset,
) -> Semantic<'ast> {
    SemanticBuilder::new()
        .with_check_syntax_error(false)
        .with_build_nodes(false)
        .with_cfg(false)
        .with_stats(estimated_stats(
            program,
            source_bytes,
            NodePrealloc::SkipNodes,
        ))
        .build(program)
        .semantic
}

/// Observed `oxc_semantic::Stats` captured before dropping `LazyScoping` on lazy full build.
#[derive(Clone, Copy)]
pub(in super::super) enum ScopingStats {
    /// Exact counts recorded from the dropped lazy `Scoping`-only semantic pass.
    Recorded(Stats),
    /// No prior `Scoping`-only model existed for this file.
    Unmeasured,
}

/// Lazily build the full `Semantic` model (with `AstNodes` and CFG) on first `ScopeId`/CFG query.
///
/// The caller drops any prior `LazyScoping` BEFORE calling `build_semantic`, so two `Semantic`
/// models are never retained in memory simultaneously.
pub(in super::super) fn build_semantic<'ast>(
    program: &'ast Program<'ast>,
    source_bytes: Offset,
    prev: ScopingStats,
) -> Semantic<'ast> {
    let stats = match prev {
        ScopingStats::Recorded(recorded) => recorded,
        ScopingStats::Unmeasured => {
            estimated_stats(program, source_bytes, NodePrealloc::BuildNodes)
        }
    };
    SemanticBuilder::new()
        .with_check_syntax_error(false)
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
        | SyntaxProperty::BindingTarget
        | SyntaxProperty::ConstantKey => Flag::Raised,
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
        string_decoded_source: StringDecodedSource::AliasResolved,
        multi_valued_fields,
        escape_introducers: EscapeIntroducers::Backslash,
        binding_target_source: BindingTargetSource::MayBeSynthetic,
        scoped_directives: DirectiveSupport::Unsupported,
        binding_root_axis: BindingRootSupport::Supported,
    }
}
