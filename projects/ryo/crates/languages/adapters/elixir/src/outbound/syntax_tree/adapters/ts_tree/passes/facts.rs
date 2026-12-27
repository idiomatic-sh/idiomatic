//! Node-local pure Elixir language facts (names, numbers, strings, purity, and expression keys).

use super::super::constants::{BIN_LOWER, BIN_UPPER, HEX_LOWER, HEX_UPPER, OCT_LOWER, OCT_UPPER};
use super::super::schemas;
use super::super::types::{ExFactMiss, ExGrammarTables, ExSourceText};
use super::expr_key;
use crate::domain::labels::types::Field;
use core::fmt::Write as _;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxPropertyMask,
};
use ryo_language::{FieldCode, Flag, SyntaxProperty};
use std::borrow::Cow;
use tree_sitter::Node as TsNode;

/// Immutable capability contract for the Elixir `tree-sitter-elixir` adapter.
pub(in super::super) fn capabilities() -> ProviderCapabilities {
    let supported_properties = SyntaxPropertyMask::ALL
        .without(SyntaxProperty::NumericSuffix)
        .without(SyntaxProperty::NumericExact)
        .without(SyntaxProperty::DecorationTarget)
        .without(SyntaxProperty::DecorationArguments)
        .without(SyntaxProperty::DecorationItem)
        .without(SyntaxProperty::BindingTarget)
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
    multi_valued_fields.insert(FieldCode::from(Field::Operand));
    ProviderCapabilities {
        supported_properties,
        token_properties: supported_properties,
        static_name_raw_bytes: RawNameNormalization::VerbatimOrBackslashEscaped,
        string_decoded_source: StringDecodedSource::LocalSpan,
        multi_valued_fields,
    }
}

/// Report whether `property` is supported by the Elixir `tree-sitter-elixir` adapter.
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

/// Resolve a node-local pure Elixir language fact directly from `TsNode`.
pub(in super::super) fn node_fact(
    node: TsNode<'_>,
    source: ExSourceText<'_>,
    tables: &ExGrammarTables,
    property: SyntaxProperty,
) -> Result<SyntaxValue, WalkError> {
    match property {
        SyntaxProperty::StaticName => {
            Ok(static_name(node, source, tables).unwrap_or(SyntaxValue::Absent))
        }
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
            Ok(numeric_fact(node, source, tables, property).unwrap_or(SyntaxValue::Absent))
        }
        SyntaxProperty::ExpressionPure => {
            Ok(expr_key::expression_pure(node, source, tables).unwrap_or(SyntaxValue::Absent))
        }
        SyntaxProperty::ExpressionKey => {
            Ok(expr_key::expression_key(node, source, tables).unwrap_or(SyntaxValue::Absent))
        }
        SyntaxProperty::RangeStart | SyntaxProperty::RangeEnd => {
            Ok(range_fact(node, source, tables, property).unwrap_or(SyntaxValue::Absent))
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

/// Decode one Elixir escape sequence token (e.g. `\n`, `\x41`, `\u{1F600}`).
fn decode_escape(raw: &str, out: &mut String) {
    let Some(rest) = raw.strip_prefix('\\') else {
        out.push_str(raw);
        return;
    };
    if let Some(hex) = rest
        .strip_prefix("u{")
        .and_then(|inner| inner.strip_suffix('}'))
        .or_else(|| {
            let inner = rest.strip_prefix("x{")?;
            inner.strip_suffix('}')
        })
        .or_else(|| rest.strip_prefix('u'))
        .or_else(|| rest.strip_prefix('x'))
    {
        if let Ok(code) = u32::from_str_radix(hex, 16_u32)
            && let Some(ch) = char::from_u32(code)
        {
            out.push(ch);
            return;
        }
        out.push_str(raw);
        return;
    }
    match rest {
        "n" => out.push('\n'),
        "r" => out.push('\r'),
        "t" => out.push('\t'),
        "0" => out.push('\0'),
        "a" => out.push('\x07'),
        "b" => out.push('\x08'),
        "d" => out.push('\x7f'),
        "e" => out.push('\x1b'),
        "f" => out.push('\x0c'),
        "v" => out.push('\x0b'),
        "\\" => out.push('\\'),
        "\"" => out.push('"'),
        "'" => out.push('\''),
        other => out.push_str(other),
    }
}

/// Decode a quoted Elixir literal (`string`, `charlist`, `quoted_atom`, `quoted_keyword`, `sigil`).
///
/// Returns `Err(ExFactMiss::Inapplicable)` when the literal contains dynamic `interpolation`.
fn decode_quoted_children(
    node: TsNode<'_>,
    source: ExSourceText<'_>,
) -> Result<String, ExFactMiss> {
    let mut out = String::new();
    let mut cursor = node.walk();
    if cursor.goto_first_child() {
        loop {
            let child = cursor.node();
            match child.kind() {
                "interpolation" => return Err(ExFactMiss::Inapplicable),
                "quoted_content" => out.push_str(schemas::node_text(child, source)),
                "escape_sequence" => decode_escape(schemas::node_text(child, source), &mut out),
                _ => {}
            }
            if !cursor.goto_next_sibling() {
                break;
            }
        }
    }
    Ok(out)
}

/// Extract static name of a `unary_operator` module attribute `@name` / `@name(...)`.
fn attribute_static_name<'ast>(
    node: TsNode<'_>,
    source: ExSourceText<'ast>,
    tables: &ExGrammarTables,
) -> Result<&'ast str, ExFactMiss> {
    let op_id = tables.ts_field_id_for(Field::Operator);
    let operand_id = tables.ts_field_id_for(Field::Operand);
    let Some(op_node) = node.child_by_field_id(op_id) else {
        return Err(ExFactMiss::Inapplicable);
    };
    if schemas::node_text(op_node, source) != "@" {
        return Err(ExFactMiss::Inapplicable);
    }
    let operand = node
        .child_by_field_id(operand_id)
        .ok_or(ExFactMiss::Inapplicable)?;
    match operand.kind() {
        "identifier" => Ok(schemas::node_text(operand, source)),
        "call" => {
            let target_id = tables.ts_field_id_for(Field::Target);
            let target = operand
                .child_by_field_id(target_id)
                .ok_or(ExFactMiss::Inapplicable)?;
            if target.kind() == "identifier" {
                Ok(schemas::node_text(target, source))
            } else {
                Err(ExFactMiss::Inapplicable)
            }
        }
        _ => Err(ExFactMiss::Inapplicable),
    }
}

/// Static identifier name borrowed from source text whenever no escape decoding is required.
pub(in super::super) fn static_name_cow<'ast>(
    mut node: TsNode<'_>,
    source: ExSourceText<'ast>,
    tables: &ExGrammarTables,
) -> Result<Cow<'ast, str>, ExFactMiss> {
    let text = loop {
        match node.kind() {
            "identifier"
            | "alias"
            | "operator_identifier"
            | "boolean"
            | "nil"
            | "sigil_name"
            | "sigil_modifiers" => break Cow::Borrowed(schemas::node_text(node, source)),
            "atom" => {
                let raw = schemas::node_text(node, source);
                break Cow::Borrowed(raw.strip_prefix(':').unwrap_or(raw));
            }
            "keyword" => {
                let raw = schemas::node_text(node, source).trim_end();
                break Cow::Borrowed(raw.strip_suffix(':').unwrap_or(raw));
            }
            "quoted_atom" | "quoted_keyword" => {
                break Cow::Owned(decode_quoted_children(node, source)?);
            }
            "dot" => {
                let right_id = tables.ts_field_id_for(Field::Right);
                node = node
                    .child_by_field_id(right_id)
                    .ok_or(ExFactMiss::Inapplicable)?;
            }
            "call" => {
                let target_id = tables.ts_field_id_for(Field::Target);
                node = node
                    .child_by_field_id(target_id)
                    .ok_or(ExFactMiss::Inapplicable)?;
            }
            "pair" => {
                let key_id = tables.ts_field_id_for(Field::Key);
                node = node
                    .child_by_field_id(key_id)
                    .ok_or(ExFactMiss::Inapplicable)?;
            }
            "sigil" => {
                break Cow::Borrowed(sigil_name_text(node, source));
            }
            "unary_operator" => {
                break Cow::Borrowed(attribute_static_name(node, source, tables)?);
            }
            _ => return Err(ExFactMiss::Inapplicable),
        }
    };
    if text.is_empty() {
        return Err(ExFactMiss::Inapplicable);
    }
    Ok(text)
}

/// Extract the `sigil_name` child text from a `sigil` node.
fn sigil_name_text<'ast>(node: TsNode<'_>, source: ExSourceText<'ast>) -> &'ast str {
    let mut cursor = node.walk();
    if cursor.goto_first_child() {
        loop {
            let child = cursor.node();
            if child.kind() == "sigil_name" {
                return schemas::node_text(child, source);
            }
            if !cursor.goto_next_sibling() {
                break;
            }
        }
    }
    ""
}

/// Raw string, charlist, quoted atom/keyword, or sigil slice borrowed directly from source text.
pub(in super::super) fn string_raw_str<'ast>(
    node: TsNode<'_>,
    source: ExSourceText<'ast>,
) -> Result<&'ast str, ExFactMiss> {
    if !matches!(
        node.kind(),
        "string" | "charlist" | "quoted_atom" | "quoted_keyword" | "sigil"
    ) {
        return Err(ExFactMiss::Inapplicable);
    }
    Ok(schemas::node_text(node, source))
}

/// Numeric digits slice borrowed directly from source text.
pub(in super::super) fn numeric_digits_str<'ast>(
    node: TsNode<'_>,
    source: ExSourceText<'ast>,
) -> Result<&'ast str, ExFactMiss> {
    if !matches!(node.kind(), "integer" | "float") {
        return Err(ExFactMiss::Inapplicable);
    }
    Ok(schemas::node_text(node, source))
}

/// Static identifier name carried directly by an Elixir AST production.
fn static_name(
    node: TsNode<'_>,
    source: ExSourceText<'_>,
    tables: &ExGrammarTables,
) -> Result<SyntaxValue, ExFactMiss> {
    Ok(SyntaxValue::Text(
        static_name_cow(node, source, tables)?.as_ref().into(),
    ))
}

/// String, charlist, quoted atom/keyword, and sigil literal facts.
fn string_fact(
    node: TsNode<'_>,
    source: ExSourceText<'_>,
    property: SyntaxProperty,
) -> Result<SyntaxValue, ExFactMiss> {
    if !matches!(
        node.kind(),
        "string" | "charlist" | "quoted_atom" | "quoted_keyword" | "sigil"
    ) {
        return Err(ExFactMiss::Inapplicable);
    }
    if property == SyntaxProperty::StringRaw {
        return Ok(SyntaxValue::Text(schemas::node_text(node, source).into()));
    }
    if property == SyntaxProperty::StringEscaped {
        let mut escaped = 0_i64;
        let mut cursor = node.walk();
        if cursor.goto_first_child() {
            loop {
                if cursor.node().kind() == "escape_sequence" {
                    escaped = 1_i64;
                    break;
                }
                if !cursor.goto_next_sibling() {
                    break;
                }
            }
        }
        return Ok(SyntaxValue::Number(escaped.into()));
    }
    if property == SyntaxProperty::StringDecoded {
        let decoded = decode_quoted_children(node, source)?;
        return Ok(SyntaxValue::Text(decoded.into()));
    }
    Err(ExFactMiss::Inapplicable)
}

/// Parse an Elixir integer literal (`0x`, `0o`, `0b`, or decimal with `_` separators).
fn parse_elixir_int(raw: &str) -> Result<(u32, u128), ExFactMiss> {
    let (radix, body) = if let Some(rest) = raw
        .strip_prefix(HEX_LOWER)
        .or_else(|| raw.strip_prefix(HEX_UPPER))
    {
        (16_u32, rest)
    } else if let Some(rest) = raw
        .strip_prefix(OCT_LOWER)
        .or_else(|| raw.strip_prefix(OCT_UPPER))
    {
        (8_u32, rest)
    } else if let Some(rest) = raw
        .strip_prefix(BIN_LOWER)
        .or_else(|| raw.strip_prefix(BIN_UPPER))
    {
        (2_u32, rest)
    } else {
        (10_u32, raw)
    };
    let clean: String = body.chars().filter(|ch| *ch != '_').collect();
    let Ok(val) = u128::from_str_radix(&clean, radix) else {
        return Err(ExFactMiss::Overflow);
    };
    Ok((radix, val))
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

/// Encode an integer magnitude with sign into a lexicographically sortable key.
fn encode_int_order(magnitude: u128, sign: NumSign) -> Result<SyntaxValue, ExFactMiss> {
    let (tag, bits) = if sign == NumSign::Negative && magnitude > 0_u128 {
        ('0', !magnitude)
    } else {
        ('1', magnitude)
    };
    let mut key = String::with_capacity(34_usize);
    if write!(key, "i{tag}{bits:032x}").is_err() {
        return Err(ExFactMiss::Overflow);
    }
    Ok(SyntaxValue::Text(key.into()))
}

/// Encode an `f64` with sign into a lexicographically sortable key.
fn encode_float_order(val: f64, sign: NumSign) -> Result<SyntaxValue, ExFactMiss> {
    if val.is_nan() {
        return Err(ExFactMiss::Inapplicable);
    }
    let signed = if sign == NumSign::Negative { -val } else { val };
    let bits = signed.to_bits();
    let ordered = if (bits & (1_u64 << 63_u32)) != 0_u64 {
        !bits
    } else {
        bits ^ (1_u64 << 63_u32)
    };
    let mut key = String::with_capacity(17_usize);
    if write!(key, "f{ordered:016x}").is_err() {
        return Err(ExFactMiss::Overflow);
    }
    Ok(SyntaxValue::Text(key.into()))
}

/// Compute `SyntaxProperty::NumericOrder` on integers, floats, and unary signed expressions.
fn numeric_order(
    mut node: TsNode<'_>,
    source: ExSourceText<'_>,
    tables: &ExGrammarTables,
) -> Result<SyntaxValue, ExFactMiss> {
    let mut sign = NumSign::NonNegative;
    let op_id = tables.ts_field_id_for(Field::Operator);
    let operand_id = tables.ts_field_id_for(Field::Operand);
    loop {
        match node.kind() {
            "unary_operator" => {
                let op = node
                    .child_by_field_id(op_id)
                    .map(|child| schemas::node_text(child, source));
                match op {
                    Some("-") => sign = sign.toggle(),
                    Some("+") => {}
                    _ => return Err(ExFactMiss::Inapplicable),
                }
                if let Some(child) = node.child_by_field_id(operand_id) {
                    node = child;
                } else {
                    return Err(ExFactMiss::Inapplicable);
                }
            }
            "integer" => {
                let (_, val) = parse_elixir_int(schemas::node_text(node, source))?;
                return encode_int_order(val, sign);
            }
            "float" => {
                let clean: String = schemas::node_text(node, source)
                    .chars()
                    .filter(|ch| *ch != '_')
                    .collect();
                let Ok(parsed) = clean.parse::<f64>() else {
                    return Err(ExFactMiss::Inapplicable);
                };
                return encode_float_order(parsed, sign);
            }
            _ => return Err(ExFactMiss::Inapplicable),
        }
    }
}

/// Numeric literal facts for Elixir `integer`, `float`, and signed `unary_operator`.
fn numeric_fact(
    node: TsNode<'_>,
    source: ExSourceText<'_>,
    tables: &ExGrammarTables,
    property: SyntaxProperty,
) -> Result<SyntaxValue, ExFactMiss> {
    if property == SyntaxProperty::NumericOrder {
        return numeric_order(node, source, tables);
    }
    let kind = node.kind();
    if !matches!(kind, "integer" | "float") {
        return Err(ExFactMiss::Inapplicable);
    }
    let raw = schemas::node_text(node, source);
    if property == SyntaxProperty::NumericFloat {
        return Ok(SyntaxValue::Number(i64::from(kind == "float").into()));
    }
    if property == SyntaxProperty::NumericDigits {
        return Ok(SyntaxValue::Text(raw.into()));
    }
    if kind != "integer" {
        return Err(ExFactMiss::Inapplicable);
    }
    let (radix, val) = parse_elixir_int(raw)?;
    if property == SyntaxProperty::NumericRadix {
        return Ok(SyntaxValue::Number(i64::from(radix).into()));
    }
    if property == SyntaxProperty::NumericValue {
        let Ok(signed) = i64::try_from(val) else {
            return Err(ExFactMiss::Overflow);
        };
        return Ok(SyntaxValue::Number(signed.into()));
    }
    Err(ExFactMiss::Inapplicable)
}

/// Return the sole concrete AST child of a `block` node, or `Inapplicable` if 0 or >1 exist.
fn single_block_child<'ast>(
    node: TsNode<'ast>,
    tables: &ExGrammarTables,
) -> Result<TsNode<'ast>, ExFactMiss> {
    let mut cursor = node.walk();
    let mut child_count = 0_usize;
    let mut only = node;
    if cursor.goto_first_child() {
        loop {
            let child = cursor.node();
            if tables.is_ast(child.kind_id()) == Flag::Raised {
                child_count += 1_usize;
                if child_count > 1_usize {
                    return Err(ExFactMiss::Inapplicable);
                }
                only = child;
            }
            if !cursor.goto_next_sibling() {
                break;
            }
        }
    }
    if child_count != 1_usize {
        return Err(ExFactMiss::Inapplicable);
    }
    Ok(only)
}

/// Unwrap single-expression parenthesized `block` nodes around an Elixir expression.
fn unwrap_single_block<'ast>(
    mut node: TsNode<'ast>,
    tables: &ExGrammarTables,
) -> Result<TsNode<'ast>, ExFactMiss> {
    while node.kind() == "block" {
        node = single_block_child(node, tables)?;
    }
    Ok(node)
}

/// Unwrap an Elixir range (`a..b`) or stepped range (`a..b//step`) to its `..` `binary_operator`.
fn unwrap_range_node<'ast>(
    node: TsNode<'ast>,
    source: ExSourceText<'_>,
    tables: &ExGrammarTables,
) -> Result<TsNode<'ast>, ExFactMiss> {
    let node = unwrap_single_block(node, tables)?;
    if node.kind() != "binary_operator" {
        return Err(ExFactMiss::Inapplicable);
    }
    let op_id = tables.ts_field_id_for(Field::Operator);
    let op_node = node
        .child_by_field_id(op_id)
        .ok_or(ExFactMiss::Inapplicable)?;
    match schemas::node_text(op_node, source) {
        ".." => Ok(node),
        "//" => {
            let left_id = tables.ts_field_id_for(Field::Left);
            let left = node
                .child_by_field_id(left_id)
                .ok_or(ExFactMiss::Inapplicable)?;
            let left = unwrap_single_block(left, tables)?;
            if left.kind() != "binary_operator" {
                return Err(ExFactMiss::Inapplicable);
            }
            let inner_op = left
                .child_by_field_id(op_id)
                .ok_or(ExFactMiss::Inapplicable)?;
            if schemas::node_text(inner_op, source) == ".." {
                Ok(left)
            } else {
                Err(ExFactMiss::Inapplicable)
            }
        }
        _ => Err(ExFactMiss::Inapplicable),
    }
}

/// Parse an integer expression (optionally parenthesized or unary signed) into `i64`.
fn signed_integer(
    mut node: TsNode<'_>,
    source: ExSourceText<'_>,
    tables: &ExGrammarTables,
) -> Result<i64, ExFactMiss> {
    let mut neg = Flag::Lowered;
    let op_id = tables.ts_field_id_for(Field::Operator);
    let operand_id = tables.ts_field_id_for(Field::Operand);
    loop {
        node = unwrap_single_block(node, tables)?;
        match node.kind() {
            "unary_operator" => {
                let op = node
                    .child_by_field_id(op_id)
                    .map(|child| schemas::node_text(child, source));
                match op {
                    Some("-") => {
                        neg = if neg == Flag::Raised {
                            Flag::Lowered
                        } else {
                            Flag::Raised
                        };
                    }
                    Some("+") => {}
                    _ => return Err(ExFactMiss::Inapplicable),
                }
                node = node
                    .child_by_field_id(operand_id)
                    .ok_or(ExFactMiss::Inapplicable)?;
            }
            "integer" => {
                let (_, val) = parse_elixir_int(schemas::node_text(node, source))?;
                let Ok(magnitude) = i128::try_from(val) else {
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
                return Ok(value);
            }
            _ => return Err(ExFactMiss::Inapplicable),
        }
    }
}

/// Extract inclusive integer bounds (`RangeStart`, `RangeEnd`) from Elixir integers and ranges.
fn range_fact(
    node: TsNode<'_>,
    source: ExSourceText<'_>,
    tables: &ExGrammarTables,
    property: SyntaxProperty,
) -> Result<SyntaxValue, ExFactMiss> {
    let endpoint_field = if property == SyntaxProperty::RangeStart {
        Field::Left
    } else if property == SyntaxProperty::RangeEnd {
        Field::Right
    } else {
        return Err(ExFactMiss::Inapplicable);
    };
    let bound = if let Ok(range_node) = unwrap_range_node(node, source, tables) {
        let endpoint = range_node
            .child_by_field_id(tables.ts_field_id_for(endpoint_field))
            .ok_or(ExFactMiss::Inapplicable)?;
        signed_integer(endpoint, source, tables)?
    } else {
        signed_integer(node, source, tables)?
    };
    Ok(SyntaxValue::Number(bound.into()))
}
