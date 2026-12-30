//! Secondary dispatch helpers for `RuffTreeReader` fact, byte-slice, context, and anchor queries.

use super::super::constants::{IDENTITY_PREFIX, STUB_EXTENSION};
use super::super::schemas;
use super::super::types::{
    FactBytesSlice, ManifestDiagnostic, PyNode, PyTokenKindMasks, SourceText,
};
use super::binding_target;
use super::dismantle::StringAnnotations;
use super::facts::{self, LocalFactBytes};
use super::facts_numeric;
use super::reader_facts;
use super::semantic::OccLookup;
use super::semantic_types::SemanticTarget;
use super::storage::{FileAnnotations, RuffFileContext, RuffReaderScratch};
use super::{annotations, token_masks};
use crate::settings::PythonTargetVersion;
use ruff_python_ast::token::{Token as RuffToken, TokenKind};
use ruff_python_ast::{Mod, PySourceType, PythonVersion};
use ruff_python_parser::Parsed;
use ryo_language::ProviderCapabilities;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::walk::concepts::syntax_tree::schema::{
    BindingNodeFilter, NodeFacts, NodeLookup, SyntaxFactBytes, SyntaxToken,
};
use ryo_language::walk::concepts::syntax_tree_provider::types::ProviderIdentity;
use ryo_language::{ByteSpan, Flag, NameText, Offset, SyntaxProperty};

/// Validate file name and byte length before reading Python source inside `open_tree`.
#[inline]
pub(in super::super) fn validate_source_len(
    file: NameText<'_>,
    source: ByteSlice<'_>,
) -> Result<Offset, WalkError> {
    if file.0.as_bytes().contains(&0) {
        return Err(WalkError::Library);
    }
    let Ok(len) = u32::try_from(<&[u8]>::from(source).len()) else {
        return Err(WalkError::Library);
    };
    Ok(Offset::from(len))
}

/// Format the version-tagged provider identity string for `version`.
pub(in super::super) fn build_provider_identity(version: PythonTargetVersion) -> ProviderIdentity {
    let tag = schemas::target_version_tag(version);
    let mut identity = String::with_capacity(IDENTITY_PREFIX.len() + tag.len());
    identity.push_str(IDENTITY_PREFIX);
    identity.push_str(tag);
    ProviderIdentity::from(identity)
}

/// Forward the Python capability contract for `SyntaxTreeRuffTreeAdapter::capabilities`.
#[inline]
pub(in super::super) fn capabilities() -> ProviderCapabilities {
    facts::capabilities()
}

/// Iterate all parse and unsupported-syntax diagnostic byte spans from `parsed`.
pub(in super::super) fn parse_error_spans(
    parsed: &Parsed<Mod>,
) -> impl Iterator<Item = ByteSpan> + '_ {
    let parse_errs = parsed.errors().iter().map(|err| ByteSpan {
        start: Offset::from(err.location.start().to_u32()),
        end: Offset::from(err.location.end().to_u32()),
    });
    let unsupported = parsed
        .unsupported_syntax_errors()
        .iter()
        .map(|err| ByteSpan {
            start: Offset::from(err.range.start().to_u32()),
            end: Offset::from(err.range.end().to_u32()),
        });
    parse_errs.chain(unsupported)
}

/// Evaluate a scratch-formatted local fact into an owned `SyntaxValue`.
pub(in super::super) fn eval_scratch_value<'ast>(
    file: &RuffFileContext<'ast>,
    node: PyNode<'ast>,
    property: SyntaxProperty,
    scratch: &mut RuffReaderScratch<'ast>,
) -> SyntaxValue {
    let source = reader_facts::node_source(node, file.source, file.annotations);
    let mut text = scratch.take_text_scratch();
    let found = facts::write_scratch_fact(node.ast, source, property, &mut text);
    let val = if found == Flag::Raised {
        SyntaxValue::Text(text.0.as_str().into())
    } else {
        SyntaxValue::Absent
    };
    scratch.restore_text_scratch(text);
    val
}

/// Outcome of attempting scratch-free node-local `SyntaxFactBytes` resolution.
pub(in super::super) enum DirectLocalFactBytes<'ast> {
    /// Resolved directly without borrowing mutable scratch.
    Resolved(SyntaxFactBytes<'ast>),
    /// Requires formatting through worker-local `TextScratch`.
    NeedsScratch,
}

/// Attempt scratch-free node-local `SyntaxFactBytes` resolution for `StaticName`, `StringDecoded`, `NumericDigits`, or `NumericOrder`.
#[inline]
pub(in super::super) fn direct_local_fact_bytes<'ast>(
    file: &RuffFileContext<'ast>,
    node: PyNode<'ast>,
    property: SyntaxProperty,
) -> DirectLocalFactBytes<'ast> {
    if property == SyntaxProperty::NumericOrder {
        return DirectLocalFactBytes::Resolved(facts_numeric::numeric_order_fact_bytes(node.ast));
    }
    let source = reader_facts::node_source(node, file.source, file.annotations);
    match facts::local_fact_bytes(node.ast, source, property) {
        LocalFactBytes::Found(b) => DirectLocalFactBytes::Resolved(SyntaxFactBytes::Borrowed(b)),
        LocalFactBytes::Absent => DirectLocalFactBytes::Resolved(SyntaxFactBytes::Absent),
        LocalFactBytes::NeedsScratch => DirectLocalFactBytes::NeedsScratch,
    }
}

/// Format a scratch-backed node-local property directly into `SyntaxFactBytes` and restore scratch.
#[inline]
pub(in super::super) fn format_local_fact_bytes<'ast>(
    file: &RuffFileContext<'ast>,
    node: PyNode<'ast>,
    property: SyntaxProperty,
    scratch: &mut RuffReaderScratch<'ast>,
) -> SyntaxFactBytes<'ast> {
    let source = reader_facts::node_source(node, file.source, file.annotations);
    let mut text = scratch.take_text_scratch();
    let found = facts::write_scratch_fact(node.ast, source, property, &mut text);
    let out = if found == Flag::Raised {
        SyntaxFactBytes::from(text.0.as_str())
    } else {
        SyntaxFactBytes::Absent
    };
    scratch.restore_text_scratch(text);
    out
}

/// Resolve `BindingKind` directly into a zero-copy `'static` `SyntaxFactBytes::Borrowed` slice.
#[inline]
pub(in super::super) fn resolve_binding_kind_fact_bytes(
    occ: OccLookup,
    scratch: &RuffReaderScratch<'_>,
) -> SyntaxFactBytes<'static> {
    match scratch.semantic.binding_kind_bytes_for_occ(occ) {
        FactBytesSlice::Found(b) => SyntaxFactBytes::Borrowed(b),
        FactBytesSlice::Absent => SyntaxFactBytes::Absent,
    }
}

/// Resolve `BindingTarget` directly into inline-capable `SyntaxFactBytes` without a render buffer copy.
#[inline]
pub(in super::super) fn resolve_binding_target_fact_bytes(
    occ: OccLookup,
    scratch: &RuffReaderScratch<'_>,
) -> Result<SyntaxFactBytes<'static>, WalkError> {
    binding_target::binding_target_fact_bytes_for_occ(
        scratch.semantic,
        occ,
        scratch.binding_targets,
    )
}

/// Compute lexical token presence/adjacency masks for a syntax-error lexical view.
#[inline]
pub(in super::super) fn build_lexical_masks(
    source: SourceText<'_>,
    tokens: &[RuffToken],
) -> PyTokenKindMasks {
    let empty = annotations::empty();
    token_masks::build_token_kind_masks(ManifestDiagnostic::Valid, source, tokens, &empty)
}

/// Compute lexical token presence/adjacency/absent-node masks for a parsed Python file.
#[inline]
pub(in super::super) fn build_file_masks(file: &RuffFileContext<'_>) -> PyTokenKindMasks {
    token_masks::build_token_kind_masks(
        file.manifest_error,
        file.source,
        file.parsed.tokens(),
        file.annotations,
    )
}

/// Evaluate a non-semantic local `SyntaxProperty` fact (including scratch-formatted keys).
#[inline]
pub(in super::super) fn resolve_local_fact<'ast>(
    file: &RuffFileContext<'ast>,
    node: PyNode<'ast>,
    property: SyntaxProperty,
    scratch: &mut RuffReaderScratch<'ast>,
) -> Result<SyntaxValue, WalkError> {
    if matches!(
        property,
        SyntaxProperty::ExpressionKey | SyntaxProperty::ConstantKey
    ) {
        return Ok(eval_scratch_value(file, node, property, scratch));
    }
    facts::node_fact(
        node.ast,
        reader_facts::node_source(node, file.source, file.annotations),
        property,
    )
}

/// Evaluate a semantic occurrence or `BindingTarget` fact once `semantic` (and optionally `binding_targets`) is built.
#[inline]
pub(in super::super) fn resolve_semantic_fact<'ast>(
    file: &RuffFileContext<'ast>,
    node: PyNode<'ast>,
    property: SyntaxProperty,
    occ: OccLookup,
    scratch: &RuffReaderScratch<'ast>,
) -> Result<SyntaxValue, WalkError> {
    if property == SyntaxProperty::BindingTarget {
        return binding_target::query_binding_target_for_occ(
            scratch.semantic,
            occ,
            scratch.binding_targets,
        );
    }
    let target = reader_facts::node_target(node, file.source_len);
    Ok(scratch.semantic.query_for_occ(occ, target, property))
}

/// Build a `RuffFileContext` for a `pyproject.toml` manifest walk.
#[inline]
pub(in super::super) fn manifest_file_context<'a>(
    parsed: &'a Parsed<Mod>,
    empty: &'a StringAnnotations,
    source: SourceText<'a>,
    source_len: Offset,
    target_version: PythonVersion,
) -> RuffFileContext<'a> {
    RuffFileContext {
        parsed,
        annotations: empty,
        source,
        source_len,
        source_type: PySourceType::Python,
        target_version,
        manifest_error: schemas::validate_pyproject(source),
    }
}

/// Build a `RuffFileContext` for a parsed Python module walk.
#[inline]
pub(in super::super) fn parsed_file_context<'a>(
    parsed: &'a Parsed<Mod>,
    collected: &'a FileAnnotations,
    source: SourceText<'a>,
    source_len: Offset,
    target_version: PythonVersion,
) -> RuffFileContext<'a> {
    RuffFileContext {
        parsed,
        annotations: &collected.annotations,
        source,
        source_len,
        source_type: collected.source_type,
        target_version,
        manifest_error: ManifestDiagnostic::Valid,
    }
}

/// Locate a resolved semantic anchor target via `scratch.locate_cache`.
#[inline]
pub(in super::super) fn locate_anchor<'ast>(
    root: PyNode<'ast>,
    file: &RuffFileContext<'ast>,
    target: SemanticTarget,
    scratch: &mut RuffReaderScratch<'ast>,
) -> NodeLookup<PyNode<'ast>> {
    scratch
        .locate_cache
        .locate_node(root, file.source_len, file.annotations, target)
}

/// Build `NodeFacts` for `node` inside `file`.
#[inline]
pub(in super::super) fn node_facts_of<'ast>(
    file: &RuffFileContext<'ast>,
    node: PyNode<'ast>,
) -> NodeFacts {
    NodeFacts {
        kind: node.kind,
        field: node.field_code,
        tag: schemas::operator_tag(node.ast),
        span: reader_facts::node_span(node, file.source_len, file.annotations),
    }
}

/// Collect binding nodes matching `filter` for `file` using `scratch.semantic`.
#[inline]
pub(in super::super) fn collect_binding_nodes_for_file<'ast>(
    root: PyNode<'ast>,
    file: &RuffFileContext<'ast>,
    scratch: &RuffReaderScratch<'ast>,
    filter: BindingNodeFilter,
    out: &mut Vec<PyNode<'ast>>,
) {
    reader_facts::collect_binding_nodes(
        root,
        file.source_len,
        file.annotations,
        scratch.semantic,
        filter,
        out,
    );
}

/// Evaluate `token_fact` span-validation and property-support guard before delegating to `fact`.
#[inline]
pub(in super::super) fn token_fact_guard(
    file: &RuffFileContext<'_>,
    owner: PyNode<'_>,
    token: SyntaxToken,
    property: SyntaxProperty,
) -> Result<Flag, WalkError> {
    if facts::is_supported_property(property) == Flag::Lowered {
        return Err(WalkError::Unsupported);
    }
    Ok(
        if reader_facts::node_span(owner, file.source_len, file.annotations) == token.span {
            Flag::Raised
        } else {
            Flag::Lowered
        },
    )
}

/// Resolve Python source dialect and collect PEP 484 stringized annotations when string tokens exist.
pub(in super::super) fn collect_file_annotations(
    file: NameText<'_>,
    tokens: &[RuffToken],
    module: &Mod,
    source: SourceText<'_>,
) -> FileAnnotations {
    let has_string = tokens.iter().any(|tok| tok.kind() == TokenKind::String);
    if file.0.ends_with(STUB_EXTENSION) {
        FileAnnotations {
            source_type: PySourceType::Stub,
            annotations: if has_string {
                annotations::collect_stub_annotations(module, source)
            } else {
                annotations::empty()
            },
        }
    } else {
        FileAnnotations {
            source_type: PySourceType::Python,
            annotations: if has_string {
                annotations::collect_module_annotations(module, source)
            } else {
                annotations::empty()
            },
        }
    }
}

/// Closed dispatch route for `RuffTreeReader::fact_bytes`.
pub(in super::super) enum FactBytesRoute {
    /// Resolve `QualifiedName` lazily via semantic analysis.
    QualifiedName,
    /// Resolve a node-local textual or key property.
    Local,
    /// Resolve `BindingKind` via semantic analysis.
    BindingKind,
    /// Resolve `BindingTarget` via semantic and binding-target analysis.
    BindingTarget,
    /// Supported non-textual property yielding `SyntaxFactBytes::Absent`.
    NonTextual,
    /// Property unsupported by the Python provider.
    Unsupported,
}

/// Classify `property` into its zero-copy `fact_bytes` dispatch route.
#[inline]
pub(in super::super) const fn fact_bytes_route(property: SyntaxProperty) -> FactBytesRoute {
    match property {
        SyntaxProperty::QualifiedName => FactBytesRoute::QualifiedName,
        SyntaxProperty::StaticName
        | SyntaxProperty::StringDecoded
        | SyntaxProperty::NumericDigits
        | SyntaxProperty::ExpressionKey
        | SyntaxProperty::ConstantKey
        | SyntaxProperty::NumericOrder => FactBytesRoute::Local,
        SyntaxProperty::BindingKind => FactBytesRoute::BindingKind,
        SyntaxProperty::BindingTarget => FactBytesRoute::BindingTarget,
        SyntaxProperty::StringRaw
        | SyntaxProperty::StringEscaped
        | SyntaxProperty::NumericValue
        | SyntaxProperty::NumericFloat
        | SyntaxProperty::NumericRadix
        | SyntaxProperty::ExpressionPure
        | SyntaxProperty::BindingId
        | SyntaxProperty::BindingState
        | SyntaxProperty::BindingAccess
        | SyntaxProperty::BindingReads
        | SyntaxProperty::BindingValueReads
        | SyntaxProperty::BindingDepth
        | SyntaxProperty::BindingWrites
        | SyntaxProperty::BindingDeclaration
        | SyntaxProperty::ScopeId => FactBytesRoute::NonTextual,
        SyntaxProperty::NumericSuffix
        | SyntaxProperty::NumericExact
        | SyntaxProperty::RangeStart
        | SyntaxProperty::RangeEnd
        | SyntaxProperty::DecorationTarget
        | SyntaxProperty::DecorationArguments
        | SyntaxProperty::DecorationItem
        | SyntaxProperty::FlowReachable
        | SyntaxProperty::FlowImplicitReturn
        | SyntaxProperty::FlowPath
        | SyntaxProperty::PatternStatus
        | SyntaxProperty::PatternFlags
        | SyntaxProperty::PatternCharacter
        | SyntaxProperty::PatternClass
        | SyntaxProperty::PatternReference
        | SyntaxProperty::PatternSequence
        | SyntaxProperty::PatternIssue => FactBytesRoute::Unsupported,
    }
}

/// Check property support for `RuffLexicalReader::token_fact`.
#[inline]
pub(in super::super) fn lexical_token_fact(
    property: SyntaxProperty,
) -> Result<SyntaxValue, WalkError> {
    if facts::is_supported_property(property) == Flag::Lowered {
        return Err(WalkError::Unsupported);
    }
    Ok(SyntaxValue::Absent)
}
