//! Node-local pure Bash language facts (names, strings, numbers, purity, and expression keys).

use super::super::constants::{HEX_LOWER, HEX_UPPER};
use super::super::schemas;
use super::super::types::{FactMiss, GrammarTables, OperatorLookup, SourceText};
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
use tree_sitter::Node as TsNode;

/// Immutable capability contract for the Bash `tree-sitter-bash` adapter.
pub(in super::super) fn capabilities() -> ProviderCapabilities {
    let supported_properties = SyntaxPropertyMask::ALL
        .without(SyntaxProperty::QualifiedName)
        .without(SyntaxProperty::NumericSuffix)
        .without(SyntaxProperty::NumericExact)
        .without(SyntaxProperty::RangeStart)
        .without(SyntaxProperty::RangeEnd)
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
    for field in [
        Field::Argument,
        Field::Condition,
        Field::Destination,
        Field::Initializer,
        Field::Redirect,
        Field::Right,
        Field::Update,
        Field::Value,
    ] {
        multi_valued_fields.insert(FieldCode::from(field));
    }
    ProviderCapabilities {
        supported_properties,
        token_properties: supported_properties,
        static_name_raw_bytes: RawNameNormalization::VerbatimOrBackslashEscaped,
        string_decoded_source: StringDecodedSource::LocalSpan,
        multi_valued_fields,
    }
}

/// Report whether `property` is supported by the Bash `tree-sitter-bash` adapter.
pub(in super::super) const fn is_supported_property(property: SyntaxProperty) -> Flag {
    if matches!(
        property,
        SyntaxProperty::QualifiedName
            | SyntaxProperty::NumericSuffix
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

/// Extract static command word from a `command_name` wrapper when it is a plain `word`.
fn command_name_word<'ast>(
    node: TsNode<'ast>,
    source: SourceText<'ast>,
) -> Result<&'ast str, FactMiss> {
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

/// Static identifier, keyword, or operator spelling borrowed directly from source text.
pub(in super::super) fn static_name_str<'ast>(
    node: TsNode<'ast>,
    source: SourceText<'ast>,
    tables: &GrammarTables,
) -> Result<&'ast str, FactMiss> {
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
            let cmd_name = node
                .child_by_field_id(name_id)
                .ok_or(FactMiss::Inapplicable)?;
            command_name_word(cmd_name, source)?
        }
        "function_definition" | "subscript" => {
            let name_id = schemas::ts_field_id_for(tables, Field::Name);
            let target = node
                .child_by_field_id(name_id)
                .ok_or(FactMiss::Inapplicable)?;
            schemas::node_text(target, source)
        }
        "variable_assignment" => {
            let name_id = schemas::ts_field_id_for(tables, Field::Name);
            let target = node
                .child_by_field_id(name_id)
                .ok_or(FactMiss::Inapplicable)?;
            if target.kind() == "subscript" {
                let inner = target
                    .child_by_field_id(name_id)
                    .ok_or(FactMiss::Inapplicable)?;
                schemas::node_text(inner, source)
            } else {
                schemas::node_text(target, source)
            }
        }
        "for_statement" => {
            let var_id = schemas::ts_field_id_for(tables, Field::Variable);
            let var = node
                .child_by_field_id(var_id)
                .ok_or(FactMiss::Inapplicable)?;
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
    Ok(text)
}

/// Raw string or word literal slice borrowed directly from source text.
pub(in super::super) fn string_raw_str<'ast>(
    node: TsNode<'ast>,
    source: SourceText<'ast>,
) -> Result<&'ast str, FactMiss> {
    if !matches!(
        node.kind(),
        "raw_string" | "ansi_c_string" | "string" | "string_content" | "word"
    ) {
        return Err(FactMiss::Inapplicable);
    }
    Ok(schemas::node_text(node, source))
}

/// Numeric digits slice borrowed directly from source text.
pub(in super::super) fn numeric_digits_str<'ast>(
    node: TsNode<'ast>,
    source: SourceText<'ast>,
) -> Result<&'ast str, FactMiss> {
    if node.kind() != "number" || node.named_child_count() > 0_usize {
        return Err(FactMiss::Inapplicable);
    }
    Ok(schemas::node_text(node, source))
}

/// Static identifier, keyword, or operator spelling carried directly by a Bash AST production.
fn static_name(
    node: TsNode<'_>,
    source: SourceText<'_>,
    tables: &GrammarTables,
) -> Result<SyntaxValue, FactMiss> {
    Ok(SyntaxValue::Text(
        static_name_str(node, source, tables)?.into(),
    ))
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
                            && contains_backslash(schemas::node_text(child, source))
                                == BackslashPresence::Present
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

/// Whether a string content slice contains an escape backslash.
#[derive(Clone, Copy, PartialEq, Eq)]
enum BackslashPresence {
    /// Contains at least one `\` byte.
    Present,
    /// Contains no `\` byte.
    Absent,
}

/// Check whether `text` contains a backslash byte.
fn contains_backslash(text: &str) -> BackslashPresence {
    if text.as_bytes().contains(&b'\\') {
        BackslashPresence::Present
    } else {
        BackslashPresence::Absent
    }
}

/// Sign of a parsed Bash integer literal or signed unary expression.
#[derive(Clone, Copy, PartialEq, Eq)]
enum IntSign {
    /// Non-negative (`>= 0`).
    NonNegative,
    /// Negative (`< 0`).
    Negative,
}

impl IntSign {
    /// Flip `NonNegative <-> Negative`.
    const fn toggle(self) -> Self {
        match self {
            Self::NonNegative => Self::Negative,
            Self::Negative => Self::NonNegative,
        }
    }
}

/// Parse a Bash integer literal (optional leading `-`, decimal, `0x`/`0X` hex, octal, or `base#digits`).
fn parse_bash_int(raw: &str) -> Result<(IntSign, u32, u128), FactMiss> {
    let (sign, unsigned) = if let Some(rest) = raw.strip_prefix('-') {
        (IntSign::Negative, rest)
    } else {
        (IntSign::NonNegative, raw)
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
        return Ok((sign, radix, val));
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
    Ok((sign, radix, val))
}

/// Encode an integer magnitude with sign into a lexicographically sortable key.
fn encode_int_order(magnitude: u128, sign: IntSign) -> Result<SyntaxValue, FactMiss> {
    let (tag, bits) = if sign == IntSign::Negative && magnitude > 0_u128 {
        ('0', !magnitude)
    } else {
        ('1', magnitude)
    };
    let mut key = String::with_capacity(34_usize);
    if write!(key, "i{tag}{bits:032x}").is_err() {
        return Err(FactMiss::Overflow);
    }
    Ok(SyntaxValue::Text(key.into()))
}

/// Compute `SyntaxProperty::NumericOrder` on Bash numbers and unary signed expressions.
fn numeric_order(mut node: TsNode<'_>, source: SourceText<'_>) -> Result<SyntaxValue, FactMiss> {
    let mut sign = IntSign::NonNegative;
    loop {
        match node.kind() {
            "unary_expression" => {
                let op_text = node
                    .child_by_field_name("operator")
                    .map(|op| schemas::node_text(op, source));
                if op_text == Some("-") {
                    sign = sign.toggle();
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
                let (lit_sign, _, val) = parse_bash_int(schemas::node_text(node, source))?;
                let combined_sign = if sign == lit_sign {
                    IntSign::NonNegative
                } else {
                    IntSign::Negative
                };
                return encode_int_order(val, combined_sign);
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
    let (sign, radix, val) = parse_bash_int(raw)?;
    if property == SyntaxProperty::NumericRadix {
        return Ok(SyntaxValue::Number(i64::from(radix).into()));
    }
    if property == SyntaxProperty::NumericValue {
        let Ok(pos) = i64::try_from(val) else {
            return Err(FactMiss::Overflow);
        };
        let signed = if sign == IntSign::Negative {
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

/// Iteratively test whether `root` performs no command execution or state mutation.
fn subtree_is_pure(root: TsNode<'_>, tables: &GrammarTables) -> Flag {
    let op_id = schemas::ts_field_id_for(tables, Field::Operator);
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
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
            | "simple_expansion" => {}
            "number"
            | "string"
            | "concatenation"
            | "parenthesized_expression"
            | "subscript"
            | "ternary_expression" => push_pure_children(node, tables, &mut stack),
            "expansion" => {
                if let Some(op_node) = node.child_by_field_id(op_id)
                    && matches!(op_node.kind(), "=" | ":=")
                {
                    return Flag::Lowered;
                }
                push_pure_children(node, tables, &mut stack);
            }
            "binary_expression" => {
                if let Some(op_node) = node.child_by_field_id(op_id)
                    && matches!(
                        op_node.kind(),
                        "=" | "+="
                            | "-="
                            | "*="
                            | "/="
                            | "%="
                            | "<<="
                            | ">>="
                            | "&="
                            | "|="
                            | "^="
                            | "**="
                    )
                {
                    return Flag::Lowered;
                }
                push_pure_children(node, tables, &mut stack);
            }
            "unary_expression" => {
                if let Some(op_node) = node.child_by_field_id(op_id)
                    && matches!(op_node.kind(), "++" | "--")
                {
                    return Flag::Lowered;
                }
                push_pure_children(node, tables, &mut stack);
            }
            _ => return Flag::Lowered,
        }
    }
    Flag::Raised
}

/// Push every AST child of `node` onto `stack` in reverse grammar order.
fn push_pure_children<'ast>(
    node: TsNode<'ast>,
    tables: &GrammarTables,
    stack: &mut Vec<TsNode<'ast>>,
) {
    let base = stack.len();
    let mut cursor = node.walk();
    if cursor.goto_first_child() {
        loop {
            let child = cursor.node();
            if schemas::is_ast(tables, child.kind_id()) == Flag::Raised {
                stack.push(child);
            }
            if !cursor.goto_next_sibling() {
                break;
            }
        }
    }
    if let Some(pushed) = stack.get_mut(base..) {
        pushed.reverse();
    }
}
