//! Node-local pure Elixir language facts (names, numbers, strings, purity, and expression keys).

use super::super::constants::{
    BIN_LOWER, BIN_UPPER, HEX_LOWER, HEX_UPPER, OCT_LOWER, OCT_UPPER,
};
use super::super::schemas;
use super::super::types::{ExFactMiss, ExGrammarTables, ExSourceText};
use super::expr_key;
use crate::domain::labels::types::Field;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::{Flag, SyntaxProperty};
use tree_sitter::Node as TsNode;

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
            Ok(expression_pure(node, source, tables).unwrap_or(SyntaxValue::Absent))
        }
        SyntaxProperty::ExpressionKey => {
            Ok(expr_key::expression_key(node, source, tables).unwrap_or(SyntaxValue::Absent))
        }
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
fn decode_quoted_children(node: TsNode<'_>, source: ExSourceText<'_>) -> Result<String, ExFactMiss> {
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

/// Static identifier name carried directly by an Elixir AST production.
fn static_name(
    node: TsNode<'_>,
    source: ExSourceText<'_>,
    tables: &ExGrammarTables,
) -> Result<SyntaxValue, ExFactMiss> {
    let text: String = match node.kind() {
        "identifier"
        | "alias"
        | "operator_identifier"
        | "boolean"
        | "nil"
        | "sigil_name"
        | "sigil_modifiers" => schemas::node_text(node, source).to_owned(),
        "atom" => {
            let raw = schemas::node_text(node, source);
            raw.strip_prefix(':').unwrap_or(raw).to_owned()
        }
        "keyword" => {
            let raw = schemas::node_text(node, source).trim_end();
            raw.strip_suffix(':').unwrap_or(raw).to_owned()
        }
        "quoted_atom" | "quoted_keyword" => decode_quoted_children(node, source)?,
        "dot" => {
            let right_id = tables.ts_field_id_for(Field::Right);
            let right = node
                .child_by_field_id(right_id)
                .ok_or(ExFactMiss::Inapplicable)?;
            return static_name(right, source, tables);
        }
        "call" => {
            let target_id = tables.ts_field_id_for(Field::Target);
            let target = node
                .child_by_field_id(target_id)
                .ok_or(ExFactMiss::Inapplicable)?;
            return static_name(target, source, tables);
        }
        "pair" => {
            let key_id = tables.ts_field_id_for(Field::Key);
            let key = node
                .child_by_field_id(key_id)
                .ok_or(ExFactMiss::Inapplicable)?;
            return static_name(key, source, tables);
        }
        "sigil" => {
            let mut cursor = node.walk();
            let mut found = String::new();
            if cursor.goto_first_child() {
                loop {
                    let child = cursor.node();
                    if child.kind() == "sigil_name" {
                        found.push_str(schemas::node_text(child, source));
                        break;
                    }
                    if !cursor.goto_next_sibling() {
                        break;
                    }
                }
            }
            found
        }
        "unary_operator" => attribute_static_name(node, source, tables)?.to_owned(),
        _ => return Err(ExFactMiss::Inapplicable),
    };
    if text.is_empty() {
        return Err(ExFactMiss::Inapplicable);
    }
    Ok(SyntaxValue::Text(text.into()))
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

/// Encode an integer magnitude with sign into a lexicographically sortable key.
fn encode_int_order(magnitude: u128, neg: Flag) -> SyntaxValue {
    let (tag, bits) = if neg == Flag::Raised && magnitude > 0_u128 {
        ('0', !magnitude)
    } else {
        ('1', magnitude)
    };
    SyntaxValue::Text(format!("i{tag}{bits:032x}").into())
}

/// Encode an `f64` with sign into a lexicographically sortable key.
fn encode_float_order(val: f64, neg: Flag) -> Result<SyntaxValue, ExFactMiss> {
    if val.is_nan() {
        return Err(ExFactMiss::Inapplicable);
    }
    let signed = if neg == Flag::Raised { -val } else { val };
    let bits = signed.to_bits();
    let ordered = if (bits & (1_u64 << 63_u32)) != 0_u64 {
        !bits
    } else {
        bits ^ (1_u64 << 63_u32)
    };
    Ok(SyntaxValue::Text(format!("f{ordered:016x}").into()))
}

/// Compute `SyntaxProperty::NumericOrder` on integers, floats, and unary signed expressions.
fn numeric_order(
    mut node: TsNode<'_>,
    source: ExSourceText<'_>,
    tables: &ExGrammarTables,
) -> Result<SyntaxValue, ExFactMiss> {
    let mut neg = Flag::Lowered;
    let op_id = tables.ts_field_id_for(Field::Operator);
    let operand_id = tables.ts_field_id_for(Field::Operand);
    loop {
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
                if let Some(child) = node.child_by_field_id(operand_id) {
                    node = child;
                } else {
                    return Err(ExFactMiss::Inapplicable);
                }
            }
            "integer" => {
                let (_, val) = parse_elixir_int(schemas::node_text(node, source))?;
                return Ok(encode_int_order(val, neg));
            }
            "float" => {
                let clean: String = schemas::node_text(node, source)
                    .chars()
                    .filter(|ch| *ch != '_')
                    .collect();
                let Ok(parsed) = clean.parse::<f64>() else {
                    return Err(ExFactMiss::Inapplicable);
                };
                return encode_float_order(parsed, neg);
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

/// Check whether an Elixir expression subtree is syntactically side-effect-free.
fn is_pure_node(node: TsNode<'_>, source: ExSourceText<'_>, tables: &ExGrammarTables) -> Flag {
    match node.kind() {
        "integer" | "float" | "char" | "boolean" | "nil" | "atom" | "alias" | "identifier"
        | "keyword" | "quoted_content" | "escape_sequence" | "sigil_name" | "sigil_modifiers"
        | "operator_identifier" => Flag::Raised,
        "string" | "charlist" | "quoted_atom" | "quoted_keyword" | "sigil" | "list" | "tuple"
        | "map" | "map_content" | "keywords" | "pair" | "bitstring" | "struct" | "block"
        | "interpolation" => {
            let mut cursor = node.walk();
            if cursor.goto_first_child() {
                loop {
                    let child = cursor.node();
                    if tables.is_ast(child.kind_id()) == Flag::Raised
                        && is_pure_node(child, source, tables) == Flag::Lowered
                    {
                        return Flag::Lowered;
                    }
                    if !cursor.goto_next_sibling() {
                        break;
                    }
                }
            }
            Flag::Raised
        }
        "unary_operator" => {
            let op_id = tables.ts_field_id_for(Field::Operator);
            let operand_id = tables.ts_field_id_for(Field::Operand);
            let Some(op_node) = node.child_by_field_id(op_id) else {
                return Flag::Lowered;
            };
            let op = schemas::node_text(op_node, source);
            if !matches!(op, "!" | "not" | "+" | "-" | "~~~" | "^" | "@") {
                return Flag::Lowered;
            }
            if let Some(operand) = node.child_by_field_id(operand_id) {
                is_pure_node(operand, source, tables)
            } else {
                Flag::Lowered
            }
        }
        "binary_operator" => {
            let op_id = tables.ts_field_id_for(Field::Operator);
            let left_id = tables.ts_field_id_for(Field::Left);
            let right_id = tables.ts_field_id_for(Field::Right);
            let Some(op_node) = node.child_by_field_id(op_id) else {
                return Flag::Lowered;
            };
            let op = schemas::node_text(op_node, source);
            if matches!(op, "=" | "<-" | "|>" | "when") {
                return Flag::Lowered;
            }
            match (
                node.child_by_field_id(left_id),
                node.child_by_field_id(right_id),
            ) {
                (Some(left), Some(right)) => {
                    if is_pure_node(left, source, tables) == Flag::Raised
                        && is_pure_node(right, source, tables) == Flag::Raised
                    {
                        Flag::Raised
                    } else {
                        Flag::Lowered
                    }
                }
                _ => Flag::Lowered,
            }
        }
        _ => Flag::Lowered,
    }
}

/// Syntactic expression purity in Elixir (`1` for pure side-effect-free expressions, `0` otherwise).
fn expression_pure(
    node: TsNode<'_>,
    source: ExSourceText<'_>,
    tables: &ExGrammarTables,
) -> Result<SyntaxValue, ExFactMiss> {
    if tables.is_ast(node.kind_id()) == Flag::Lowered {
        return Err(ExFactMiss::Inapplicable);
    }
    let val = i64::from(is_pure_node(node, source, tables) == Flag::Raised);
    Ok(SyntaxValue::Number(val.into()))
}
