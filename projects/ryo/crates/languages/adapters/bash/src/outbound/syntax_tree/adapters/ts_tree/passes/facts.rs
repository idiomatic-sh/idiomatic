//! Node-local pure Bash language facts (names, strings, numbers, purity, and expression keys).

use super::super::constants::{HEX_LOWER, HEX_UPPER};
use super::super::schemas;
use super::super::types::{FactMiss, GrammarTables, OperatorLookup, SourceText};
use super::expr_key;
use crate::domain::labels::types::Field;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::{Flag, SyntaxProperty};
use tree_sitter::Node as TsNode;

/// Resolve a node-local pure Bash language fact directly from `TsNode`.
pub(in super::super) fn node_fact(
    node: TsNode<'_>,
    source: SourceText<'_>,
    tables: &GrammarTables,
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
            Ok(numeric_fact(node, source, property).unwrap_or(SyntaxValue::Absent))
        }
        SyntaxProperty::ExpressionPure => {
            Ok(expression_pure(node, tables).unwrap_or(SyntaxValue::Absent))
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

/// Extract static command word from a `command_name` wrapper when it is a plain `word`.
fn command_name_word<'ast>(node: TsNode<'ast>, source: SourceText<'ast>) -> Result<&'ast str, FactMiss> {
    if node.named_child_count() != 1_usize {
        return Err(FactMiss::Inapplicable);
    }
    let inner = node.named_child(0_u32).ok_or(FactMiss::Inapplicable)?;
    if inner.kind() == "word" {
        Ok(schemas::node_text(inner, source))
    } else {
        Err(FactMiss::Inapplicable)
    }
}

/// Extract the primary variable identifier of an `${...}` `expansion` node.
fn expansion_var_name<'ast>(
    node: TsNode<'ast>,
    source: SourceText<'ast>,
    tables: &GrammarTables,
) -> Result<&'ast str, FactMiss> {
    let mut cursor = node.walk();
    if cursor.goto_first_child() {
        loop {
            let child = cursor.node();
            match child.kind() {
                "variable_name" | "special_variable_name" => {
                    return Ok(schemas::node_text(child, source));
                }
                "subscript" => {
                    let name_id = schemas::ts_field_id_for(tables, Field::Name);
                    if let Some(var) = child.child_by_field_id(name_id) {
                        return Ok(schemas::node_text(var, source));
                    }
                }
                _ => {}
            }
            if !cursor.goto_next_sibling() {
                break;
            }
        }
    }
    Err(FactMiss::Inapplicable)
}

/// Static identifier, keyword, or operator spelling carried directly by a Bash AST production.
fn static_name(
    node: TsNode<'_>,
    source: SourceText<'_>,
    tables: &GrammarTables,
) -> Result<SyntaxValue, FactMiss> {
    let text = match node.kind() {
        "variable_name"
        | "special_variable_name"
        | "word"
        | "test_operator"
        | "file_descriptor"
        | "heredoc_start"
        | "heredoc_end"
        | "regex"
        | "extglob_pattern"
        | "number" => schemas::node_text(node, source),
        "command_name" => command_name_word(node, source)?,
        "command" => {
            let name_id = schemas::ts_field_id_for(tables, Field::Name);
            let cmd_name = node.child_by_field_id(name_id).ok_or(FactMiss::Inapplicable)?;
            command_name_word(cmd_name, source)?
        }
        "function_definition" | "subscript" => {
            let name_id = schemas::ts_field_id_for(tables, Field::Name);
            let target = node.child_by_field_id(name_id).ok_or(FactMiss::Inapplicable)?;
            schemas::node_text(target, source)
        }
        "variable_assignment" => {
            let name_id = schemas::ts_field_id_for(tables, Field::Name);
            let target = node.child_by_field_id(name_id).ok_or(FactMiss::Inapplicable)?;
            if target.kind() == "subscript" {
                let inner = target.child_by_field_id(name_id).ok_or(FactMiss::Inapplicable)?;
                schemas::node_text(inner, source)
            } else {
                schemas::node_text(target, source)
            }
        }
        "for_statement" => {
            let var_id = schemas::ts_field_id_for(tables, Field::Variable);
            let var = node.child_by_field_id(var_id).ok_or(FactMiss::Inapplicable)?;
            schemas::node_text(var, source)
        }
        "simple_expansion" => {
            let inner = node.named_child(0_u32).ok_or(FactMiss::Inapplicable)?;
            schemas::node_text(inner, source)
        }
        "expansion" => expansion_var_name(node, source, tables)?,
        "binary_expression"
        | "unary_expression"
        | "postfix_expression"
        | "list"
        | "pipeline"
        | "file_redirect"
        | "heredoc_redirect"
        | "herestring_redirect"
        | "declaration_command"
        | "unset_command"
        | "while_statement"
        | "test_command"
        | "command_substitution"
        | "arithmetic_expansion" => match schemas::operator_child(node, tables) {
            OperatorLookup::Found(op_node, _) => schemas::node_text(op_node, source),
            OperatorLookup::Absent => return Err(FactMiss::Inapplicable),
        },
        _ => return Err(FactMiss::Inapplicable),
    };
    if text.is_empty() {
        return Err(FactMiss::Inapplicable);
    }
    Ok(SyntaxValue::Text(text.into()))
}

/// Decode Bash double-quoted inner text (`\"`, `\\`, `\$`, `` \` ``, `\<newline>`).
fn unescape_double_quoted(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('"') => out.push('"'),
                Some('\\') | None => out.push('\\'),
                Some('$') => out.push('$'),
                Some('`') => out.push('`'),
                Some('\n') => {}
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
            }
        } else {
            out.push(ch);
        }
    }
    out
}

/// Decode ANSI-C `$'...'` string escapes.
fn decode_ansi_c(raw: &str) -> String {
    let inner = raw
        .strip_prefix("$'")
        .and_then(|rest| rest.strip_suffix('\''))
        .unwrap_or(raw);
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('a') => out.push('\u{0007}'),
                Some('b') => out.push('\u{0008}'),
                Some('e' | 'E') => out.push('\u{001B}'),
                Some('f') => out.push('\u{000C}'),
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('t') => out.push('\t'),
                Some('v') => out.push('\u{000B}'),
                Some('\\') | None => out.push('\\'),
                Some('\'') => out.push('\''),
                Some('"') => out.push('"'),
                Some('?') => out.push('?'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
            }
        } else {
            out.push(ch);
        }
    }
    out
}

/// Decode an unquoted Bash `word` by stripping backslash escapes.
fn decode_word(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('\n') => {}
                Some(other) => out.push(other),
                None => out.push('\\'),
            }
        } else {
            out.push(ch);
        }
    }
    out
}

/// String and word literal facts for Bash string/word productions.
fn string_fact(
    node: TsNode<'_>,
    source: SourceText<'_>,
    property: SyntaxProperty,
) -> Result<SyntaxValue, FactMiss> {
    let kind = node.kind();
    if !matches!(
        kind,
        "raw_string" | "ansi_c_string" | "string" | "string_content" | "word"
    ) {
        return Err(FactMiss::Inapplicable);
    }
    let raw = schemas::node_text(node, source);
    if property == SyntaxProperty::StringRaw {
        return Ok(SyntaxValue::Text(raw.into()));
    }
    if property == SyntaxProperty::StringEscaped {
        let has_escape = match kind {
            "ansi_c_string" | "string_content" | "word" => {
                if raw.contains('\\') {
                    Flag::Raised
                } else {
                    Flag::Lowered
                }
            }
            "string" => {
                let mut found = Flag::Lowered;
                let mut cursor = node.walk();
                if cursor.goto_first_child() {
                    loop {
                        let child = cursor.node();
                        if child.kind() == "string_content"
                            && schemas::node_text(child, source).contains('\\')
                        {
                            found = Flag::Raised;
                            break;
                        }
                        if !cursor.goto_next_sibling() {
                            break;
                        }
                    }
                }
                found
            }
            _ => Flag::Lowered,
        };
        let num = match has_escape {
            Flag::Raised => 1_i64,
            Flag::Lowered => 0_i64,
        };
        return Ok(SyntaxValue::Number(num.into()));
    }
    if property == SyntaxProperty::StringDecoded {
        let decoded = match kind {
            "raw_string" => raw
                .strip_prefix('\'')
                .and_then(|rest| rest.strip_suffix('\''))
                .unwrap_or(raw)
                .to_owned(),
            "ansi_c_string" => decode_ansi_c(raw),
            "string_content" => unescape_double_quoted(raw),
            "word" => decode_word(raw),
            "string" => decode_double_quoted_node(node, source)?,
            _ => return Err(FactMiss::Inapplicable),
        };
        return Ok(SyntaxValue::Text(decoded.into()));
    }
    Err(FactMiss::Inapplicable)
}

/// Decode a static double-quoted `"..."` string node containing only `string_content` children.
fn decode_double_quoted_node(node: TsNode<'_>, source: SourceText<'_>) -> Result<String, FactMiss> {
    let mut combined = String::new();
    let mut cursor = node.walk();
    if !cursor.goto_first_child() {
        return Ok(combined);
    }
    loop {
        let child = cursor.node();
        if child.is_named() {
            if child.kind() != "string_content" {
                return Err(FactMiss::Inapplicable);
            }
            combined.push_str(&unescape_double_quoted(schemas::node_text(child, source)));
        }
        if !cursor.goto_next_sibling() {
            break;
        }
    }
    Ok(combined)
}

/// Parse a Bash integer literal (optional leading `-`, decimal, `0x`/`0X` hex, octal, or `base#digits`).
fn parse_bash_int(raw: &str) -> Result<(Flag, u32, u128), FactMiss> {
    let (neg, unsigned) = if let Some(rest) = raw.strip_prefix('-') {
        (Flag::Raised, rest)
    } else {
        (Flag::Lowered, raw)
    };
    if let Some((base_str, digits)) = unsigned.split_once('#') {
        let Ok(radix) = base_str.parse::<u32>() else {
            return Err(FactMiss::Inapplicable);
        };
        if !(2_u32..=36_u32).contains(&radix) {
            return Err(FactMiss::Inapplicable);
        }
        let Ok(val) = u128::from_str_radix(digits, radix) else {
            return Err(FactMiss::Overflow);
        };
        return Ok((neg, radix, val));
    }
    let (radix, body) = if let Some(rest) = unsigned
        .strip_prefix(HEX_LOWER)
        .or_else(|| unsigned.strip_prefix(HEX_UPPER))
    {
        (16_u32, rest)
    } else if unsigned.len() > 1_usize
        && unsigned.starts_with('0')
        && unsigned.bytes().all(|byte| byte.is_ascii_digit())
    {
        (8_u32, unsigned)
    } else {
        (10_u32, unsigned)
    };
    let Ok(val) = u128::from_str_radix(body, radix) else {
        return Err(FactMiss::Inapplicable);
    };
    Ok((neg, radix, val))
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

/// Compute `SyntaxProperty::NumericOrder` on Bash numbers and unary signed expressions.
fn numeric_order(mut node: TsNode<'_>, source: SourceText<'_>) -> Result<SyntaxValue, FactMiss> {
    let mut neg = Flag::Lowered;
    loop {
        match node.kind() {
            "unary_expression" => {
                let op_text = node
                    .child_by_field_name("operator")
                    .map(|op| schemas::node_text(op, source));
                if op_text == Some("-") {
                    neg = if neg == Flag::Raised {
                        Flag::Lowered
                    } else {
                        Flag::Raised
                    };
                } else if op_text != Some("+") {
                    return Err(FactMiss::Inapplicable);
                } else {
                    // Leading unary `+` leaves sign unchanged.
                }
                if let Some(inner) = node.named_child(0_u32) {
                    node = inner;
                } else {
                    return Err(FactMiss::Inapplicable);
                }
            }
            "parenthesized_expression" => {
                if let Some(inner) = node.named_child(0_u32) {
                    node = inner;
                } else {
                    return Err(FactMiss::Inapplicable);
                }
            }
            "number" => {
                if node.named_child_count() > 0_usize {
                    return Err(FactMiss::Inapplicable);
                }
                let (lit_neg, _, val) = parse_bash_int(schemas::node_text(node, source))?;
                let combined_neg = if neg == lit_neg {
                    Flag::Lowered
                } else {
                    Flag::Raised
                };
                return Ok(encode_int_order(val, combined_neg));
            }
            _ => return Err(FactMiss::Inapplicable),
        }
    }
}

/// Numeric literal facts for Bash `number` nodes.
fn numeric_fact(
    node: TsNode<'_>,
    source: SourceText<'_>,
    property: SyntaxProperty,
) -> Result<SyntaxValue, FactMiss> {
    if property == SyntaxProperty::NumericOrder {
        return numeric_order(node, source);
    }
    if node.kind() != "number" || node.named_child_count() > 0_usize {
        return Err(FactMiss::Inapplicable);
    }
    let raw = schemas::node_text(node, source);
    let is_float = raw.contains('.');
    if property == SyntaxProperty::NumericFloat {
        return Ok(SyntaxValue::Number(i64::from(is_float).into()));
    }
    if property == SyntaxProperty::NumericDigits {
        return Ok(SyntaxValue::Text(raw.into()));
    }
    if is_float {
        return Err(FactMiss::Inapplicable);
    }
    let (neg, radix, val) = parse_bash_int(raw)?;
    if property == SyntaxProperty::NumericRadix {
        return Ok(SyntaxValue::Number(i64::from(radix).into()));
    }
    if property == SyntaxProperty::NumericValue {
        let Ok(pos) = i64::try_from(val) else {
            return Err(FactMiss::Overflow);
        };
        let signed = if neg == Flag::Raised {
            let Some(negated) = pos.checked_neg() else {
                return Err(FactMiss::Overflow);
            };
            negated
        } else {
            pos
        };
        return Ok(SyntaxValue::Number(signed.into()));
    }
    Err(FactMiss::Inapplicable)
}

/// Syntactic side-effect-freeness of a Bash expression node.
fn expression_pure(node: TsNode<'_>, tables: &GrammarTables) -> Result<SyntaxValue, FactMiss> {
    if schemas::is_ast(tables, node.kind_id()) == Flag::Lowered {
        return Err(FactMiss::Inapplicable);
    }
    let pure = subtree_is_pure(node, tables);
    let num = match pure {
        Flag::Raised => 1_i64,
        Flag::Lowered => 0_i64,
    };
    Ok(SyntaxValue::Number(num.into()))
}

/// Recursively test whether `node` performs no command execution or state mutation.
fn subtree_is_pure(node: TsNode<'_>, tables: &GrammarTables) -> Flag {
    match node.kind() {
        "word"
        | "raw_string"
        | "ansi_c_string"
        | "string_content"
        | "variable_name"
        | "special_variable_name"
        | "test_operator"
        | "regex"
        | "extglob_pattern"
        | "simple_expansion" => Flag::Raised,
        "number" | "string" | "concatenation" | "parenthesized_expression" | "subscript"
        | "ternary_expression" => children_are_pure(node, tables),
        "expansion" => {
            if let Some(op_node) =
                node.child_by_field_id(schemas::ts_field_id_for(tables, Field::Operator))
                && matches!(op_node.kind(), "=" | ":=")
            {
                return Flag::Lowered;
            }
            children_are_pure(node, tables)
        }
        "binary_expression" => {
            if let Some(op_node) =
                node.child_by_field_id(schemas::ts_field_id_for(tables, Field::Operator))
                && matches!(
                    op_node.kind(),
                    "=" | "+=" | "-=" | "*=" | "/=" | "%=" | "<<=" | ">>=" | "&=" | "|=" | "^=" | "**="
                )
            {
                return Flag::Lowered;
            }
            children_are_pure(node, tables)
        }
        "unary_expression" => {
            if let Some(op_node) =
                node.child_by_field_id(schemas::ts_field_id_for(tables, Field::Operator))
                && matches!(op_node.kind(), "++" | "--")
            {
                return Flag::Lowered;
            }
            children_are_pure(node, tables)
        }
        _ => Flag::Lowered,
    }
}

/// Check that every AST child of `node` is syntactically pure.
fn children_are_pure(node: TsNode<'_>, tables: &GrammarTables) -> Flag {
    let mut cursor = node.walk();
    if cursor.goto_first_child() {
        loop {
            let child = cursor.node();
            if schemas::is_ast(tables, child.kind_id()) == Flag::Raised
                && subtree_is_pure(child, tables) == Flag::Lowered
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
