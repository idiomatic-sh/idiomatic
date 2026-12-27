//! Node-local Python language facts (names, strings, numbers, and purity).

mod bigint;
pub(super) mod constant;
mod numeric;
mod purity;

use super::super::constants::{BIN_LOWER, BIN_UPPER, HEX_LOWER, HEX_UPPER, OCT_LOWER, OCT_UPPER};
use super::super::schemas;
use super::super::types::{FactBytesLookup, FactMiss, SourceText};
use super::expr_key;
use crate::domain::labels::types::Field;
use ruff_python_ast::{AnyNodeRef, Number};
use ruff_text_size::Ranged as _;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers,
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxPropertyMask,
};
use ryo_language::{FieldCode, Flag, SyntaxProperty};

/// Immutable capability contract for the Python `ruff_python_parser` adapter.
pub(in super::super) fn capabilities() -> ProviderCapabilities {
    let supported_properties = SyntaxPropertyMask::ALL
        .with(SyntaxProperty::ConstantKey)
        .without(SyntaxProperty::NumericSuffix)
        .without(SyntaxProperty::NumericExact)
        .without(SyntaxProperty::RangeStart)
        .without(SyntaxProperty::RangeEnd)
        .without(SyntaxProperty::DecorationTarget)
        .without(SyntaxProperty::DecorationArguments)
        .without(SyntaxProperty::DecorationItem)
        .without(SyntaxProperty::FlowReachable)
        .without(SyntaxProperty::FlowImplicitReturn)
        .without(SyntaxProperty::FlowPath)
        .without(SyntaxProperty::PatternStatus)
        .without(SyntaxProperty::PatternFlags)
        .without(SyntaxProperty::PatternCharacter)
        .without(SyntaxProperty::PatternClass)
        .without(SyntaxProperty::PatternReference)
        .without(SyntaxProperty::PatternSequence)
        .without(SyntaxProperty::PatternIssue);
    let mut multi_valued_fields = MultiValuedFields::EMPTY;
    for field in [
        Field::Args,
        Field::Bases,
        Field::Body,
        Field::Cases,
        Field::Comparators,
        Field::DecoratorList,
        Field::Elts,
        Field::Finalbody,
        Field::Generators,
        Field::Handlers,
        Field::Ifs,
        Field::Items,
        Field::Keys,
        Field::Keywords,
        Field::Kwonlyargs,
        Field::Names,
        Field::Orelse,
        Field::Patterns,
        Field::Posonlyargs,
        Field::Targets,
        Field::Value,
        Field::Values,
    ] {
        multi_valued_fields.insert(FieldCode::from(field));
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
        binding_root_axis: BindingRootSupport::Supported,
    }
}

/// Report whether `property` is supported by the Python `ruff_python_parser` adapter.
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

/// Resolve a node-local Python language fact directly from `AnyNodeRef`.
pub(in super::super) fn node_fact(
    node: AnyNodeRef<'_>,
    source: SourceText<'_>,
    property: SyntaxProperty,
) -> Result<SyntaxValue, WalkError> {
    match property {
        SyntaxProperty::StaticName => Ok(static_name(node).unwrap_or(SyntaxValue::Absent)),
        SyntaxProperty::StringDecoded
        | SyntaxProperty::StringRaw
        | SyntaxProperty::StringEscaped => {
            Ok(string_fact(node, source, property).unwrap_or(SyntaxValue::Absent))
        }
        SyntaxProperty::NumericValue
        | SyntaxProperty::NumericFloat
        | SyntaxProperty::NumericRadix
        | SyntaxProperty::NumericDigits
        | SyntaxProperty::NumericOrder => {
            Ok(numeric_fact(node, source, property).unwrap_or(SyntaxValue::Absent))
        }
        SyntaxProperty::ExpressionPure => {
            Ok(purity::expression_pure(node).unwrap_or(SyntaxValue::Absent))
        }
        SyntaxProperty::ExpressionKey => {
            Ok(expr_key::expression_key(node, source).unwrap_or(SyntaxValue::Absent))
        }
        SyntaxProperty::ConstantKey => Ok(match constant::evaluate_constant_key(node) {
            constant::ConstantEvalOutcome::Value(key) => SyntaxValue::Text(key),
            constant::ConstantEvalOutcome::NoKey(
                constant::EvalFailure::NotConstant
                | constant::EvalFailure::NonEquatableNan
                | constant::EvalFailure::RuntimeError
                | constant::EvalFailure::LimitExceeded
                | constant::EvalFailure::Unsupported,
            ) => SyntaxValue::Absent,
        }),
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

/// Inspect `SyntaxProperty::StaticName` as borrowed UTF-8 bytes without heap allocation on ASCII identifiers.
#[inline]
pub(in super::super) fn with_static_name_bytes<R>(
    node: AnyNodeRef<'_>,
    mut inspect: impl FnMut(&[u8]) -> R,
) -> FactBytesLookup<R> {
    let text = if let AnyNodeRef::ExprName(expr) = node {
        expr.id.as_str()
    } else if let AnyNodeRef::Identifier(ident) = node {
        ident.as_str()
    } else if let AnyNodeRef::ExprAttribute(attr) = node {
        attr.attr.as_str()
    } else if let AnyNodeRef::StmtFunctionDef(func) = node {
        func.name.as_str()
    } else if let AnyNodeRef::StmtClassDef(cls) = node {
        cls.name.as_str()
    } else if let AnyNodeRef::Parameter(param) = node {
        param.name.as_str()
    } else if let AnyNodeRef::Alias(alias) = node {
        alias.name.as_str()
    } else if let AnyNodeRef::Keyword(kw) = node {
        let Some(arg) = kw.arg.as_ref() else {
            return FactBytesLookup::Absent;
        };
        arg.as_str()
    } else {
        return FactBytesLookup::Absent;
    };
    if text.is_ascii() {
        FactBytesLookup::Found(inspect(text.as_bytes()))
    } else {
        let norm = schemas::nfkc_ident(text);
        FactBytesLookup::Found(inspect(norm.as_bytes()))
    }
}

/// Static identifier name carried directly by a Python AST node (PEP 3131 NFKC normalized).
fn static_name(node: AnyNodeRef<'_>) -> Result<SyntaxValue, FactMiss> {
    let text = if let AnyNodeRef::ExprName(expr) = node {
        expr.id.as_str()
    } else if let AnyNodeRef::Identifier(ident) = node {
        ident.as_str()
    } else if let AnyNodeRef::ExprAttribute(attr) = node {
        attr.attr.as_str()
    } else if let AnyNodeRef::StmtFunctionDef(func) = node {
        func.name.as_str()
    } else if let AnyNodeRef::StmtClassDef(cls) = node {
        cls.name.as_str()
    } else if let AnyNodeRef::Parameter(param) = node {
        param.name.as_str()
    } else if let AnyNodeRef::Alias(alias) = node {
        alias.name.as_str()
    } else if let AnyNodeRef::Keyword(kw) = node {
        kw.arg.as_ref().ok_or(FactMiss::Inapplicable)?.as_str()
    } else {
        return Err(FactMiss::Inapplicable);
    };
    let norm = schemas::nfkc_ident(text);
    Ok(SyntaxValue::Text(norm.as_ref().into()))
}

/// Borrow `source[start..end]`, returning `""` if the span is out of bounds.
#[inline]
fn slice_source(source: SourceText<'_>, start: usize, end: usize) -> &str {
    let Some(slice) = source.0.get(start..end) else {
        return "";
    };
    slice
}

/// Outcome of inspecting a node-local textual fact without allocating when borrowing suffices.
pub(in super::super) enum LocalFactBytes<R> {
    /// Property is inapplicable or absent on this node.
    Absent,
    /// Callback executed on borrowed UTF-8 bytes and produced `R`.
    Found(R),
    /// Property requires caller's reusable worker-local UTF-8 scratch buffer.
    NeedsScratch,
}

/// Inspect a node-local textual fact as borrowed bytes, signaling `NeedsScratch` only when formatting is required.
#[inline]
pub(in super::super) fn with_local_fact_bytes<R>(
    node: AnyNodeRef<'_>,
    source: SourceText<'_>,
    property: SyntaxProperty,
    mut inspect: impl FnMut(&[u8]) -> R,
) -> LocalFactBytes<R> {
    if property == SyntaxProperty::StaticName {
        return match with_static_name_bytes(node, inspect) {
            FactBytesLookup::Found(value) => LocalFactBytes::Found(value),
            FactBytesLookup::Absent => LocalFactBytes::Absent,
        };
    }
    if property == SyntaxProperty::StringDecoded {
        return match classify_string_decoded(node) {
            StringDecodedFill::Absent => LocalFactBytes::Absent,
            StringDecodedFill::Borrowed(text) => LocalFactBytes::Found(inspect(text.as_bytes())),
            StringDecodedFill::NeedsScratch => LocalFactBytes::NeedsScratch,
        };
    }
    if property == SyntaxProperty::NumericDigits {
        return match with_numeric_digits_bytes(node, source, inspect) {
            FactBytesLookup::Found(value) => LocalFactBytes::Found(value),
            FactBytesLookup::Absent => LocalFactBytes::Absent,
        };
    }
    if matches!(
        property,
        SyntaxProperty::ExpressionKey | SyntaxProperty::ConstantKey
    ) {
        return LocalFactBytes::NeedsScratch;
    }
    LocalFactBytes::Absent
}

/// Outcome of filling a `StringDecoded` fact without allocating on borrowed string literals.
enum StringDecodedFill<'a> {
    /// Node is not a Python string or bytes literal.
    Absent,
    /// Borrowed UTF-8 slice directly from the AST (zero allocation).
    Borrowed(&'a str),
    /// Decoded content requires caller's reusable UTF-8 scratch buffer (multi-part string or bytes).
    NeedsScratch,
}

/// Inspect `SyntaxProperty::StringDecoded` as a borrowed `&str` whenever zero-alloc borrowing suffices.
#[inline]
fn classify_string_decoded(node: AnyNodeRef<'_>) -> StringDecodedFill<'_> {
    if let AnyNodeRef::ExprStringLiteral(expr) = node {
        StringDecodedFill::Borrowed(expr.value.to_str())
    } else if let AnyNodeRef::StringLiteral(part) = node {
        StringDecodedFill::Borrowed(&part.value)
    } else if matches!(
        node,
        AnyNodeRef::ExprBytesLiteral(_) | AnyNodeRef::BytesLiteral(_)
    ) {
        StringDecodedFill::NeedsScratch
    } else {
        StringDecodedFill::Absent
    }
}

/// Write a string or bytes literal's `StringDecoded` text into `out`.
fn write_string_decoded_into(node: AnyNodeRef<'_>, out: &mut String) -> Flag {
    out.clear();
    if let AnyNodeRef::ExprStringLiteral(expr) = node {
        out.push_str(expr.value.to_str());
        Flag::Raised
    } else if let AnyNodeRef::StringLiteral(part) = node {
        out.push_str(&part.value);
        Flag::Raised
    } else if let AnyNodeRef::ExprBytesLiteral(expr) = node {
        out.extend(expr.value.bytes().map(char::from));
        Flag::Raised
    } else if let AnyNodeRef::BytesLiteral(part) = node {
        out.extend(part.value.iter().copied().map(char::from));
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Write a `StringDecoded`, `ExpressionKey`, or `ConstantKey` fact into reusable `out` scratch.
pub(in super::super) fn write_scratch_fact(
    node: AnyNodeRef<'_>,
    source: SourceText<'_>,
    property: SyntaxProperty,
    out: &mut String,
) -> Flag {
    if property == SyntaxProperty::StringDecoded {
        return write_string_decoded_into(node, out);
    }
    if property == SyntaxProperty::ExpressionKey {
        return match expr_key::write_expression_key(node, source, out) {
            Ok(()) => Flag::Raised,
            Err(_) => Flag::Lowered,
        };
    }
    if property == SyntaxProperty::ConstantKey {
        return match constant::write_constant_key(node, out) {
            constant::ConstantWriteOutcome::Written => Flag::Raised,
            constant::ConstantWriteOutcome::NoKey(_) => Flag::Lowered,
        };
    }
    Flag::Lowered
}

/// Inspect `SyntaxProperty::NumericDigits` as borrowed UTF-8 source bytes without allocation.
#[inline]
fn with_numeric_digits_bytes<R>(
    node: AnyNodeRef<'_>,
    source: SourceText<'_>,
    mut inspect: impl FnMut(&[u8]) -> R,
) -> FactBytesLookup<R> {
    let AnyNodeRef::ExprNumberLiteral(lit) = node else {
        return FactBytesLookup::Absent;
    };
    let start = usize::from(lit.range().start());
    let end = usize::from(lit.range().end());
    FactBytesLookup::Found(inspect(slice_source(source, start, end).as_bytes()))
}

/// Decoded, raw, or escaped string facts for Python string literals.
fn string_fact(
    node: AnyNodeRef<'_>,
    source: SourceText<'_>,
    property: SyntaxProperty,
) -> Result<SyntaxValue, FactMiss> {
    if property == SyntaxProperty::StringDecoded {
        return if let AnyNodeRef::ExprStringLiteral(expr) = node {
            Ok(SyntaxValue::Text(expr.value.to_str().into()))
        } else if let AnyNodeRef::StringLiteral(part) = node {
            Ok(SyntaxValue::Text(part.value.as_ref().into()))
        } else if let AnyNodeRef::ExprBytesLiteral(expr) = node {
            let decoded: String = expr.value.bytes().map(char::from).collect();
            Ok(SyntaxValue::Text(decoded.into()))
        } else if let AnyNodeRef::BytesLiteral(part) = node {
            let decoded: String = part.value.iter().copied().map(char::from).collect();
            Ok(SyntaxValue::Text(decoded.into()))
        } else {
            Err(FactMiss::Inapplicable)
        };
    }
    let (is_raw, range) = if let AnyNodeRef::ExprStringLiteral(expr) = node {
        (
            expr.value.iter().all(|part| part.flags.prefix().is_raw()),
            expr.range(),
        )
    } else if let AnyNodeRef::StringLiteral(part) = node {
        (part.flags.prefix().is_raw(), part.range())
    } else if let AnyNodeRef::ExprBytesLiteral(expr) = node {
        (
            expr.value.iter().all(|part| part.flags.prefix().is_raw()),
            expr.range(),
        )
    } else if let AnyNodeRef::BytesLiteral(part) = node {
        (part.flags.prefix().is_raw(), part.range())
    } else {
        return Err(FactMiss::Inapplicable);
    };
    if property == SyntaxProperty::StringRaw {
        Ok(SyntaxValue::Number(i64::from(is_raw).into()))
    } else if property == SyntaxProperty::StringEscaped {
        let start = usize::from(range.start());
        let end = usize::from(range.end());
        let raw_slice = slice_source(source, start, end);
        Ok(SyntaxValue::Number(
            i64::from(!is_raw && raw_slice.contains('\\')).into(),
        ))
    } else {
        Err(FactMiss::Inapplicable)
    }
}

/// Numeric literal facts for Python integer and float literals.
fn numeric_fact(
    node: AnyNodeRef<'_>,
    source: SourceText<'_>,
    property: SyntaxProperty,
) -> Result<SyntaxValue, FactMiss> {
    if property == SyntaxProperty::NumericOrder {
        return numeric::numeric_order_fact(node);
    }
    let AnyNodeRef::ExprNumberLiteral(lit) = node else {
        return Err(FactMiss::Inapplicable);
    };
    let start = usize::from(lit.range().start());
    let end = usize::from(lit.range().end());
    let raw = slice_source(source, start, end);
    if property == SyntaxProperty::NumericFloat {
        return Ok(SyntaxValue::Number(
            i64::from(matches!(lit.value, Number::Float(_))).into(),
        ));
    }
    if property == SyntaxProperty::NumericDigits {
        return Ok(SyntaxValue::Text(raw.into()));
    }
    if property == SyntaxProperty::NumericRadix {
        let radix = if raw.starts_with(HEX_LOWER) || raw.starts_with(HEX_UPPER) {
            16_i64
        } else if raw.starts_with(OCT_LOWER) || raw.starts_with(OCT_UPPER) {
            8_i64
        } else if raw.starts_with(BIN_LOWER) || raw.starts_with(BIN_UPPER) {
            2_i64
        } else {
            10_i64
        };
        return Ok(SyntaxValue::Number(radix.into()));
    }
    if property == SyntaxProperty::NumericValue {
        let Number::Int(int) = &lit.value else {
            return Err(FactMiss::Inapplicable);
        };
        let value = int.as_i64().ok_or(FactMiss::Overflow)?;
        return Ok(SyntaxValue::Number(value.into()));
    }
    Err(FactMiss::Inapplicable)
}
