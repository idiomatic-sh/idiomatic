//! Pure fact-projection and metadata helpers for `OxcTreeReader`.

use super::super::constants::{ALLOCATOR_RETAIN_BYTES, ESCAPE_MARKER};
use super::super::schemas;
use super::super::types::{
    EarlySyntaxStatus, LazySemantic, NativeLookup, NumericExactSpec, OxcExpressionEffect,
    OxcFactMiss, OxcKind, OxcNode, SourceText,
};
use super::{children, flow, semantics};
use crate::domain::extras::types::Extra;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use oxc_allocator::{Allocator, GetAddress as _};
use oxc_ast::AstKind;
use oxc_ast::ast::Program;
use oxc_cfg::InstructionKind;
use oxc_parser::ParserReturn;
use oxc_semantic::{NodeId, SemanticBuilder};
use oxc_span::GetSpan as _;
use ryo_language::author::concepts::decoded::types::FloatBits;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, NodeFacts, OperatorTag};
use ryo_language::{ByteSpan, Flag, KindBits, Offset, SyntaxProperty};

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
        OxcKind::AnnotatedVarDecl(decl) => {
            NativeLookup::Native(children::binding_kind(&decl.id))
        }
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

/// Build the per-file `KindMask` of lexical token kinds present in `parsed` and `source`.
pub(in super::super) fn build_token_kind_mask(
    parsed: &ParserReturn<'_>,
    source: SourceText<'_>,
) -> KindMask {
    let mut set = KindMask::default();
    set.extend([
        syntax_types::kind_bits(Kind::Extra(Extra::Whitespace)),
        syntax_types::kind_bits(Kind::Extra(Extra::Error)),
    ]);
    if parsed.program.hashbang.is_some() {
        set.extend([syntax_types::kind_bits(Kind::Extra(Extra::Hashbang))]);
    }
    for comment in &parsed.program.comments {
        set.extend([syntax_types::kind_bits(Kind::Token(if comment.is_line() {
            Token::Line
        } else {
            Token::Block
        }))]);
    }
    let bytes = source.0.as_bytes();
    for base in [
        Kind::Token(Token::Identifier),
        Kind::Token(Token::Keyword),
        Kind::Token(Token::Punctuator),
        Kind::Token(Token::Boolean),
        Kind::Token(Token::Null),
        Kind::Token(Token::JsxText),
    ] {
        schemas::mark_possible_lexical_kinds(&mut set, base);
    }
    if bytes.contains(&b'`') {
        schemas::mark_possible_lexical_kinds(&mut set, Kind::Token(Token::Template));
    }
    if bytes.iter().any(|&byte| byte == b'"' || byte == b'\'') {
        schemas::mark_possible_lexical_kinds(&mut set, Kind::Token(Token::String));
    }
    if bytes.contains(&b'/') {
        schemas::mark_possible_lexical_kinds(&mut set, Kind::Token(Token::RegularExpression));
    }
    if bytes.contains(&b'#') {
        schemas::mark_possible_lexical_kinds(&mut set, Kind::Token(Token::PrivateIdentifier));
    }
    if bytes.iter().any(u8::is_ascii_digit) {
        schemas::mark_possible_lexical_kinds(&mut set, Kind::Token(Token::Numeric));
    }
    set
}

/// Fast-path pure/observable classification before consulting the memoized `pure_cache`.
pub(in super::super) fn fast_expression_effect(
    kind: AstKind<'_>,
) -> Result<OxcExpressionEffect, OxcFactMiss> {
    if matches!(
        kind,
        AstKind::IdentifierReference(_)
            | AstKind::NumericLiteral(_)
            | AstKind::StringLiteral(_)
            | AstKind::BooleanLiteral(_)
            | AstKind::NullLiteral(_)
            | AstKind::BigIntLiteral(_)
            | AstKind::RegExpLiteral(_)
            | AstKind::ThisExpression(_)
    ) {
        return Ok(OxcExpressionEffect::Pure);
    }
    if matches!(
        kind,
        AstKind::CallExpression(_)
            | AstKind::NewExpression(_)
            | AstKind::UpdateExpression(_)
            | AstKind::AssignmentExpression(_)
            | AstKind::AwaitExpression(_)
            | AstKind::YieldExpression(_)
            | AstKind::TaggedTemplateExpression(_)
            | AstKind::ImportExpression(_)
    ) {
        return Ok(OxcExpressionEffect::Observable);
    }
    Err(OxcFactMiss::Dynamic)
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

/// Answer `StringDecoded`/`StringEscaped` across immutable `const` alias chains.
pub(in super::super) fn resolved_string_fact<'ast>(
    source: SourceText<'ast>,
    sem: &LazySemantic<'ast>,
    kind: AstKind<'ast>,
    property: SyntaxProperty,
) -> SyntaxValue {
    let Ok(resolved) = semantics::resolve_target(&sem.semantic, kind) else {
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
        return Ok(u32::try_from(block.index()).map_or(SyntaxValue::Absent, |idx| {
            SyntaxValue::Number(i64::from(idx).into())
        }));
    }
    if property == SyntaxProperty::FlowReachable {
        let live = sem
            .live
            .get_or_init(|| flow::reachable_blocks(&sem.semantic))
            .as_ref()
            .map_err(|err| *err)?;
        return Ok(live.get(block.index()).map_or(SyntaxValue::Absent, |&flag| {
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

/// Answer `Binding*` and `ScopeId` directly from Oxc's lazy semantic tables.
pub(in super::super) fn binding_or_scope_fact<'ast>(
    sem: &LazySemantic<'ast>,
    kind: AstKind<'ast>,
    property: SyntaxProperty,
) -> SyntaxValue {
    if matches!(
        property,
        SyntaxProperty::BindingDepth | SyntaxProperty::BindingTarget
    ) {
        let Ok(resolved) = semantics::resolve_target(&sem.semantic, kind) else {
            return SyntaxValue::Absent;
        };
        if property == SyntaxProperty::BindingDepth {
            return SyntaxValue::Number(resolved.depth.0.into());
        }
        return semantics::target_value(resolved).unwrap_or(SyntaxValue::Absent);
    }
    if property == SyntaxProperty::ScopeId {
        return resolve_node_id(sem, kind).map_or(SyntaxValue::Absent, |id| {
            SyntaxValue::Number(
                i64::from(sem.semantic.nodes().get_node(id).scope_id().raw().get()).into(),
            )
        });
    }
    let mut counts = sem.counts.borrow_mut();
    semantics::binding_fact(&sem.semantic, kind, property, &mut counts)
        .unwrap_or(SyntaxValue::Absent)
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

/// Collect Oxc semantic syntax-check diagnostics without building CFG or node tables.
pub(in super::super) fn collect_semantic_diagnostics(
    program: &Program<'_>,
    out: &mut Vec<ByteSpan>,
) -> EarlySyntaxStatus {
    let analysis = SemanticBuilder::new()
        .with_check_syntax_error(true)
        .with_build_nodes(false)
        .with_cfg(false)
        .build(program);
    if analysis.diagnostics.is_empty() {
        return EarlySyntaxStatus::Accepted;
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
    EarlySyntaxStatus::Rejected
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
