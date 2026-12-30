//! Node-local pure Haskell language facts (names, numbers, strings, purity, and expression keys).

use super::super::constants::{
    BIN_LOWER, BIN_UPPER, COMMENTS_RETAIN_CAP, DIAGNOSTICS_RETAIN_CAP, HEX_LOWER, HEX_UPPER,
    OCT_LOWER, OCT_UPPER, PRAGMA_CLOSE, PRAGMA_OPEN, PROVIDER_IDENTITY_GHC2021,
    PROVIDER_IDENTITY_GHC2024, PROVIDER_IDENTITY_HASKELL98, PROVIDER_IDENTITY_HASKELL2010,
};
use super::super::schemas;
use super::super::types::{
    FactMiss, HsDecodedText, HsNode, HsText, IntMagnitude, IntRadix, NodeSlot, ParsedInt,
    SourceText, TsTreeStorage,
};
use super::expr_key;
use crate::domain::labels::types::Field;
use crate::settings::HaskellEdition;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{
    FloatOrderValue, IntOrderInput, OrderSign, SyntaxValue,
};
use ryo_language::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers,
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxPropertyMask,
};
use ryo_language::{ByteSpan, FieldCode, Flag, NameText, Offset, SyntaxProperty};
use ryo_parser::{FlatNode, ParseError};
use ryo_parser_haskell::{HaskellField, HaskellNodeKind};

/// Immutable capability contract for the pure-Rust flat-preorder Haskell adapter.
pub(in super::super) fn capabilities() -> ProviderCapabilities {
    let supported_properties = SyntaxPropertyMask::ALL
        - SyntaxProperty::NumericSuffix
        - SyntaxProperty::NumericExact
        - SyntaxProperty::RangeStart
        - SyntaxProperty::RangeEnd
        - SyntaxProperty::DecorationTarget
        - SyntaxProperty::DecorationArguments
        - SyntaxProperty::DecorationItem
        - SyntaxProperty::BindingTarget
        - SyntaxProperty::ConstantKey
        - SyntaxProperty::FlowReachable
        - SyntaxProperty::FlowImplicitReturn
        - SyntaxProperty::FlowPath
        - SyntaxProperty::PatternStatus
        - SyntaxProperty::PatternFlags
        - SyntaxProperty::PatternCharacter
        - SyntaxProperty::PatternClass
        - SyntaxProperty::PatternReference
        - SyntaxProperty::PatternSequence
        - SyntaxProperty::PatternIssue;
    let mut multi_valued_fields = MultiValuedFields::EMPTY;
    for field in [
        Field::Alternative,
        Field::Constructor,
        Field::Decl,
        Field::Declaration,
        Field::Deriving,
        Field::Determined,
        Field::Element,
        Field::Equation,
        Field::Export,
        Field::RecordSlot,
        Field::Fundep,
        Field::Guard,
        Field::Import,
        Field::Match,
        Field::Matched,
        Field::Name,
        Field::Operator,
        Field::Qualifier,
        Field::Qualifiers,
        Field::Role,
        Field::Statement,
        Field::Subfield,
        Field::Type,
    ] {
        multi_valued_fields |= FieldCode::from(field);
    }
    ProviderCapabilities {
        supported_properties,
        token_properties: supported_properties,
        static_name_raw_bytes: RawNameNormalization::VerbatimOrBackslashEscaped,
        string_decoded_source: StringDecodedSource::LocalSpan,
        multi_valued_fields,
        escape_introducers: EscapeIntroducers::Backslash,
        binding_target_source: BindingTargetSource::Verbatim,
        scoped_directives: DirectiveSupport::Unsupported,
        binding_root_axis: BindingRootSupport::Unsupported,
    }
}

/// Report the behavioral provider identity string for a configured Haskell edition.
#[inline]
pub(in super::super) fn edition_identity(edition: HaskellEdition) -> NameText<'static> {
    NameText::from(match edition {
        HaskellEdition::Haskell98 => PROVIDER_IDENTITY_HASKELL98,
        HaskellEdition::Haskell2010 => PROVIDER_IDENTITY_HASKELL2010,
        HaskellEdition::Ghc2021 => PROVIDER_IDENTITY_GHC2021,
        HaskellEdition::Ghc2024 => PROVIDER_IDENTITY_GHC2024,
    })
}

/// Report whether `property` is answered by the lazy Haskell lexical binding table.
#[inline]
pub(in super::super) const fn is_binding_property(property: SyntaxProperty) -> Flag {
    if matches!(
        property,
        SyntaxProperty::BindingId
            | SyntaxProperty::BindingKind
            | SyntaxProperty::BindingState
            | SyntaxProperty::BindingAccess
            | SyntaxProperty::BindingReads
            | SyntaxProperty::BindingValueReads
            | SyntaxProperty::BindingDepth
            | SyntaxProperty::BindingWrites
            | SyntaxProperty::BindingDeclaration
            | SyntaxProperty::ScopeId
    ) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Report whether `property` is supported by the pure-Rust Haskell adapter.
pub(in super::super) const fn is_supported_property(property: SyntaxProperty) -> Flag {
    if matches!(
        property,
        SyntaxProperty::NumericSuffix
            | SyntaxProperty::NumericExact
            | SyntaxProperty::RangeStart
            | SyntaxProperty::RangeEnd
            | SyntaxProperty::DecorationTarget
            | SyntaxProperty::DecorationArguments
            | SyntaxProperty::DecorationItem
            | SyntaxProperty::BindingTarget
            | SyntaxProperty::ConstantKey
            | SyntaxProperty::FlowReachable
            | SyntaxProperty::FlowImplicitReturn
            | SyntaxProperty::FlowPath
            | SyntaxProperty::PatternStatus
            | SyntaxProperty::PatternFlags
            | SyntaxProperty::PatternCharacter
            | SyntaxProperty::PatternClass
            | SyntaxProperty::PatternReference
            | SyntaxProperty::PatternSequence
            | SyntaxProperty::PatternIssue
    ) {
        Flag::Lowered
    } else {
        Flag::Raised
    }
}

/// Resolve a node-local pure Haskell language fact directly from flat nodes.
pub(in super::super) fn node_fact(
    nodes: &[FlatNode<HaskellNodeKind, HaskellField>],
    node: HsNode,
    source: SourceText<'_>,
    property: SyntaxProperty,
) -> Result<SyntaxValue, WalkError> {
    match property {
        SyntaxProperty::StaticName => {
            Ok(static_name(nodes, node, source).unwrap_or(SyntaxValue::Absent))
        }
        SyntaxProperty::StringDecoded
        | SyntaxProperty::StringRaw
        | SyntaxProperty::StringEscaped => {
            Ok(string_fact(nodes, node, source, property).unwrap_or(SyntaxValue::Absent))
        }
        SyntaxProperty::NumericValue
        | SyntaxProperty::NumericFloat
        | SyntaxProperty::NumericRadix
        | SyntaxProperty::NumericDigits => {
            Ok(numeric_fact(nodes, node, source, property).unwrap_or(SyntaxValue::Absent))
        }
        SyntaxProperty::NumericOrder => {
            Ok(numeric_order(nodes, node, source).unwrap_or(SyntaxValue::Absent))
        }
        SyntaxProperty::ExpressionPure => Ok(SyntaxValue::Number(1_i64.into())),
        SyntaxProperty::ExpressionKey => Ok(expr_key::expression_key(nodes, node, source)),
        SyntaxProperty::QualifiedName
        | SyntaxProperty::NumericSuffix
        | SyntaxProperty::NumericExact
        | SyntaxProperty::RangeStart
        | SyntaxProperty::RangeEnd
        | SyntaxProperty::DecorationTarget
        | SyntaxProperty::DecorationArguments
        | SyntaxProperty::DecorationItem
        | SyntaxProperty::BindingId
        | SyntaxProperty::BindingKind
        | SyntaxProperty::BindingState
        | SyntaxProperty::BindingAccess
        | SyntaxProperty::BindingReads
        | SyntaxProperty::BindingValueReads
        | SyntaxProperty::BindingDepth
        | SyntaxProperty::BindingWrites
        | SyntaxProperty::BindingDeclaration
        | SyntaxProperty::BindingTarget
        | SyntaxProperty::ConstantKey
        | SyntaxProperty::ScopeId
        | SyntaxProperty::FlowReachable
        | SyntaxProperty::FlowImplicitReturn
        | SyntaxProperty::FlowPath
        | SyntaxProperty::PatternStatus
        | SyntaxProperty::PatternFlags
        | SyntaxProperty::PatternCharacter
        | SyntaxProperty::PatternClass
        | SyntaxProperty::PatternReference
        | SyntaxProperty::PatternSequence
        | SyntaxProperty::PatternIssue => Err(WalkError::Unsupported),
    }
}

/// Extract the leading pragma identifier (`LANGUAGE`, `OPTIONS_GHC`, `INLINE`, etc.) from `{-# ... #-}`.
fn pragma_head(raw: HsText<'_>) -> HsText<'_> {
    let inner = raw
        .0
        .strip_prefix(PRAGMA_OPEN)
        .unwrap_or(raw.0)
        .strip_suffix(PRAGMA_CLOSE)
        .unwrap_or(raw.0)
        .trim_start();
    HsText(inner.split_whitespace().next().unwrap_or_default())
}

/// Static identifier name borrowed directly from Haskell source text.
pub(in super::super) fn static_name_str<'ast>(
    nodes: &[FlatNode<HaskellNodeKind, HaskellField>],
    node: HsNode,
    source: SourceText<'ast>,
) -> Result<HsText<'ast>, FactMiss> {
    let flat = schemas::require_node(nodes, node);
    let text = if matches!(
        flat.kind(),
        HaskellNodeKind::Variable
            | HaskellNodeKind::Constructor
            | HaskellNodeKind::Operator
            | HaskellNodeKind::ConstructorOperator
            | HaskellNodeKind::ModuleId
            | HaskellNodeKind::Module
            | HaskellNodeKind::Name
            | HaskellNodeKind::Label
            | HaskellNodeKind::ImplicitVariable
            | HaskellNodeKind::DerivingStrategy
            | HaskellNodeKind::Namespace
    ) {
        schemas::flat_text(flat, source)
    } else if flat.kind() == HaskellNodeKind::Qualified {
        let NodeSlot::Present(id_node) = schemas::child_by_field(nodes, node, HaskellField::Id)
        else {
            return Err(FactMiss::Inapplicable);
        };
        schemas::node_text(nodes, id_node, source)
    } else if matches!(
        flat.kind(),
        HaskellNodeKind::Function
            | HaskellNodeKind::Bind
            | HaskellNodeKind::Signature
            | HaskellNodeKind::DataType
            | HaskellNodeKind::Newtype
            | HaskellNodeKind::TypeSynonym
            | HaskellNodeKind::Class
            | HaskellNodeKind::Instance
            | HaskellNodeKind::DataConstructor
            | HaskellNodeKind::NewtypeConstructor
            | HaskellNodeKind::FieldDecl
    ) {
        let NodeSlot::Present(name_node) = schemas::child_by_field(nodes, node, HaskellField::Name)
        else {
            return Err(FactMiss::Inapplicable);
        };
        schemas::node_text(nodes, name_node, source)
    } else if matches!(
        flat.kind(),
        HaskellNodeKind::Import | HaskellNodeKind::Header | HaskellNodeKind::ModuleExport
    ) {
        let NodeSlot::Present(mod_node) =
            schemas::child_by_field(nodes, node, HaskellField::Module)
        else {
            return Err(FactMiss::Inapplicable);
        };
        schemas::node_text(nodes, mod_node, source)
    } else if flat.kind() == HaskellNodeKind::Pragma {
        pragma_head(schemas::flat_text(flat, source))
    } else {
        return Err(FactMiss::Inapplicable);
    };
    if text.0.is_empty() {
        return Err(FactMiss::Inapplicable);
    }
    Ok(text)
}

/// Raw string or character literal slice borrowed directly from Haskell source text.
pub(in super::super) fn string_raw_str<'ast>(
    nodes: &[FlatNode<HaskellNodeKind, HaskellField>],
    node: HsNode,
    source: SourceText<'ast>,
) -> Result<HsText<'ast>, FactMiss> {
    let inner = unwrap_literal(nodes, node);
    let flat = schemas::require_node(nodes, inner);
    if !matches!(flat.kind(), HaskellNodeKind::String | HaskellNodeKind::Char) {
        return Err(FactMiss::Inapplicable);
    }
    Ok(schemas::flat_text(flat, source))
}

/// Numeric digits slice borrowed directly from Haskell source text.
pub(in super::super) fn numeric_digits_str<'ast>(
    nodes: &[FlatNode<HaskellNodeKind, HaskellField>],
    node: HsNode,
    source: SourceText<'ast>,
) -> Result<HsText<'ast>, FactMiss> {
    let inner = unwrap_literal(nodes, node);
    let flat = schemas::require_node(nodes, inner);
    if !matches!(
        flat.kind(),
        HaskellNodeKind::Integer | HaskellNodeKind::Float
    ) {
        return Err(FactMiss::Inapplicable);
    }
    Ok(schemas::flat_text(flat, source))
}

/// Static identifier name carried directly by a Haskell AST production.
fn static_name(
    nodes: &[FlatNode<HaskellNodeKind, HaskellField>],
    node: HsNode,
    source: SourceText<'_>,
) -> Result<SyntaxValue, FactMiss> {
    Ok(SyntaxValue::Text(
        static_name_str(nodes, node, source)?.0.into(),
    ))
}

/// Decode a Haskell quoted string or character literal.
fn decode_haskell_quoted(raw: HsText<'_>) -> HsDecodedText {
    let inner = raw
        .0
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .or_else(|| {
            let rest = raw.0.strip_prefix('\'')?;
            rest.strip_suffix('\'')
        })
        .unwrap_or(raw.0);
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('t') => out.push('\t'),
                Some('\\') | None => out.push('\\'),
                Some('"') => out.push('"'),
                Some('\'') => out.push('\''),
                Some('0') => out.push('\0'),
                Some('&') => {}
                Some(other) => out.push(other),
            }
        } else {
            out.push(ch);
        }
    }
    HsDecodedText(out)
}

/// Unwrap a `HaskellNodeKind::Literal` wrapper to its inner `Integer`/`Float`/`String`/`Char` child.
fn unwrap_literal(nodes: &[FlatNode<HaskellNodeKind, HaskellField>], node: HsNode) -> HsNode {
    if schemas::require_node(nodes, node).kind() == HaskellNodeKind::Literal
        && let NodeSlot::Present(inner) = schemas::first_child(nodes, node)
    {
        return inner;
    }
    node
}

/// String and character literal facts for Haskell `string`, `char`, and `literal` nodes.
fn string_fact(
    nodes: &[FlatNode<HaskellNodeKind, HaskellField>],
    node: HsNode,
    source: SourceText<'_>,
    property: SyntaxProperty,
) -> Result<SyntaxValue, FactMiss> {
    let inner = unwrap_literal(nodes, node);
    let flat = schemas::require_node(nodes, inner);
    if !matches!(flat.kind(), HaskellNodeKind::String | HaskellNodeKind::Char) {
        return Err(FactMiss::Inapplicable);
    }
    let raw = schemas::flat_text(flat, source);
    if property == SyntaxProperty::StringRaw {
        return Ok(SyntaxValue::Text(raw.0.into()));
    }
    if property == SyntaxProperty::StringEscaped {
        return Ok(SyntaxValue::Number(i64::from(raw.0.contains('\\')).into()));
    }
    if property == SyntaxProperty::StringDecoded {
        return Ok(SyntaxValue::Text(decode_haskell_quoted(raw).0.into()));
    }
    Err(FactMiss::Inapplicable)
}

/// Parse a Haskell integer literal (supporting `0x`, `0o`, `0b`, `_` underscores, and `#` `MagicHash`).
fn parse_haskell_int(raw: HsText<'_>) -> Result<ParsedInt, FactMiss> {
    let trimmed = raw.0.trim_end_matches('#');
    let (radix, body) = if let Some(rest) = trimmed
        .strip_prefix(HEX_LOWER)
        .or_else(|| trimmed.strip_prefix(HEX_UPPER))
    {
        (IntRadix(16_u32), rest)
    } else if let Some(rest) = trimmed
        .strip_prefix(OCT_LOWER)
        .or_else(|| trimmed.strip_prefix(OCT_UPPER))
    {
        (IntRadix(8_u32), rest)
    } else if let Some(rest) = trimmed
        .strip_prefix(BIN_LOWER)
        .or_else(|| trimmed.strip_prefix(BIN_UPPER))
    {
        (IntRadix(2_u32), rest)
    } else {
        (IntRadix(10_u32), trimmed)
    };
    let clean: String = body.chars().filter(|ch| *ch != '_').collect();
    let Ok(val) = u128::from_str_radix(&clean, radix.0) else {
        return Err(FactMiss::Overflow);
    };
    Ok(ParsedInt {
        radix,
        value: IntMagnitude(val),
    })
}

/// Sign of a Haskell numeric literal or unary negation expression.
#[derive(Clone, Copy, PartialEq, Eq)]
enum NumSign {
    /// Positive or zero.
    NonNegative,
    /// Negated.
    Negative,
}

impl NumSign {
    /// Flip `NonNegative <-> Negative`.
    const fn toggle(self) -> Self {
        match self {
            Self::NonNegative => Self::Negative,
            Self::Negative => Self::NonNegative,
        }
    }
}

/// Compute `SyntaxProperty::NumericOrder` on integers, floats, and unary negations.
fn numeric_order(
    nodes: &[FlatNode<HaskellNodeKind, HaskellField>],
    mut node: HsNode,
    source: SourceText<'_>,
) -> Result<SyntaxValue, FactMiss> {
    let mut sign = NumSign::NonNegative;
    loop {
        let flat = schemas::require_node(nodes, node);
        if flat.kind() == HaskellNodeKind::Negation {
            sign = sign.toggle();
            let next = match schemas::child_by_field(nodes, node, HaskellField::Number) {
                NodeSlot::Present(child) => NodeSlot::Present(child),
                NodeSlot::Absent => schemas::child_by_field(nodes, node, HaskellField::Expression),
            };
            if let NodeSlot::Present(child) = next {
                node = child;
            } else {
                return Err(FactMiss::Inapplicable);
            }
        } else if flat.kind() == HaskellNodeKind::Parens {
            if let NodeSlot::Present(child) =
                schemas::child_by_field(nodes, node, HaskellField::Expression)
            {
                node = child;
            } else {
                return Err(FactMiss::Inapplicable);
            }
        } else if flat.kind() == HaskellNodeKind::Literal {
            if let NodeSlot::Present(child) = schemas::first_child(nodes, node) {
                node = child;
            } else {
                return Err(FactMiss::Inapplicable);
            }
        } else {
            break;
        }
    }
    let flat = schemas::require_node(nodes, node);
    if flat.kind() == HaskellNodeKind::Integer {
        let parsed = parse_haskell_int(schemas::flat_text(flat, source))?;
        let negative = if sign == NumSign::Negative {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        Ok(SyntaxValue::from(IntOrderInput {
            sign: if negative == Flag::Raised {
                OrderSign::Negative
            } else {
                OrderSign::NonNegative
            },
            magnitude: parsed.value.0,
        }))
    } else if flat.kind() == HaskellNodeKind::Float {
        let clean: String = schemas::flat_text(flat, source)
            .0
            .trim_end_matches('#')
            .chars()
            .filter(|ch| *ch != '_')
            .collect();
        let Ok(parsed) = clean.parse::<f64>() else {
            return Err(FactMiss::Inapplicable);
        };
        let signed = if sign == NumSign::Negative {
            -parsed
        } else {
            parsed
        };
        Ok(SyntaxValue::from(FloatOrderValue(signed)))
    } else {
        Err(FactMiss::Inapplicable)
    }
}

/// Numeric literal facts for Haskell `integer`, `float`, and `literal` nodes.
fn numeric_fact(
    nodes: &[FlatNode<HaskellNodeKind, HaskellField>],
    node: HsNode,
    source: SourceText<'_>,
    property: SyntaxProperty,
) -> Result<SyntaxValue, FactMiss> {
    let inner = unwrap_literal(nodes, node);
    let flat = schemas::require_node(nodes, inner);
    if !matches!(
        flat.kind(),
        HaskellNodeKind::Integer | HaskellNodeKind::Float
    ) {
        return Err(FactMiss::Inapplicable);
    }
    let raw = schemas::flat_text(flat, source);
    if property == SyntaxProperty::NumericFloat {
        return Ok(SyntaxValue::Number(
            i64::from(flat.kind() == HaskellNodeKind::Float).into(),
        ));
    }
    if property == SyntaxProperty::NumericDigits {
        return Ok(SyntaxValue::Text(raw.0.into()));
    }
    if flat.kind() != HaskellNodeKind::Integer {
        return Err(FactMiss::Inapplicable);
    }
    let parsed = parse_haskell_int(raw)?;
    if property == SyntaxProperty::NumericRadix {
        return Ok(SyntaxValue::Number(i64::from(parsed.radix.0).into()));
    }
    if property == SyntaxProperty::NumericValue {
        let Ok(signed) = i64::try_from(parsed.value.0) else {
            return Err(FactMiss::Overflow);
        };
        return Ok(SyntaxValue::Number(signed.into()));
    }
    Err(FactMiss::Inapplicable)
}

/// Fast-path borrowed text lookup for `with_fact_bytes`.
pub(in super::super) enum FastFactText<'ast> {
    /// Zero-copy source slice for the requested property.
    Found(HsText<'ast>),
    /// Property is handled by this fast path and absent on this node.
    Absent,
    /// Delegate to `ExpressionKey`, `QualifiedName`, or general `fact()`.
    Delegate,
}

/// Dispatch zero-copy `StaticName`, `StringRaw`, and `NumericDigits` lookups for `with_fact_bytes`.
#[inline]
pub(in super::super) fn fast_fact_text<'ast>(
    nodes: &[FlatNode<HaskellNodeKind, HaskellField>],
    node: HsNode,
    source: SourceText<'ast>,
    property: SyntaxProperty,
) -> FastFactText<'ast> {
    let res = if property == SyntaxProperty::StaticName {
        static_name_str(nodes, node, source)
    } else if property == SyntaxProperty::StringRaw {
        string_raw_str(nodes, node, source)
    } else if property == SyntaxProperty::NumericDigits {
        numeric_digits_str(nodes, node, source)
    } else {
        return FastFactText::Delegate;
    };
    match res {
        Ok(text) => FastFactText::Found(text),
        Err(FactMiss::Inapplicable | FactMiss::Overflow) => FastFactText::Absent,
    }
}

/// Clear and cap all bounded scratch buffers on `TsTreeStorage` between files.
pub(in super::super) fn reset_storage(storage: &mut TsTreeStorage) {
    storage.parser.reset_storage();
    storage.comments.clear();
    if storage.comments.capacity() > COMMENTS_RETAIN_CAP {
        storage.comments.shrink_to(COMMENTS_RETAIN_CAP);
    }
    storage.diagnostics.clear();
    if storage.diagnostics.capacity() > DIAGNOSTICS_RETAIN_CAP {
        storage.diagnostics.shrink_to(DIAGNOSTICS_RETAIN_CAP);
    }
}

/// Closed classification of a `ryo_parser::ParseError` during Haskell `open_tree`.
pub(in super::super) enum ParseFailure {
    /// Recoverable syntax error with a reported source span.
    Syntax(ByteSpan),
    /// Non-syntax parser or resource failure mapped to `WalkError::Library`.
    Library,
}

/// Classify a Haskell `ParseError` into a syntax diagnostic span or library failure.
#[inline]
pub(in super::super) fn classify_parse_error(err: ParseError) -> ParseFailure {
    match err {
        ParseError::Syntax { start, end, .. } => ParseFailure::Syntax(ByteSpan {
            start: Offset::from(start),
            end: Offset::from(end),
        }),
        ParseError::SourceTooLarge { .. }
        | ParseError::NodeIndexOverflow { .. }
        | ParseError::UnbalancedBuilderFrame { .. }
        | ParseError::UnclosedBuilderFrames { .. }
        | ParseError::EmptyTree
        | ParseError::InvalidTree(_) => ParseFailure::Library,
    }
}
