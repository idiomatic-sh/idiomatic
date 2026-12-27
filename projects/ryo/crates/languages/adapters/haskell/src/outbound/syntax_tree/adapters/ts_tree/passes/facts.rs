//! Node-local pure Haskell language facts (names, numbers, strings, purity, and expression keys).

use super::super::constants::{BIN_LOWER, BIN_UPPER, HEX_LOWER, HEX_UPPER, OCT_LOWER, OCT_UPPER};
use super::super::schemas;
use super::super::types::{FactMiss, GrammarTables, SourceText};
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

/// Immutable capability contract for the Haskell `tree-sitter-haskell` adapter.
pub(in super::super) fn capabilities() -> ProviderCapabilities {
    let supported_properties = SyntaxPropertyMask::ALL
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

/// Report whether `property` is supported by the Haskell `tree-sitter-haskell` adapter.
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

/// Resolve a node-local pure Haskell language fact directly from `TsNode`.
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
            Ok(numeric_fact(node, source, tables, property).unwrap_or(SyntaxValue::Absent))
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

/// Extract the leading pragma identifier (`LANGUAGE`, `OPTIONS_GHC`, `INLINE`, etc.) from `{-# ... #-}`.
fn pragma_head(raw: &str) -> &str {
    let inner = raw
        .strip_prefix("{-#")
        .unwrap_or(raw)
        .strip_suffix("#-}")
        .unwrap_or(raw)
        .trim_start();
    inner.split_whitespace().next().unwrap_or_default()
}

/// Static identifier name borrowed directly from Haskell source text.
pub(in super::super) fn static_name_str<'ast>(
    node: TsNode<'ast>,
    source: SourceText<'ast>,
    tables: &GrammarTables,
) -> Result<&'ast str, FactMiss> {
    let text = match node.kind() {
        "variable"
        | "constructor"
        | "operator"
        | "constructor_operator"
        | "module_id"
        | "module"
        | "name"
        | "label"
        | "implicit_variable"
        | "deriving_strategy"
        | "namespace" => schemas::node_text(node, source),
        "qualified" => {
            let id_field = schemas::ts_field_id_for(tables, Field::Id);
            let id_node = node
                .child_by_field_id(id_field)
                .ok_or(FactMiss::Inapplicable)?;
            schemas::node_text(id_node, source)
        }
        "function"
        | "bind"
        | "signature"
        | "data_type"
        | "newtype"
        | "type_synomym"
        | "type_synonym"
        | "class"
        | "instance"
        | "data_constructor"
        | "newtype_constructor"
        | "field" => {
            let name_field = schemas::ts_field_id_for(tables, Field::Name);
            let name_node = node
                .child_by_field_id(name_field)
                .ok_or(FactMiss::Inapplicable)?;
            schemas::node_text(name_node, source)
        }
        "import" | "header" | "module_export" => {
            let mod_field = schemas::ts_field_id_for(tables, Field::Module);
            let mod_node = node
                .child_by_field_id(mod_field)
                .ok_or(FactMiss::Inapplicable)?;
            schemas::node_text(mod_node, source)
        }
        "pragma" => pragma_head(schemas::node_text(node, source)),
        _ => return Err(FactMiss::Inapplicable),
    };
    if text.is_empty() {
        return Err(FactMiss::Inapplicable);
    }
    Ok(text)
}

/// Raw string or character literal slice borrowed directly from Haskell source text.
pub(in super::super) fn string_raw_str<'ast>(
    node: TsNode<'ast>,
    source: SourceText<'ast>,
) -> Result<&'ast str, FactMiss> {
    let inner = unwrap_literal(node);
    if !matches!(inner.kind(), "string" | "char") {
        return Err(FactMiss::Inapplicable);
    }
    Ok(schemas::node_text(inner, source))
}

/// Numeric digits slice borrowed directly from Haskell source text.
pub(in super::super) fn numeric_digits_str<'ast>(
    node: TsNode<'ast>,
    source: SourceText<'ast>,
) -> Result<&'ast str, FactMiss> {
    let inner = unwrap_literal(node);
    if !matches!(inner.kind(), "integer" | "float") {
        return Err(FactMiss::Inapplicable);
    }
    Ok(schemas::node_text(inner, source))
}

/// Static identifier name carried directly by a Haskell AST production.
fn static_name(
    node: TsNode<'_>,
    source: SourceText<'_>,
    tables: &GrammarTables,
) -> Result<SyntaxValue, FactMiss> {
    Ok(SyntaxValue::Text(
        static_name_str(node, source, tables)?.into(),
    ))
}

/// Decode a Haskell quoted string or character literal.
fn decode_haskell_quoted(raw: &str) -> String {
    let inner = raw
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .or_else(|| {
            let rest = raw.strip_prefix('\'')?;
            rest.strip_suffix('\'')
        })
        .unwrap_or(raw);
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
    out
}

/// Unwrap a `literal` wrapper node to its inner `integer`/`float`/`string`/`char` child.
fn unwrap_literal(node: TsNode<'_>) -> TsNode<'_> {
    if node.kind() == "literal"
        && let Some(inner) = node.named_child(0_u32)
    {
        return inner;
    }
    node
}

/// String and character literal facts for Haskell `string`, `char`, and `literal` nodes.
fn string_fact(
    node: TsNode<'_>,
    source: SourceText<'_>,
    property: SyntaxProperty,
) -> Result<SyntaxValue, FactMiss> {
    let inner = unwrap_literal(node);
    if !matches!(inner.kind(), "string" | "char") {
        return Err(FactMiss::Inapplicable);
    }
    let raw = schemas::node_text(inner, source);
    if property == SyntaxProperty::StringRaw {
        return Ok(SyntaxValue::Text(raw.into()));
    }
    if property == SyntaxProperty::StringEscaped {
        return Ok(SyntaxValue::Number(i64::from(raw.contains('\\')).into()));
    }
    if property == SyntaxProperty::StringDecoded {
        return Ok(SyntaxValue::Text(decode_haskell_quoted(raw).into()));
    }
    Err(FactMiss::Inapplicable)
}

/// Parse a Haskell integer literal (supporting `0x`, `0o`, `0b` and `_` numeric underscores).
fn parse_haskell_int(raw: &str) -> Result<(u32, u128), FactMiss> {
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
        return Err(FactMiss::Overflow);
    };
    Ok((radix, val))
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

/// Encode an integer magnitude with sign into a lexicographically sortable key.
fn encode_int_order(magnitude: u128, sign: NumSign) -> Result<SyntaxValue, FactMiss> {
    let (tag, bits) = if sign == NumSign::Negative && magnitude > 0_u128 {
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

/// Encode an `f64` with sign into a lexicographically sortable key.
fn encode_float_order(val: f64, sign: NumSign) -> Result<SyntaxValue, FactMiss> {
    if val.is_nan() {
        return Err(FactMiss::Inapplicable);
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
        return Err(FactMiss::Overflow);
    }
    Ok(SyntaxValue::Text(key.into()))
}

/// Compute `SyntaxProperty::NumericOrder` on integers, floats, and unary negations.
fn numeric_order(
    mut node: TsNode<'_>,
    source: SourceText<'_>,
    tables: &GrammarTables,
) -> Result<SyntaxValue, FactMiss> {
    let mut sign = NumSign::NonNegative;
    let expr_id = schemas::ts_field_id_for(tables, Field::Expression);
    let num_id = schemas::ts_field_id_for(tables, Field::Number);
    loop {
        match node.kind() {
            "negation" => {
                sign = sign.toggle();
                if let Some(child) = node
                    .child_by_field_id(num_id)
                    .or_else(|| node.child_by_field_id(expr_id))
                {
                    node = child;
                } else {
                    return Err(FactMiss::Inapplicable);
                }
            }
            "parens" => {
                if let Some(child) = node.child_by_field_id(expr_id) {
                    node = child;
                } else {
                    return Err(FactMiss::Inapplicable);
                }
            }
            "literal" => {
                if let Some(child) = node.named_child(0_u32) {
                    node = child;
                } else {
                    return Err(FactMiss::Inapplicable);
                }
            }
            "integer" => {
                let (_, val) = parse_haskell_int(schemas::node_text(node, source))?;
                return encode_int_order(val, sign);
            }
            "float" => {
                let clean: String = schemas::node_text(node, source)
                    .chars()
                    .filter(|ch| *ch != '_')
                    .collect();
                let Ok(parsed) = clean.parse::<f64>() else {
                    return Err(FactMiss::Inapplicable);
                };
                return encode_float_order(parsed, sign);
            }
            _ => return Err(FactMiss::Inapplicable),
        }
    }
}

/// Numeric literal facts for Haskell `integer`, `float`, `literal`, and `negation`.
fn numeric_fact(
    node: TsNode<'_>,
    source: SourceText<'_>,
    tables: &GrammarTables,
    property: SyntaxProperty,
) -> Result<SyntaxValue, FactMiss> {
    if property == SyntaxProperty::NumericOrder {
        return numeric_order(node, source, tables);
    }
    let inner = unwrap_literal(node);
    let kind = inner.kind();
    if !matches!(kind, "integer" | "float") {
        return Err(FactMiss::Inapplicable);
    }
    let raw = schemas::node_text(inner, source);
    if property == SyntaxProperty::NumericFloat {
        return Ok(SyntaxValue::Number(i64::from(kind == "float").into()));
    }
    if property == SyntaxProperty::NumericDigits {
        return Ok(SyntaxValue::Text(raw.into()));
    }
    if kind != "integer" {
        return Err(FactMiss::Inapplicable);
    }
    let (radix, val) = parse_haskell_int(raw)?;
    if property == SyntaxProperty::NumericRadix {
        return Ok(SyntaxValue::Number(i64::from(radix).into()));
    }
    if property == SyntaxProperty::NumericValue {
        let Ok(signed) = i64::try_from(val) else {
            return Err(FactMiss::Overflow);
        };
        return Ok(SyntaxValue::Number(signed.into()));
    }
    Err(FactMiss::Inapplicable)
}

/// Syntactic expression purity in Haskell (pure functional expressions evaluate without side effects).
fn expression_pure(node: TsNode<'_>, tables: &GrammarTables) -> Result<SyntaxValue, FactMiss> {
    if schemas::is_ast(tables, node.kind_id()) == Flag::Lowered {
        return Err(FactMiss::Inapplicable);
    }
    Ok(SyntaxValue::Number(1_i64.into()))
}
