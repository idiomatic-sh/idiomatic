//! Node-local pure Elixir language facts (names, numbers, strings, ranges, purity, expression keys).

use super::super::constants::{
    BIN_LOWER, BIN_UPPER, ESCAPE_A, ESCAPE_B, ESCAPE_BACKSLASH, ESCAPE_D, ESCAPE_DOUBLE_QUOTE,
    ESCAPE_E, ESCAPE_F, ESCAPE_HEX_OPEN, ESCAPE_N, ESCAPE_R, ESCAPE_SINGLE_QUOTE, ESCAPE_T,
    ESCAPE_UNICODE_OPEN, ESCAPE_V, ESCAPE_ZERO, HEX_LOWER, HEX_UPPER, OCT_LOWER, OCT_UPPER,
};
use super::super::schemas;
use super::super::types::{
    DecodedChar, ExDecodedText, ExFactMiss, ExNameText, ExNode, ExSlice, ExSourceText,
    IntMagnitude, IntRadix, NodeSlot, ParsedElixirInt, SignedInt,
};
use super::expr_key;
use crate::domain::labels::types::Field;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{
    FloatOrderValue, IntOrderInput, OrderSign, SyntaxValue,
};
use ryo_language::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers,
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxPropertyMask,
};
use ryo_language::{FieldCode, Flag, SyntaxProperty};
use ryo_parser::FlatNode;
use ryo_parser_elixir::{ElixirField, ElixirNodeKind, ElixirOperator};

/// Immutable capability contract for the pure-Rust Elixir syntax-tree adapter.
pub(in super::super) fn capabilities() -> ProviderCapabilities {
    let supported_properties = SyntaxPropertyMask::ALL
        - SyntaxProperty::NumericSuffix
        - SyntaxProperty::NumericExact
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
    multi_valued_fields |= FieldCode::from(Field::Operand);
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

/// Report whether `property` is supported by the pure-Rust Elixir adapter.
pub(in super::super) const fn is_supported_property(property: SyntaxProperty) -> Flag {
    if matches!(
        property,
        SyntaxProperty::NumericSuffix
            | SyntaxProperty::NumericExact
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

/// Resolve a node-local pure Elixir language fact directly from `&[FlatNode]`.
pub(in super::super) fn node_fact(
    nodes: &[FlatNode<ElixirNodeKind, ElixirField>],
    operators: &[ElixirOperator],
    node: ExNode,
    source: ExSourceText<'_>,
    property: SyntaxProperty,
) -> Result<SyntaxValue, WalkError> {
    match property {
        SyntaxProperty::StaticName => Ok(static_name_text(nodes, operators, node, source)
            .map_or(SyntaxValue::Absent, |name| {
                SyntaxValue::Text(name.as_ref().into())
            })),
        SyntaxProperty::StringRaw => Ok(string_raw_slice(nodes, node, source)
            .map_or(SyntaxValue::Absent, |raw| SyntaxValue::Text(raw.0.into()))),
        SyntaxProperty::StringEscaped => {
            Ok(string_escaped(nodes, node).unwrap_or(SyntaxValue::Absent))
        }
        SyntaxProperty::StringDecoded => {
            let Some(&flat) = nodes.get(schemas::u32_to_usize(node.0)) else {
                return Ok(SyntaxValue::Absent);
            };
            if matches!(
                flat.kind(),
                ElixirNodeKind::String
                    | ElixirNodeKind::Charlist
                    | ElixirNodeKind::QuotedAtom
                    | ElixirNodeKind::QuotedKeyword
                    | ElixirNodeKind::Sigil
            ) {
                Ok(decode_quoted_children(nodes, node, source)
                    .map_or(SyntaxValue::Absent, |decoded| {
                        SyntaxValue::Text(decoded.0.into())
                    }))
            } else {
                Ok(SyntaxValue::Absent)
            }
        }
        SyntaxProperty::NumericOrder => {
            Ok(numeric_order(nodes, operators, node, source).unwrap_or(SyntaxValue::Absent))
        }
        SyntaxProperty::NumericValue
        | SyntaxProperty::NumericFloat
        | SyntaxProperty::NumericRadix
        | SyntaxProperty::NumericDigits => {
            Ok(numeric_fact(nodes, node, source, property).unwrap_or(SyntaxValue::Absent))
        }
        SyntaxProperty::ExpressionPure => {
            Ok(expr_key::expression_pure(nodes, operators, node).unwrap_or(SyntaxValue::Absent))
        }
        SyntaxProperty::ExpressionKey => {
            Ok(expr_key::expression_key(nodes, operators, node, source)
                .unwrap_or(SyntaxValue::Absent))
        }
        SyntaxProperty::RangeStart => {
            let bound = range_endpoint(nodes, operators, node, ElixirField::Left)
                .and_then(|endpoint| signed_integer(nodes, operators, endpoint, source));
            Ok(bound.map_or(SyntaxValue::Absent, |val| SyntaxValue::Number(val.0.into())))
        }
        SyntaxProperty::RangeEnd => {
            let bound = range_endpoint(nodes, operators, node, ElixirField::Right)
                .and_then(|endpoint| signed_integer(nodes, operators, endpoint, source));
            Ok(bound.map_or(SyntaxValue::Absent, |val| SyntaxValue::Number(val.0.into())))
        }
        SyntaxProperty::QualifiedName
        | SyntaxProperty::NumericSuffix
        | SyntaxProperty::NumericExact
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

/// Decoded output of one Elixir escape sequence token.
enum DecodedEscape<'a> {
    /// Single Unicode scalar value (e.g. `\n`, `\u{1F600}`).
    Char(DecodedChar),
    /// Borrowed literal or unrecognized slice from source text.
    Slice(ExSlice<'a>),
}

/// Decode one Elixir escape sequence token (e.g. `\n`, `\x41`, `\u{1F600}`).
fn decode_escape(raw: ExSlice<'_>) -> DecodedEscape<'_> {
    let Some(rest) = raw.0.strip_prefix('\\') else {
        return DecodedEscape::Slice(raw);
    };
    if let Some(hex) = rest
        .strip_prefix(ESCAPE_UNICODE_OPEN)
        .and_then(|inner| inner.strip_suffix('}'))
        .or_else(|| {
            let inner = rest.strip_prefix(ESCAPE_HEX_OPEN)?;
            inner.strip_suffix('}')
        })
        .or_else(|| rest.strip_prefix('u'))
        .or_else(|| rest.strip_prefix('x'))
    {
        if let Ok(code) = u32::from_str_radix(hex, 16_u32)
            && let Some(ch) = char::from_u32(code)
        {
            return DecodedEscape::Char(DecodedChar(ch));
        }
        return DecodedEscape::Slice(raw);
    }
    match rest {
        ESCAPE_N => DecodedEscape::Char(DecodedChar('\n')),
        ESCAPE_R => DecodedEscape::Char(DecodedChar('\r')),
        ESCAPE_T => DecodedEscape::Char(DecodedChar('\t')),
        ESCAPE_ZERO => DecodedEscape::Char(DecodedChar('\0')),
        ESCAPE_A => DecodedEscape::Char(DecodedChar('\x07')),
        ESCAPE_B => DecodedEscape::Char(DecodedChar('\x08')),
        ESCAPE_D => DecodedEscape::Char(DecodedChar('\x7f')),
        ESCAPE_E => DecodedEscape::Char(DecodedChar('\x1b')),
        ESCAPE_F => DecodedEscape::Char(DecodedChar('\x0c')),
        ESCAPE_V => DecodedEscape::Char(DecodedChar('\x0b')),
        ESCAPE_BACKSLASH => DecodedEscape::Char(DecodedChar('\\')),
        ESCAPE_DOUBLE_QUOTE => DecodedEscape::Char(DecodedChar('"')),
        ESCAPE_SINGLE_QUOTE => DecodedEscape::Char(DecodedChar('\'')),
        other => DecodedEscape::Slice(ExSlice(other)),
    }
}

/// Decode a quoted Elixir literal (`String`, `Charlist`, `QuotedAtom`, `QuotedKeyword`, `Sigil`).
///
/// Returns `Err(ExFactMiss::Inapplicable)` when the literal contains dynamic `Interpolation`.
fn decode_quoted_children(
    nodes: &[FlatNode<ElixirNodeKind, ElixirField>],
    node: ExNode,
    source: ExSourceText<'_>,
) -> Result<ExDecodedText, ExFactMiss> {
    let Some(&flat) = nodes.get(schemas::u32_to_usize(node.0)) else {
        return Err(ExFactMiss::Inapplicable);
    };
    let span_len = u32::from(flat.end()).saturating_sub(u32::from(flat.start()));
    let mut out = String::with_capacity(schemas::u32_to_usize(span_len));
    let subtree_end = u32::from(flat.subtree_end());
    let mut child = node.0.saturating_add(1_u32);
    while child < subtree_end {
        let Some(&cflat) = nodes.get(schemas::u32_to_usize(child)) else {
            break;
        };
        if cflat.kind() == ElixirNodeKind::Interpolation {
            return Err(ExFactMiss::Inapplicable);
        }
        if cflat.kind() == ElixirNodeKind::QuotedContent {
            out.push_str(schemas::flat_text(cflat, source));
        } else if cflat.kind() == ElixirNodeKind::EscapeSequence {
            match decode_escape(ExSlice(schemas::flat_text(cflat, source))) {
                DecodedEscape::Char(ch) => out.push(ch.0),
                DecodedEscape::Slice(slice) => out.push_str(slice.0),
            }
        } else {
            // Non-content child (e.g. sigil name/modifiers).
        }
        child = u32::from(cflat.subtree_end());
    }
    Ok(ExDecodedText(out))
}

/// Extract static name of a `UnaryOperator` module attribute `@name` / `@name(...)`.
fn attribute_static_name<'ast>(
    nodes: &[FlatNode<ElixirNodeKind, ElixirField>],
    operators: &[ElixirOperator],
    node: ExNode,
    source: ExSourceText<'ast>,
) -> Result<ExSlice<'ast>, ExFactMiss> {
    if schemas::node_op(operators, node) != ElixirOperator::At {
        return Err(ExFactMiss::Inapplicable);
    }
    let NodeSlot::Present(operand) = schemas::child_by_field(nodes, node, ElixirField::Operand)
    else {
        return Err(ExFactMiss::Inapplicable);
    };
    let Some(&oflat) = nodes.get(schemas::u32_to_usize(operand.0)) else {
        return Err(ExFactMiss::Inapplicable);
    };
    if oflat.kind() == ElixirNodeKind::Identifier {
        return Ok(ExSlice(schemas::node_text(nodes, operand, source)));
    }
    if oflat.kind() == ElixirNodeKind::Call {
        let NodeSlot::Present(target) =
            schemas::child_by_field(nodes, operand, ElixirField::Target)
        else {
            return Err(ExFactMiss::Inapplicable);
        };
        let Some(&tflat) = nodes.get(schemas::u32_to_usize(target.0)) else {
            return Err(ExFactMiss::Inapplicable);
        };
        if tflat.kind() == ElixirNodeKind::Identifier {
            return Ok(ExSlice(schemas::node_text(nodes, target, source)));
        }
    }
    Err(ExFactMiss::Inapplicable)
}

/// Static identifier name borrowed from source text whenever no escape decoding is required.
pub(in super::super) fn static_name_text<'ast>(
    nodes: &[FlatNode<ElixirNodeKind, ElixirField>],
    operators: &[ElixirOperator],
    mut node: ExNode,
    source: ExSourceText<'ast>,
) -> Result<ExNameText<'ast>, ExFactMiss> {
    loop {
        let Some(&flat) = nodes.get(schemas::u32_to_usize(node.0)) else {
            return Err(ExFactMiss::Inapplicable);
        };
        if flat.kind() == ElixirNodeKind::Dot {
            let NodeSlot::Present(right) = schemas::child_by_field(nodes, node, ElixirField::Right)
            else {
                return Err(ExFactMiss::Inapplicable);
            };
            node = right;
        } else if flat.kind() == ElixirNodeKind::Call {
            let NodeSlot::Present(target) =
                schemas::child_by_field(nodes, node, ElixirField::Target)
            else {
                return Err(ExFactMiss::Inapplicable);
            };
            node = target;
        } else if flat.kind() == ElixirNodeKind::Pair {
            let NodeSlot::Present(key) = schemas::child_by_field(nodes, node, ElixirField::Key)
            else {
                return Err(ExFactMiss::Inapplicable);
            };
            node = key;
        } else {
            break;
        }
    }
    let Some(&flat) = nodes.get(schemas::u32_to_usize(node.0)) else {
        return Err(ExFactMiss::Inapplicable);
    };
    let text = match flat.kind() {
        ElixirNodeKind::Identifier
        | ElixirNodeKind::Alias
        | ElixirNodeKind::OperatorIdentifier
        | ElixirNodeKind::Boolean
        | ElixirNodeKind::Nil
        | ElixirNodeKind::SigilName
        | ElixirNodeKind::SigilModifiers => {
            ExNameText::Borrowed(ExSlice(schemas::node_text(nodes, node, source)))
        }
        ElixirNodeKind::Atom => {
            let raw = schemas::node_text(nodes, node, source);
            ExNameText::Borrowed(ExSlice(raw.strip_prefix(':').unwrap_or(raw)))
        }
        ElixirNodeKind::Keyword => {
            let raw = schemas::node_text(nodes, node, source).trim_end();
            ExNameText::Borrowed(ExSlice(raw.strip_suffix(':').unwrap_or(raw)))
        }
        ElixirNodeKind::QuotedAtom | ElixirNodeKind::QuotedKeyword => {
            ExNameText::Owned(decode_quoted_children(nodes, node, source)?)
        }
        ElixirNodeKind::Sigil => {
            let NodeSlot::Present(name) =
                schemas::child_by_kind(nodes, node, ElixirNodeKind::SigilName)
            else {
                return Err(ExFactMiss::Inapplicable);
            };
            ExNameText::Borrowed(ExSlice(schemas::node_text(nodes, name, source)))
        }
        ElixirNodeKind::UnaryOperator => {
            ExNameText::Borrowed(attribute_static_name(nodes, operators, node, source)?)
        }
        ElixirNodeKind::Source
        | ElixirNodeKind::AccessCall
        | ElixirNodeKind::AfterBlock
        | ElixirNodeKind::AnonymousFunction
        | ElixirNodeKind::Arguments
        | ElixirNodeKind::BinaryOperator
        | ElixirNodeKind::Bitstring
        | ElixirNodeKind::Block
        | ElixirNodeKind::Body
        | ElixirNodeKind::Call
        | ElixirNodeKind::CatchBlock
        | ElixirNodeKind::Char
        | ElixirNodeKind::Charlist
        | ElixirNodeKind::DoBlock
        | ElixirNodeKind::Dot
        | ElixirNodeKind::ElseBlock
        | ElixirNodeKind::EscapeSequence
        | ElixirNodeKind::Float
        | ElixirNodeKind::Integer
        | ElixirNodeKind::Interpolation
        | ElixirNodeKind::Keywords
        | ElixirNodeKind::List
        | ElixirNodeKind::Map
        | ElixirNodeKind::MapContent
        | ElixirNodeKind::Pair
        | ElixirNodeKind::QuotedContent
        | ElixirNodeKind::RescueBlock
        | ElixirNodeKind::StabClause
        | ElixirNodeKind::String
        | ElixirNodeKind::Struct
        | ElixirNodeKind::Tuple => {
            return Err(ExFactMiss::Inapplicable);
        }
    };
    if text.as_ref().is_empty() {
        return Err(ExFactMiss::Inapplicable);
    }
    Ok(text)
}

/// Raw string, charlist, quoted atom/keyword, or sigil slice borrowed directly from source text.
pub(in super::super) fn string_raw_slice<'ast>(
    nodes: &[FlatNode<ElixirNodeKind, ElixirField>],
    node: ExNode,
    source: ExSourceText<'ast>,
) -> Result<ExSlice<'ast>, ExFactMiss> {
    let Some(&flat) = nodes.get(schemas::u32_to_usize(node.0)) else {
        return Err(ExFactMiss::Inapplicable);
    };
    if !matches!(
        flat.kind(),
        ElixirNodeKind::String
            | ElixirNodeKind::Charlist
            | ElixirNodeKind::QuotedAtom
            | ElixirNodeKind::QuotedKeyword
            | ElixirNodeKind::Sigil
    ) {
        return Err(ExFactMiss::Inapplicable);
    }
    Ok(ExSlice(schemas::node_text(nodes, node, source)))
}

/// Numeric digits slice borrowed directly from source text.
pub(in super::super) fn numeric_digits_slice<'ast>(
    nodes: &[FlatNode<ElixirNodeKind, ElixirField>],
    node: ExNode,
    source: ExSourceText<'ast>,
) -> Result<ExSlice<'ast>, ExFactMiss> {
    let Some(&flat) = nodes.get(schemas::u32_to_usize(node.0)) else {
        return Err(ExFactMiss::Inapplicable);
    };
    if !matches!(flat.kind(), ElixirNodeKind::Integer | ElixirNodeKind::Float) {
        return Err(ExFactMiss::Inapplicable);
    }
    Ok(ExSlice(schemas::node_text(nodes, node, source)))
}

/// Report whether a string, charlist, quoted atom/keyword, or sigil contains escape sequences.
fn string_escaped(
    nodes: &[FlatNode<ElixirNodeKind, ElixirField>],
    node: ExNode,
) -> Result<SyntaxValue, ExFactMiss> {
    let Some(&flat) = nodes.get(schemas::u32_to_usize(node.0)) else {
        return Err(ExFactMiss::Inapplicable);
    };
    if !matches!(
        flat.kind(),
        ElixirNodeKind::String
            | ElixirNodeKind::Charlist
            | ElixirNodeKind::QuotedAtom
            | ElixirNodeKind::QuotedKeyword
            | ElixirNodeKind::Sigil
    ) {
        return Err(ExFactMiss::Inapplicable);
    }
    let mut escaped = 0_i64;
    let subtree_end = u32::from(flat.subtree_end());
    let mut child = node.0.saturating_add(1_u32);
    while child < subtree_end {
        let Some(&cflat) = nodes.get(schemas::u32_to_usize(child)) else {
            break;
        };
        if cflat.kind() == ElixirNodeKind::EscapeSequence {
            escaped = 1_i64;
            break;
        }
        child = u32::from(cflat.subtree_end());
    }
    Ok(SyntaxValue::Number(escaped.into()))
}

/// Parse an Elixir integer literal (`0x`, `0o`, `0b`, or decimal with `_` separators).
fn parse_elixir_int(raw: ExSlice<'_>) -> Result<ParsedElixirInt, ExFactMiss> {
    let (radix, body) = if let Some(rest) = raw
        .0
        .strip_prefix(HEX_LOWER)
        .or_else(|| raw.0.strip_prefix(HEX_UPPER))
    {
        (IntRadix(16_u32), rest)
    } else if let Some(rest) = raw
        .0
        .strip_prefix(OCT_LOWER)
        .or_else(|| raw.0.strip_prefix(OCT_UPPER))
    {
        (IntRadix(8_u32), rest)
    } else if let Some(rest) = raw
        .0
        .strip_prefix(BIN_LOWER)
        .or_else(|| raw.0.strip_prefix(BIN_UPPER))
    {
        (IntRadix(2_u32), rest)
    } else {
        (IntRadix(10_u32), raw.0)
    };
    let clean: String = body.chars().filter(|ch| *ch != '_').collect();
    let Ok(val) = u128::from_str_radix(&clean, radix.0) else {
        return Err(ExFactMiss::Overflow);
    };
    Ok(ParsedElixirInt {
        radix,
        value: IntMagnitude(val),
    })
}

/// Sign of an Elixir numeric literal or unary signed expression.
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

/// Compute `SyntaxProperty::NumericOrder` on integers, floats, and unary signed expressions.
fn numeric_order(
    nodes: &[FlatNode<ElixirNodeKind, ElixirField>],
    operators: &[ElixirOperator],
    mut node: ExNode,
    source: ExSourceText<'_>,
) -> Result<SyntaxValue, ExFactMiss> {
    let mut sign = NumSign::NonNegative;
    while let Some(&flat) = nodes.get(schemas::u32_to_usize(node.0))
        && flat.kind() == ElixirNodeKind::UnaryOperator
    {
        let op = schemas::node_op(operators, node);
        if op == ElixirOperator::Minus {
            sign = sign.toggle();
        } else if op == ElixirOperator::Plus {
            // Unary plus preserves sign.
        } else {
            return Err(ExFactMiss::Inapplicable);
        }
        let NodeSlot::Present(operand) = schemas::child_by_field(nodes, node, ElixirField::Operand)
        else {
            return Err(ExFactMiss::Inapplicable);
        };
        node = operand;
    }
    let Some(&flat) = nodes.get(schemas::u32_to_usize(node.0)) else {
        return Err(ExFactMiss::Inapplicable);
    };
    if flat.kind() == ElixirNodeKind::Integer {
        let parsed = parse_elixir_int(ExSlice(schemas::flat_text(flat, source)))?;
        let negative = if sign == NumSign::Negative {
            Flag::Raised
        } else {
            Flag::Lowered
        };
        return Ok(SyntaxValue::from(IntOrderInput {
            sign: if negative == Flag::Raised {
                OrderSign::Negative
            } else {
                OrderSign::NonNegative
            },
            magnitude: parsed.value.0,
        }));
    }
    if flat.kind() == ElixirNodeKind::Float {
        let clean: String = schemas::flat_text(flat, source)
            .chars()
            .filter(|ch| *ch != '_')
            .collect();
        let Ok(parsed) = clean.parse::<f64>() else {
            return Err(ExFactMiss::Inapplicable);
        };
        let signed = if sign == NumSign::Negative {
            -parsed
        } else {
            parsed
        };
        return Ok(SyntaxValue::from(FloatOrderValue(signed)));
    }
    Err(ExFactMiss::Inapplicable)
}

/// Numeric literal facts for Elixir `Integer` and `Float` literals.
fn numeric_fact(
    nodes: &[FlatNode<ElixirNodeKind, ElixirField>],
    node: ExNode,
    source: ExSourceText<'_>,
    property: SyntaxProperty,
) -> Result<SyntaxValue, ExFactMiss> {
    let Some(&flat) = nodes.get(schemas::u32_to_usize(node.0)) else {
        return Err(ExFactMiss::Inapplicable);
    };
    let kind = flat.kind();
    if !matches!(kind, ElixirNodeKind::Integer | ElixirNodeKind::Float) {
        return Err(ExFactMiss::Inapplicable);
    }
    let raw = schemas::flat_text(flat, source);
    if property == SyntaxProperty::NumericFloat {
        return Ok(SyntaxValue::Number(
            i64::from(kind == ElixirNodeKind::Float).into(),
        ));
    }
    if property == SyntaxProperty::NumericDigits {
        return Ok(SyntaxValue::Text(raw.into()));
    }
    if kind != ElixirNodeKind::Integer {
        return Err(ExFactMiss::Inapplicable);
    }
    let parsed = parse_elixir_int(ExSlice(raw))?;
    if property == SyntaxProperty::NumericRadix {
        return Ok(SyntaxValue::Number(i64::from(parsed.radix.0).into()));
    }
    if property == SyntaxProperty::NumericValue {
        let Ok(signed) = i64::try_from(parsed.value.0) else {
            return Err(ExFactMiss::Overflow);
        };
        return Ok(SyntaxValue::Number(signed.into()));
    }
    Err(ExFactMiss::Inapplicable)
}

/// Return the sole direct AST child of a `Block` node, or `Inapplicable` if 0 or >1 exist.
fn single_block_child(
    nodes: &[FlatNode<ElixirNodeKind, ElixirField>],
    node: ExNode,
) -> Result<ExNode, ExFactMiss> {
    let Some(&flat) = nodes.get(schemas::u32_to_usize(node.0)) else {
        return Err(ExFactMiss::Inapplicable);
    };
    let first = node.0.saturating_add(1_u32);
    if first >= u32::from(flat.subtree_end()) {
        return Err(ExFactMiss::Inapplicable);
    }
    let Some(&cflat) = nodes.get(schemas::u32_to_usize(first)) else {
        return Err(ExFactMiss::Inapplicable);
    };
    if cflat.subtree_end() != flat.subtree_end() {
        return Err(ExFactMiss::Inapplicable);
    }
    Ok(ExNode(first))
}

/// Resolve the target integer endpoint node of an Elixir integer, range (`a..b`), or stepped range (`a..b//step`).
fn range_endpoint(
    nodes: &[FlatNode<ElixirNodeKind, ElixirField>],
    operators: &[ElixirOperator],
    mut cur: ExNode,
    endpoint_field: ElixirField,
) -> Result<ExNode, ExFactMiss> {
    while let Some(&flat) = nodes.get(schemas::u32_to_usize(cur.0))
        && flat.kind() == ElixirNodeKind::Block
    {
        cur = single_block_child(nodes, cur)?;
    }
    let Some(&flat) = nodes.get(schemas::u32_to_usize(cur.0)) else {
        return Err(ExFactMiss::Inapplicable);
    };
    if flat.kind() != ElixirNodeKind::BinaryOperator {
        return Ok(cur);
    }
    let op = schemas::node_op(operators, cur);
    let range_node = if op == ElixirOperator::Range {
        cur
    } else if op == ElixirOperator::Step {
        let NodeSlot::Present(mut left) = schemas::child_by_field(nodes, cur, ElixirField::Left)
        else {
            return Err(ExFactMiss::Inapplicable);
        };
        while let Some(&lflat) = nodes.get(schemas::u32_to_usize(left.0))
            && lflat.kind() == ElixirNodeKind::Block
        {
            left = single_block_child(nodes, left)?;
        }
        let Some(&lflat) = nodes.get(schemas::u32_to_usize(left.0)) else {
            return Err(ExFactMiss::Inapplicable);
        };
        if lflat.kind() == ElixirNodeKind::BinaryOperator
            && schemas::node_op(operators, left) == ElixirOperator::Range
        {
            left
        } else {
            return Err(ExFactMiss::Inapplicable);
        }
    } else {
        return Err(ExFactMiss::Inapplicable);
    };
    match schemas::child_by_field(nodes, range_node, endpoint_field) {
        NodeSlot::Present(endpoint) => Ok(endpoint),
        NodeSlot::Absent => Err(ExFactMiss::Inapplicable),
    }
}

/// Parse an integer expression (optionally parenthesized or unary signed) into `SignedInt`.
fn signed_integer(
    nodes: &[FlatNode<ElixirNodeKind, ElixirField>],
    operators: &[ElixirOperator],
    mut node: ExNode,
    source: ExSourceText<'_>,
) -> Result<SignedInt, ExFactMiss> {
    let mut neg = Flag::Lowered;
    loop {
        let Some(&flat) = nodes.get(schemas::u32_to_usize(node.0)) else {
            return Err(ExFactMiss::Inapplicable);
        };
        if flat.kind() == ElixirNodeKind::Block {
            node = single_block_child(nodes, node)?;
        } else if flat.kind() == ElixirNodeKind::UnaryOperator {
            let op = schemas::node_op(operators, node);
            if op == ElixirOperator::Minus {
                neg = if neg == Flag::Raised {
                    Flag::Lowered
                } else {
                    Flag::Raised
                };
            } else if op == ElixirOperator::Plus {
                // Unary plus preserves sign.
            } else {
                return Err(ExFactMiss::Inapplicable);
            }
            let NodeSlot::Present(operand) =
                schemas::child_by_field(nodes, node, ElixirField::Operand)
            else {
                return Err(ExFactMiss::Inapplicable);
            };
            node = operand;
        } else if flat.kind() == ElixirNodeKind::Integer {
            break;
        } else {
            return Err(ExFactMiss::Inapplicable);
        }
    }
    let parsed = parse_elixir_int(ExSlice(schemas::node_text(nodes, node, source)))?;
    let Ok(magnitude) = i128::try_from(parsed.value.0) else {
        return Err(ExFactMiss::Overflow);
    };
    let signed = if neg == Flag::Raised {
        -magnitude
    } else {
        magnitude
    };
    let Ok(value) = i64::try_from(signed) else {
        return Err(ExFactMiss::Overflow);
    };
    Ok(SignedInt(value))
}
