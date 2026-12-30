//! Node-local pure Bash language facts (names, strings, numbers, purity, and expression keys).

use super::super::constants::{
    self, EMPTY_TEXT, HEX_LOWER, HEX_UPPER, OP_COLON_EQ_STR, OP_EQ_STR, OP_MINUS_MINUS_STR,
    OP_MINUS_STR, OP_PLUS_PLUS_STR, OP_PLUS_STR,
};
use super::super::schemas;
use super::super::types::{
    BashNode, BashTextSlice, FactMiss, FlatBashNode, FlatToken, IntMagnitude, OperatorLookup,
    OptionalIdx, OwnedText, Radix, SourceText,
};
use super::expr_key;
use super::string_decode;
use crate::domain::labels::types::Field;
use crate::domain::nodes::types::Node;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{IntOrderInput, OrderSign, SyntaxValue};
use ryo_language::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers,
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxPropertyMask,
};
use ryo_language::{FieldCode, Flag, SyntaxProperty};

/// Unsupported syntax properties omitted from the Bash adapter capability mask.
const UNSUPPORTED_PROPERTIES: [SyntaxProperty; 20] = [
    SyntaxProperty::QualifiedName,
    SyntaxProperty::NumericSuffix,
    SyntaxProperty::NumericExact,
    SyntaxProperty::RangeStart,
    SyntaxProperty::RangeEnd,
    SyntaxProperty::DecorationTarget,
    SyntaxProperty::DecorationArguments,
    SyntaxProperty::DecorationItem,
    SyntaxProperty::BindingTarget,
    SyntaxProperty::ConstantKey,
    SyntaxProperty::FlowReachable,
    SyntaxProperty::FlowImplicitReturn,
    SyntaxProperty::FlowPath,
    SyntaxProperty::PatternStatus,
    SyntaxProperty::PatternFlags,
    SyntaxProperty::PatternCharacter,
    SyntaxProperty::PatternClass,
    SyntaxProperty::PatternReference,
    SyntaxProperty::PatternSequence,
    SyntaxProperty::PatternIssue,
];

/// Lexical properties supported on direct `SyntaxToken` queries (`token_fact`).
const TOKEN_PROPERTIES: [SyntaxProperty; 9] = [
    SyntaxProperty::StaticName,
    SyntaxProperty::StringDecoded,
    SyntaxProperty::StringRaw,
    SyntaxProperty::StringEscaped,
    SyntaxProperty::NumericValue,
    SyntaxProperty::NumericFloat,
    SyntaxProperty::NumericRadix,
    SyntaxProperty::NumericDigits,
    SyntaxProperty::NumericOrder,
];

/// Immutable capability contract for the pure-Rust Bash adapter.
pub(in super::super) fn capabilities() -> ProviderCapabilities {
    let mut supported_properties = SyntaxPropertyMask::ALL;
    for property in UNSUPPORTED_PROPERTIES {
        supported_properties -= property;
    }
    let token_properties: SyntaxPropertyMask = TOKEN_PROPERTIES.into_iter().collect();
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
        multi_valued_fields |= FieldCode::from(field);
    }
    ProviderCapabilities {
        supported_properties,
        token_properties,
        static_name_raw_bytes: RawNameNormalization::VerbatimOrBackslashEscaped,
        string_decoded_source: StringDecodedSource::LocalSpan,
        multi_valued_fields,
        escape_introducers: EscapeIntroducers::Backslash,
        binding_target_source: BindingTargetSource::Verbatim,
        scoped_directives: DirectiveSupport::Unsupported,
        binding_root_axis: BindingRootSupport::Unsupported,
    }
}

/// Report whether `property` is supported on direct token queries (`token_fact`).
pub(in super::super) fn is_supported_token_property(property: SyntaxProperty) -> Flag {
    if TOKEN_PROPERTIES.contains(&property) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Resolve a node-local pure Bash language fact directly from flat nodes.
pub(in super::super) fn node_fact(
    nodes: &[FlatBashNode],
    tokens: &[FlatToken],
    node: BashNode,
    source: SourceText<'_>,
    property: SyntaxProperty,
) -> Result<SyntaxValue, WalkError> {
    match property {
        SyntaxProperty::StaticName => Ok(match static_name_str(nodes, node, source) {
            Ok(text) => SyntaxValue::Text(text.0.into()),
            Err(FactMiss::Inapplicable | FactMiss::Overflow) => SyntaxValue::Absent,
        }),
        SyntaxProperty::StringDecoded
        | SyntaxProperty::StringRaw
        | SyntaxProperty::StringEscaped => {
            Ok(string_fact(nodes, node, source, property).unwrap_or(SyntaxValue::Absent))
        }
        SyntaxProperty::NumericOrder => {
            Ok(numeric_order(nodes, node, source).unwrap_or(SyntaxValue::Absent))
        }
        SyntaxProperty::NumericValue
        | SyntaxProperty::NumericFloat
        | SyntaxProperty::NumericRadix
        | SyntaxProperty::NumericDigits => {
            Ok(numeric_fact(nodes, node, source, property).unwrap_or(SyntaxValue::Absent))
        }
        SyntaxProperty::ExpressionPure => {
            let num = match subtree_is_pure(nodes, node, source) {
                Flag::Raised => 1_i64,
                Flag::Lowered => 0_i64,
            };
            Ok(SyntaxValue::Number(num.into()))
        }
        SyntaxProperty::ExpressionKey => Ok(
            expr_key::expression_key(nodes, tokens, node, source).unwrap_or(SyntaxValue::Absent)
        ),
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

/// Extract static command word from a `CommandName` wrapper when it is a plain `Word`.
fn command_name_word<'ast>(
    nodes: &[FlatBashNode],
    node: BashNode,
    source: SourceText<'ast>,
) -> Result<BashTextSlice<'ast>, FactMiss> {
    let OptionalIdx::At(inner_idx) = schemas::single_child(nodes, node) else {
        return Err(FactMiss::Inapplicable);
    };
    let inner = schemas::require_node(nodes, BashNode(inner_idx.0));
    if inner.kind == Node::Word {
        Ok(schemas::flat_text(inner, source))
    } else {
        Err(FactMiss::Inapplicable)
    }
}

/// Extract the primary variable identifier of an `${...}` `Expansion` node.
fn expansion_var_name<'ast>(
    nodes: &[FlatBashNode],
    node: BashNode,
    source: SourceText<'ast>,
) -> Result<BashTextSlice<'ast>, FactMiss> {
    let flat = schemas::require_node(nodes, node);
    let Some(mut child) = node.0.checked_add(1_u32) else {
        return Err(FactMiss::Inapplicable);
    };
    while child < flat.subtree_end.0 {
        let cflat = schemas::require_node(nodes, BashNode(child));
        if matches!(cflat.kind, Node::VariableName | Node::SpecialVariableName) {
            return Ok(schemas::flat_text(cflat, source));
        }
        if cflat.kind == Node::Subscript
            && let OptionalIdx::At(var_idx) =
                schemas::first_child_by_field(nodes, BashNode(child), Field::Name)
        {
            let vflat = schemas::require_node(nodes, BashNode(var_idx.0));
            return Ok(schemas::flat_text(vflat, source));
        }
        child = cflat.subtree_end.0;
    }
    Err(FactMiss::Inapplicable)
}

/// Static identifier, keyword, or operator spelling borrowed directly from source text.
pub(in super::super) fn static_name_str<'ast>(
    nodes: &[FlatBashNode],
    node: BashNode,
    source: SourceText<'ast>,
) -> Result<BashTextSlice<'ast>, FactMiss> {
    let flat = schemas::require_node(nodes, node);
    let text = if matches!(
        flat.kind,
        Node::VariableName
            | Node::SpecialVariableName
            | Node::Word
            | Node::TestOperator
            | Node::FileDescriptor
            | Node::HeredocStart
            | Node::HeredocEnd
            | Node::Regex
            | Node::ExtglobPattern
            | Node::Number
    ) {
        schemas::flat_text(flat, source)
    } else if flat.kind == Node::CommandName {
        command_name_word(nodes, node, source)?
    } else if flat.kind == Node::Command {
        let OptionalIdx::At(cmd_name) = schemas::first_child_by_field(nodes, node, Field::Name)
        else {
            return Err(FactMiss::Inapplicable);
        };
        command_name_word(nodes, BashNode(cmd_name.0), source)?
    } else if matches!(flat.kind, Node::FunctionDefinition | Node::Subscript) {
        let OptionalIdx::At(target) = schemas::first_child_by_field(nodes, node, Field::Name)
        else {
            return Err(FactMiss::Inapplicable);
        };
        schemas::flat_text(schemas::require_node(nodes, BashNode(target.0)), source)
    } else if flat.kind == Node::VariableAssignment {
        let OptionalIdx::At(target_idx) = schemas::first_child_by_field(nodes, node, Field::Name)
        else {
            return Err(FactMiss::Inapplicable);
        };
        let target = schemas::require_node(nodes, BashNode(target_idx.0));
        if target.kind == Node::Subscript {
            let OptionalIdx::At(inner) =
                schemas::first_child_by_field(nodes, BashNode(target_idx.0), Field::Name)
            else {
                return Err(FactMiss::Inapplicable);
            };
            schemas::flat_text(schemas::require_node(nodes, BashNode(inner.0)), source)
        } else {
            schemas::flat_text(target, source)
        }
    } else if flat.kind == Node::ForStatement {
        let OptionalIdx::At(var) = schemas::first_child_by_field(nodes, node, Field::Variable)
        else {
            return Err(FactMiss::Inapplicable);
        };
        schemas::flat_text(schemas::require_node(nodes, BashNode(var.0)), source)
    } else if flat.kind == Node::SimpleExpansion {
        let OptionalIdx::At(inner) = schemas::first_child(nodes, node) else {
            return Err(FactMiss::Inapplicable);
        };
        schemas::flat_text(schemas::require_node(nodes, BashNode(inner.0)), source)
    } else if flat.kind == Node::Expansion {
        expansion_var_name(nodes, node, source)?
    } else if matches!(
        flat.kind,
        Node::BinaryExpression
            | Node::UnaryExpression
            | Node::PostfixExpression
            | Node::List
            | Node::Pipeline
            | Node::FileRedirect
            | Node::HeredocRedirect
            | Node::HerestringRedirect
            | Node::DeclarationCommand
            | Node::UnsetCommand
            | Node::WhileStatement
            | Node::TestCommand
            | Node::CommandSubstitution
            | Node::ArithmeticExpansion
    ) {
        match schemas::operator_lookup(flat) {
            OperatorLookup::Found { start, end, .. } => schemas::span_text(start, end, source),
            OperatorLookup::Absent => return Err(FactMiss::Inapplicable),
        }
    } else {
        return Err(FactMiss::Inapplicable);
    };
    if text.0.is_empty() {
        return Err(FactMiss::Inapplicable);
    }
    Ok(text)
}

/// Raw string or word literal slice borrowed directly from source text.
pub(in super::super) fn string_raw_str<'ast>(
    nodes: &[FlatBashNode],
    node: BashNode,
    source: SourceText<'ast>,
) -> Result<BashTextSlice<'ast>, FactMiss> {
    let flat = schemas::require_node(nodes, node);
    if !matches!(
        flat.kind,
        Node::RawString | Node::AnsiCString | Node::String | Node::StringContent | Node::Word
    ) {
        return Err(FactMiss::Inapplicable);
    }
    Ok(schemas::flat_text(flat, source))
}

/// Numeric digits slice borrowed directly from source text.
pub(in super::super) fn numeric_digits_str<'ast>(
    nodes: &[FlatBashNode],
    node: BashNode,
    source: SourceText<'ast>,
) -> Result<BashTextSlice<'ast>, FactMiss> {
    let flat = schemas::require_node(nodes, node);
    let has_children = node
        .0
        .checked_add(1_u32)
        .is_some_and(|first| first < flat.subtree_end.0);
    if flat.kind != Node::Number || has_children {
        return Err(FactMiss::Inapplicable);
    }
    Ok(schemas::flat_text(flat, source))
}

/// Check whether a double-quoted `Node::String` contains a backslash in any `StringContent` child.
fn double_quoted_has_escape(
    nodes: &[FlatBashNode],
    node: BashNode,
    flat: FlatBashNode,
    source: SourceText<'_>,
) -> Flag {
    let Some(mut child) = node.0.checked_add(1_u32) else {
        return Flag::Lowered;
    };
    let mut byte_idx = 0_usize;
    while child < flat.subtree_end.0 {
        let cflat = schemas::require_node(nodes, BashNode(child));
        if cflat.kind == Node::StringContent {
            let bytes = schemas::flat_text(cflat, source).0.as_bytes();
            if let Some(&byte) = bytes.get(byte_idx) {
                if byte == b'\\' {
                    return Flag::Raised;
                }
                byte_idx = byte_idx.saturating_add(1_usize);
                continue;
            }
        }
        byte_idx = 0_usize;
        child = cflat.subtree_end.0;
    }
    Flag::Lowered
}

/// String and word literal facts for Bash string/word productions.
fn string_fact(
    nodes: &[FlatBashNode],
    node: BashNode,
    source: SourceText<'_>,
    property: SyntaxProperty,
) -> Result<SyntaxValue, FactMiss> {
    let flat = schemas::require_node(nodes, node);
    if !matches!(
        flat.kind,
        Node::RawString | Node::AnsiCString | Node::String | Node::StringContent | Node::Word
    ) {
        return Err(FactMiss::Inapplicable);
    }
    let raw = schemas::flat_text(flat, source);
    if property == SyntaxProperty::StringRaw {
        return Ok(SyntaxValue::Text(raw.0.into()));
    }
    if property == SyntaxProperty::StringEscaped {
        let has_escape = if matches!(
            flat.kind,
            Node::AnsiCString | Node::StringContent | Node::Word
        ) {
            if raw.0.contains('\\') {
                Flag::Raised
            } else {
                Flag::Lowered
            }
        } else if flat.kind == Node::String {
            double_quoted_has_escape(nodes, node, flat, source)
        } else {
            Flag::Lowered
        };
        let num = match has_escape {
            Flag::Raised => 1_i64,
            Flag::Lowered => 0_i64,
        };
        return Ok(SyntaxValue::Number(num.into()));
    }
    if property == SyntaxProperty::StringDecoded {
        let decoded = if flat.kind == Node::RawString {
            OwnedText(
                raw.0
                    .strip_prefix('\'')
                    .and_then(|rest| rest.strip_suffix('\''))
                    .unwrap_or(raw.0)
                    .to_owned(),
            )
        } else if flat.kind == Node::AnsiCString {
            string_decode::decode_ansi_c(raw)?
        } else if flat.kind == Node::StringContent {
            string_decode::unescape_double_quoted(raw)
        } else if flat.kind == Node::Word {
            string_decode::decode_word(raw)
        } else if flat.kind == Node::String {
            decode_double_quoted_node(nodes, node, flat, source)?
        } else {
            return Err(FactMiss::Inapplicable);
        };
        return Ok(SyntaxValue::Text(decoded.0.into()));
    }
    Err(FactMiss::Inapplicable)
}

/// Decode a static double-quoted `"..."` string node containing only `StringContent` children.
fn decode_double_quoted_node(
    nodes: &[FlatBashNode],
    node: BashNode,
    flat: FlatBashNode,
    source: SourceText<'_>,
) -> Result<OwnedText, FactMiss> {
    let cap = schemas::u32_to_usize(flat.end.0.saturating_sub(flat.start.0));
    let mut combined = OwnedText(String::with_capacity(cap));
    let Some(mut child) = node.0.checked_add(1_u32) else {
        return Ok(combined);
    };
    while child < flat.subtree_end.0 {
        let cflat = schemas::require_node(nodes, BashNode(child));
        if cflat.kind != Node::StringContent {
            return Err(FactMiss::Inapplicable);
        }
        string_decode::unescape_double_quoted_into(
            schemas::flat_text(cflat, source),
            &mut combined,
        );
        child = cflat.subtree_end.0;
    }
    Ok(combined)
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

/// Parsed Bash integer literal components.
struct ParsedBashInt {
    /// Leading sign.
    sign: IntSign,
    /// Numeric radix (`2..=36`).
    radix: Radix,
    /// Unsigned magnitude.
    value: IntMagnitude,
}

/// Parse a Bash integer literal (optional leading `-`, decimal, `0x`/`0X` hex, octal, or `base#digits`).
fn parse_bash_int(raw: BashTextSlice<'_>) -> Result<ParsedBashInt, FactMiss> {
    let (sign, unsigned) = if let Some(rest) = raw.0.strip_prefix('-') {
        (IntSign::Negative, rest)
    } else {
        (IntSign::NonNegative, raw.0)
    };
    if let Some((base_str, digits)) = unsigned.split_once('#') {
        let Ok(radix) = base_str.parse::<u32>() else {
            return Err(FactMiss::Inapplicable);
        };
        if !(2_u32..=36_u32).contains(&radix) {
            return Err(FactMiss::Inapplicable);
        }
        let Ok(value) = u128::from_str_radix(digits, radix) else {
            return Err(FactMiss::Overflow);
        };
        return Ok(ParsedBashInt {
            sign,
            radix: Radix(radix),
            value: IntMagnitude(value),
        });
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
    let Ok(value) = u128::from_str_radix(body, radix) else {
        return Err(FactMiss::Inapplicable);
    };
    Ok(ParsedBashInt {
        sign,
        radix: Radix(radix),
        value: IntMagnitude(value),
    })
}

/// Compute `SyntaxProperty::NumericOrder` on Bash numbers and unary signed expressions.
fn numeric_order(
    nodes: &[FlatBashNode],
    mut node: BashNode,
    source: SourceText<'_>,
) -> Result<SyntaxValue, FactMiss> {
    let mut sign = IntSign::NonNegative;
    let num_node = loop {
        let flat = schemas::require_node(nodes, node);
        if flat.kind == Node::UnaryExpression {
            let OperatorLookup::Found { start, end, .. } = schemas::operator_lookup(flat) else {
                return Err(FactMiss::Inapplicable);
            };
            let op_text = schemas::span_text(start, end, source).0;
            if op_text == OP_MINUS_STR {
                sign = sign.toggle();
            } else if op_text != OP_PLUS_STR {
                return Err(FactMiss::Inapplicable);
            } else {
                // Leading unary `+` leaves sign unchanged.
            }
            let OptionalIdx::At(inner) = schemas::first_child(nodes, node) else {
                return Err(FactMiss::Inapplicable);
            };
            node = BashNode(inner.0);
        } else if flat.kind == Node::ParenthesizedExpression {
            let OptionalIdx::At(inner) = schemas::first_child(nodes, node) else {
                return Err(FactMiss::Inapplicable);
            };
            node = BashNode(inner.0);
        } else if flat.kind == Node::Number {
            break node;
        } else {
            return Err(FactMiss::Inapplicable);
        }
    };
    let flat = schemas::require_node(nodes, num_node);
    let has_children = num_node
        .0
        .checked_add(1_u32)
        .is_some_and(|first| first < flat.subtree_end.0);
    if has_children {
        return Err(FactMiss::Inapplicable);
    }
    let parsed = parse_bash_int(schemas::flat_text(flat, source))?;
    let negative = if sign == parsed.sign {
        Flag::Lowered
    } else {
        Flag::Raised
    };
    Ok(SyntaxValue::from(IntOrderInput {
        sign: if negative == Flag::Raised {
            OrderSign::Negative
        } else {
            OrderSign::NonNegative
        },
        magnitude: parsed.value.0,
    }))
}

/// Numeric literal facts for Bash `number` nodes.
fn numeric_fact(
    nodes: &[FlatBashNode],
    node: BashNode,
    source: SourceText<'_>,
    property: SyntaxProperty,
) -> Result<SyntaxValue, FactMiss> {
    let flat = schemas::require_node(nodes, node);
    let has_children = node
        .0
        .checked_add(1_u32)
        .is_some_and(|first| first < flat.subtree_end.0);
    if flat.kind != Node::Number || has_children {
        return Err(FactMiss::Inapplicable);
    }
    let raw = schemas::flat_text(flat, source);
    let is_float = raw.0.contains('.');
    if property == SyntaxProperty::NumericFloat {
        return Ok(SyntaxValue::Number(i64::from(is_float).into()));
    }
    if property == SyntaxProperty::NumericDigits {
        return Ok(SyntaxValue::Text(raw.0.into()));
    }
    if is_float {
        return Err(FactMiss::Inapplicable);
    }
    let parsed = parse_bash_int(raw)?;
    if property == SyntaxProperty::NumericRadix {
        return Ok(SyntaxValue::Number(i64::from(parsed.radix.0).into()));
    }
    if property == SyntaxProperty::NumericValue {
        let Ok(pos) = i64::try_from(parsed.value.0) else {
            return Err(FactMiss::Overflow);
        };
        let signed = if parsed.sign == IntSign::Negative {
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

/// Linearly test whether `root`'s flat preorder subtree performs no command execution or mutation.
fn subtree_is_pure(nodes: &[FlatBashNode], root: BashNode, source: SourceText<'_>) -> Flag {
    let root_flat = schemas::require_node(nodes, root);
    let mut idx = root.0;
    while idx < root_flat.subtree_end.0 {
        let flat = schemas::require_node(nodes, BashNode(idx));
        if matches!(
            flat.kind,
            Node::Word
                | Node::RawString
                | Node::AnsiCString
                | Node::StringContent
                | Node::VariableName
                | Node::SpecialVariableName
                | Node::TestOperator
                | Node::Regex
                | Node::ExtglobPattern
                | Node::SimpleExpansion
        ) {
            idx = flat.subtree_end.0;
            continue;
        }
        if matches!(
            flat.kind,
            Node::Number
                | Node::String
                | Node::Concatenation
                | Node::ParenthesizedExpression
                | Node::Subscript
                | Node::TernaryExpression
        ) {
            idx = idx.saturating_add(1_u32);
            continue;
        }
        let op_text = match schemas::operator_lookup(flat) {
            OperatorLookup::Found { start, end, .. } => schemas::span_text(start, end, source).0,
            OperatorLookup::Absent => EMPTY_TEXT,
        };
        let mutates = if flat.kind == Node::Expansion {
            op_text == OP_EQ_STR || op_text == OP_COLON_EQ_STR
        } else if flat.kind == Node::BinaryExpression {
            constants::is_arith_assign_op(BashTextSlice(op_text)) == Flag::Raised
        } else if flat.kind == Node::UnaryExpression {
            op_text == OP_PLUS_PLUS_STR || op_text == OP_MINUS_MINUS_STR
        } else {
            true
        };
        if mutates {
            return Flag::Lowered;
        }
        idx = idx.saturating_add(1_u32);
    }
    Flag::Raised
}

/// Fast-path borrowed-slice outcome for zero-copy `with_fact_bytes` properties.
pub(in super::super) enum BorrowedFactLookup<'ast> {
    /// Zero-copy source slice for the requested property.
    Found(BashTextSlice<'ast>),
    /// Property is supported by the fast path and absent on this node.
    Absent,
    /// Delegate to general `fact()` or `ExpressionKey` scratch path.
    Delegate,
}

/// Dispatch zero-copy `StaticName`, `StringRaw`, and `NumericDigits` lookups for `with_fact_bytes`.
#[inline]
pub(in super::super) fn borrowed_fact_lookup<'ast>(
    nodes: &[FlatBashNode],
    node: BashNode,
    source: SourceText<'ast>,
    property: SyntaxProperty,
) -> BorrowedFactLookup<'ast> {
    let res = if property == SyntaxProperty::StaticName {
        static_name_str(nodes, node, source)
    } else if property == SyntaxProperty::StringRaw {
        string_raw_str(nodes, node, source)
    } else if property == SyntaxProperty::NumericDigits {
        numeric_digits_str(nodes, node, source)
    } else {
        return BorrowedFactLookup::Delegate;
    };
    match res {
        Ok(text) => BorrowedFactLookup::Found(text),
        Err(FactMiss::Inapplicable | FactMiss::Overflow) => BorrowedFactLookup::Absent,
    }
}
