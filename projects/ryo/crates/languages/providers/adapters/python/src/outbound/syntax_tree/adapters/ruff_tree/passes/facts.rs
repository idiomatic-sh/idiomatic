//! Node-local Python language facts (names, strings, numbers, and purity).

use super::super::constants::{
    BIN_LOWER, BIN_UPPER, EMPTY_STR, HEX_LOWER, HEX_UPPER, OCT_LOWER, OCT_UPPER,
    TEXT_SCRATCH_SOFT_CAP,
};
use super::super::schemas;
use super::super::types::{FactMiss, SlicePos, SourceText, TextScratch};
use super::expr_key;
use super::facts_constant::{self, ConstantEvalOutcome, ConstantWriteOutcome};
use super::facts_constant_encode::EvalFailure;
use super::facts_numeric;
use super::facts_purity;
use crate::domain::labels::types::Field;
use ruff_python_ast::{AnyNodeRef, Number};
use ruff_text_size::{Ranged as _, TextRange};
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers,
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxPropertyMask,
};
use ryo_language::{FieldCode, Flag, SyntaxProperty};

/// Borrowed UTF-8 slice from the AST or source buffer for node-local fact inspection.
#[derive(Clone, Copy)]
#[repr(transparent)]
struct BorrowedText<'a>(&'a str);

/// Classification of a node's raw static identifier name prior to PEP 3131 NFKC normalization.
#[derive(Clone, Copy)]
enum RawStaticName<'a> {
    /// Node carries no static identifier name.
    Absent,
    /// Borrowed identifier spelling directly from the AST.
    Found(BorrowedText<'a>),
}

/// Rawness flag and source range for a Python string or bytes literal.
#[derive(Clone, Copy)]
struct StringMeta {
    /// Raised when every part of the literal carries a raw prefix (`r`/`R`).
    is_raw: Flag,
    /// Byte span covering the literal in source text.
    range: TextRange,
}

/// Outcome of resolving a node-local textual fact as borrowed UTF-8 bytes without closures.
pub(in super::super) enum LocalFactBytes<'a> {
    /// Borrowed UTF-8 byte slice directly from the AST or source buffer (zero allocation).
    Found(ByteSlice<'a>),
    /// Property is inapplicable or absent on this node.
    Absent,
    /// Property requires caller's reusable worker-local UTF-8 scratch buffer.
    NeedsScratch,
}

/// Stateful scratch writer pairing the queried AST node with caller's reusable [`TextScratch`].
struct ScratchFactWriter<'a, 'buf> {
    /// Queried AST node.
    node: AnyNodeRef<'a>,
    /// Reusable worker-local UTF-8 scratch buffer.
    scratch: &'buf mut TextScratch,
}

impl ScratchFactWriter<'_, '_> {
    /// Write NFKC-normalized `StaticName` text into `self.scratch`.
    fn write_static_name(&mut self) -> Flag {
        self.scratch.0.clear();
        if self.scratch.0.capacity() > TEXT_SCRATCH_SOFT_CAP {
            self.scratch.0.shrink_to(TEXT_SCRATCH_SOFT_CAP);
        }
        let RawStaticName::Found(text) = raw_static_name(self.node) else {
            return Flag::Lowered;
        };
        self.scratch
            .0
            .push_str(schemas::nfkc_ident(text.0).as_ref());
        Flag::Raised
    }

    /// Write a string or bytes literal's `StringDecoded` text into `self.scratch`.
    fn write_string_decoded(&mut self) -> Flag {
        self.scratch.0.clear();
        if self.scratch.0.capacity() > TEXT_SCRATCH_SOFT_CAP {
            self.scratch.0.shrink_to(TEXT_SCRATCH_SOFT_CAP);
        }
        if let AnyNodeRef::ExprStringLiteral(expr) = self.node {
            self.scratch.0.push_str(expr.value.to_str());
            Flag::Raised
        } else if let AnyNodeRef::StringLiteral(part) = self.node {
            self.scratch.0.push_str(&part.value);
            Flag::Raised
        } else if let AnyNodeRef::ExprBytesLiteral(expr) = self.node {
            self.scratch.0.extend(expr.value.bytes().map(char::from));
            Flag::Raised
        } else if let AnyNodeRef::BytesLiteral(part) = self.node {
            self.scratch
                .0
                .extend(part.value.iter().copied().map(char::from));
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }
}

/// Immutable capability contract for the Python `ruff_python_parser` adapter.
pub(in super::super) fn capabilities() -> ProviderCapabilities {
    let supported_properties = (SyntaxPropertyMask::ALL | SyntaxProperty::ConstantKey)
        - SyntaxProperty::NumericSuffix
        - SyntaxProperty::NumericExact
        - SyntaxProperty::RangeStart
        - SyntaxProperty::RangeEnd
        - SyntaxProperty::DecorationTarget
        - SyntaxProperty::DecorationArguments
        - SyntaxProperty::DecorationItem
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
            Ok(facts_purity::expression_pure(node).unwrap_or(SyntaxValue::Absent))
        }
        SyntaxProperty::ExpressionKey => {
            Ok(expr_key::expression_key(node, source).unwrap_or(SyntaxValue::Absent))
        }
        SyntaxProperty::ConstantKey => Ok(match facts_constant::evaluate_constant_key(node) {
            ConstantEvalOutcome::Value(key) => SyntaxValue::Text(key),
            ConstantEvalOutcome::NoKey(
                EvalFailure::NotConstant
                | EvalFailure::NonEquatableNan
                | EvalFailure::RuntimeError
                | EvalFailure::LimitExceeded
                | EvalFailure::Unsupported,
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

/// Extract the raw static identifier spelling carried directly by a Python AST node.
#[inline]
fn raw_static_name(node: AnyNodeRef<'_>) -> RawStaticName<'_> {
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
            return RawStaticName::Absent;
        };
        arg.as_str()
    } else {
        return RawStaticName::Absent;
    };
    RawStaticName::Found(BorrowedText(text))
}

/// Static identifier name carried directly by a Python AST node (PEP 3131 NFKC normalized).
fn static_name(node: AnyNodeRef<'_>) -> Result<SyntaxValue, FactMiss> {
    let RawStaticName::Found(text) = raw_static_name(node) else {
        return Err(FactMiss::Inapplicable);
    };
    let norm = schemas::nfkc_ident(text.0);
    Ok(SyntaxValue::Text(norm.as_ref().into()))
}

/// Borrow `source[start..end]`, returning `""` if the span is out of bounds.
#[inline]
fn slice_source<'a>(source: SourceText<'a>, start: SlicePos, end: SlicePos) -> BorrowedText<'a> {
    let Some(slice) = source.0.get(start.0..end.0) else {
        return BorrowedText(EMPTY_STR);
    };
    BorrowedText(slice)
}

/// Resolve a node-local textual fact as borrowed UTF-8 bytes, signaling `NeedsScratch` only when formatting is required.
#[inline]
pub(in super::super) fn local_fact_bytes<'a>(
    node: AnyNodeRef<'a>,
    source: SourceText<'a>,
    property: SyntaxProperty,
) -> LocalFactBytes<'a> {
    if property == SyntaxProperty::StaticName {
        return match raw_static_name(node) {
            RawStaticName::Absent => LocalFactBytes::Absent,
            RawStaticName::Found(text) if text.0.is_ascii() => {
                LocalFactBytes::Found(ByteSlice::from(text.0.as_bytes()))
            }
            RawStaticName::Found(_) => LocalFactBytes::NeedsScratch,
        };
    }
    if property == SyntaxProperty::StringDecoded {
        return if let AnyNodeRef::ExprStringLiteral(expr) = node {
            LocalFactBytes::Found(ByteSlice::from(expr.value.to_str().as_bytes()))
        } else if let AnyNodeRef::StringLiteral(part) = node {
            LocalFactBytes::Found(ByteSlice::from(part.value.as_bytes()))
        } else if matches!(
            node,
            AnyNodeRef::ExprBytesLiteral(_) | AnyNodeRef::BytesLiteral(_)
        ) {
            LocalFactBytes::NeedsScratch
        } else {
            LocalFactBytes::Absent
        };
    }
    if property == SyntaxProperty::NumericDigits {
        let AnyNodeRef::ExprNumberLiteral(lit) = node else {
            return LocalFactBytes::Absent;
        };
        let start = SlicePos(usize::from(lit.range().start()));
        let end = SlicePos(usize::from(lit.range().end()));
        return LocalFactBytes::Found(ByteSlice::from(
            slice_source(source, start, end).0.as_bytes(),
        ));
    }
    if matches!(
        property,
        SyntaxProperty::ExpressionKey | SyntaxProperty::ConstantKey
    ) {
        return LocalFactBytes::NeedsScratch;
    }
    LocalFactBytes::Absent
}

/// Write a `StaticName`, `StringDecoded`, `ExpressionKey`, or `ConstantKey` fact into reusable `scratch`.
pub(in super::super) fn write_scratch_fact(
    node: AnyNodeRef<'_>,
    source: SourceText<'_>,
    property: SyntaxProperty,
    scratch: &mut TextScratch,
) -> Flag {
    if property == SyntaxProperty::StaticName {
        return ScratchFactWriter { node, scratch }.write_static_name();
    }
    if property == SyntaxProperty::StringDecoded {
        return ScratchFactWriter { node, scratch }.write_string_decoded();
    }
    if property == SyntaxProperty::ExpressionKey {
        return match expr_key::write_expression_key(node, source, scratch) {
            Ok(()) => Flag::Raised,
            Err(_) => Flag::Lowered,
        };
    }
    if property == SyntaxProperty::ConstantKey {
        return match facts_constant::write_constant_key(node, scratch) {
            ConstantWriteOutcome::Written => Flag::Raised,
            ConstantWriteOutcome::NoKey(_) => Flag::Lowered,
        };
    }
    Flag::Lowered
}

/// Extract rawness flag and source span for a string or bytes literal node.
fn string_meta(node: AnyNodeRef<'_>) -> Result<StringMeta, FactMiss> {
    let (raw, range) = if let AnyNodeRef::ExprStringLiteral(expr) = node {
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
    Ok(StringMeta {
        is_raw: if raw { Flag::Raised } else { Flag::Lowered },
        range,
    })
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
    let meta = string_meta(node)?;
    let is_raw = meta.is_raw == Flag::Raised;
    if property == SyntaxProperty::StringRaw {
        Ok(SyntaxValue::Number(i64::from(is_raw).into()))
    } else if property == SyntaxProperty::StringEscaped {
        let start = SlicePos(usize::from(meta.range.start()));
        let end = SlicePos(usize::from(meta.range.end()));
        let raw_slice = slice_source(source, start, end);
        Ok(SyntaxValue::Number(
            i64::from(!is_raw && raw_slice.0.contains('\\')).into(),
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
        return facts_numeric::numeric_order_fact(node);
    }
    let AnyNodeRef::ExprNumberLiteral(lit) = node else {
        return Err(FactMiss::Inapplicable);
    };
    let start = SlicePos(usize::from(lit.range().start()));
    let end = SlicePos(usize::from(lit.range().end()));
    let raw = slice_source(source, start, end).0;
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
