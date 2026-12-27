//! Pure node-local and token-local SQL facts (`static_name`, `qualified_name`, literals, expression keys).

use super::super::constants::{
    BACKTICK_TEXT, DOLLAR_QUOTE_PREFIX, DOUBLE_QUOTE_TEXT, EMPTY_TEXT, ESCAPED_BACKTICK,
    ESCAPED_DOUBLE_QUOTE, ESCAPED_SINGLE_QUOTE, RAW_LOWER_PREFIX, RAW_UPPER_PREFIX,
    SINGLE_QUOTE_TEXT, SQL_DECIMAL_RADIX,
};
use super::super::types::{
    DecodedLookup, DecodedRange, FactMiss, NodeLink, ShapeBuffer, SqlDecodedText, SqlNode,
    SqlNodeRecord, SqlNumberForm, SqlSlice, SqlSource,
};
use crate::domain::fields::types::Role;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token as SqlToken;
use core::fmt::Write as _;
use ryo_language::walk::concepts::syntax_stream::schema::{ExpressionKey, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::schema::{NodeOperator, SyntaxToken};
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxPropertyMask,
};
use ryo_language::{ByteSpan, FieldCode, Flag, Offset, SyntaxProperty};

/// Report whether `property` is supported for lexical token facts in SQL.
#[inline]
pub(in super::super) const fn is_supported_token_property(property: SyntaxProperty) -> Flag {
    match property {
        SyntaxProperty::StaticName
        | SyntaxProperty::StringDecoded
        | SyntaxProperty::NumericValue
        | SyntaxProperty::NumericRadix
        | SyntaxProperty::NumericDigits
        | SyntaxProperty::NumericFloat
        | SyntaxProperty::NumericOrder => Flag::Raised,
        SyntaxProperty::QualifiedName
        | SyntaxProperty::StringRaw
        | SyntaxProperty::StringEscaped
        | SyntaxProperty::ExpressionKey
        | SyntaxProperty::ExpressionPure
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
        | SyntaxProperty::BindingWrites
        | SyntaxProperty::BindingDepth
        | SyntaxProperty::BindingValueReads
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
        | SyntaxProperty::PatternSequence
        | SyntaxProperty::PatternIssue
        | SyntaxProperty::PatternReference => Flag::Lowered,
    }
}

/// Immutable capability contract for the SQL `sqlparser` adapter.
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
        .without(SyntaxProperty::PatternSequence)
        .without(SyntaxProperty::PatternIssue)
        .without(SyntaxProperty::PatternReference);
    let token_properties = [
        SyntaxProperty::StaticName,
        SyntaxProperty::StringDecoded,
        SyntaxProperty::NumericValue,
        SyntaxProperty::NumericRadix,
        SyntaxProperty::NumericDigits,
        SyntaxProperty::NumericFloat,
        SyntaxProperty::NumericOrder,
    ]
    .into_iter()
    .collect();
    ProviderCapabilities {
        supported_properties,
        token_properties,
        static_name_raw_bytes: RawNameNormalization::Normalized,
        string_decoded_source: StringDecodedSource::LocalSpan,
        multi_valued_fields: MultiValuedFields::EMPTY.with(FieldCode::from(Role::Argument)),
    }
}

/// Zero-copy borrowed UTF-8 lookup for direct textual SQL facts stored in `decoded_text`.
#[inline]
pub(in super::super) fn borrowed_text_fact<'a>(
    node: SqlNode,
    nodes: &[SqlNodeRecord],
    decoded_text: SqlSlice<'a>,
    property: SyntaxProperty,
) -> DecodedLookup<'a> {
    let Some(record) = nodes.get(usize::try_from(node.0).unwrap_or(usize::MAX)) else {
        return DecodedLookup::Absent;
    };
    match property {
        SyntaxProperty::StaticName => decoded_slice(record.name, decoded_text),
        SyntaxProperty::QualifiedName => match decoded_slice(record.qualified, decoded_text) {
            DecodedLookup::Found(text) => DecodedLookup::Found(text),
            DecodedLookup::Absent
                if matches!(
                    record.kind,
                    Node::ColumnRef | Node::TableRef | Node::Wildcard
                ) =>
            {
                DecodedLookup::Found(SqlSlice(EMPTY_TEXT))
            }
            DecodedLookup::Absent => DecodedLookup::Absent,
        },
        SyntaxProperty::NumericDigits if record.kind == Node::NumberLit => {
            decoded_slice(record.name, decoded_text)
        }
        SyntaxProperty::StringDecoded if record.kind == Node::StringLit => {
            decoded_slice(record.name, decoded_text)
        }
        SyntaxProperty::NumericDigits
        | SyntaxProperty::StringDecoded
        | SyntaxProperty::ExpressionKey
        | SyntaxProperty::ExpressionPure
        | SyntaxProperty::NumericRadix
        | SyntaxProperty::NumericValue
        | SyntaxProperty::NumericSuffix
        | SyntaxProperty::NumericFloat
        | SyntaxProperty::NumericOrder
        | SyntaxProperty::NumericExact
        | SyntaxProperty::RangeStart
        | SyntaxProperty::RangeEnd
        | SyntaxProperty::StringRaw
        | SyntaxProperty::StringEscaped
        | SyntaxProperty::DecorationTarget
        | SyntaxProperty::DecorationArguments
        | SyntaxProperty::DecorationItem
        | SyntaxProperty::BindingId
        | SyntaxProperty::BindingKind
        | SyntaxProperty::BindingState
        | SyntaxProperty::BindingAccess
        | SyntaxProperty::BindingReads
        | SyntaxProperty::BindingWrites
        | SyntaxProperty::BindingDepth
        | SyntaxProperty::BindingValueReads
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
        | SyntaxProperty::PatternSequence
        | SyntaxProperty::PatternIssue
        | SyntaxProperty::PatternReference => DecodedLookup::Absent,
    }
}

/// Resolve a pure node-local SQL fact from `nodes` and `decoded_text`.
pub(in super::super) fn node_local_fact(
    node: SqlNode,
    nodes: &[SqlNodeRecord],
    decoded_text: SqlSlice<'_>,
    source: SqlSource<'_>,
    bom: Offset,
    property: SyntaxProperty,
) -> Result<SyntaxValue, FactMiss> {
    let Some(record) = nodes.get(usize::try_from(node.0).unwrap_or(usize::MAX)) else {
        return Err(FactMiss::Inapplicable);
    };
    match property {
        SyntaxProperty::StaticName => match decoded_slice(record.name, decoded_text) {
            DecodedLookup::Found(text) => Ok(SyntaxValue::Text(text.0.into())),
            DecodedLookup::Absent => Err(FactMiss::Inapplicable),
        },
        SyntaxProperty::QualifiedName => match decoded_slice(record.qualified, decoded_text) {
            DecodedLookup::Found(text) => Ok(SyntaxValue::Text(text.0.into())),
            DecodedLookup::Absent => {
                if matches!(
                    record.kind,
                    Node::ColumnRef | Node::TableRef | Node::Wildcard
                ) {
                    Ok(SyntaxValue::Text(EMPTY_TEXT.into()))
                } else {
                    Err(FactMiss::Inapplicable)
                }
            }
        },
        SyntaxProperty::StringDecoded
        | SyntaxProperty::StringRaw
        | SyntaxProperty::StringEscaped => string_fact(record, decoded_text, source, bom, property),
        SyntaxProperty::NumericValue
        | SyntaxProperty::NumericRadix
        | SyntaxProperty::NumericDigits
        | SyntaxProperty::NumericFloat
        | SyntaxProperty::NumericOrder => numeric_fact(record, decoded_text, property),
        SyntaxProperty::ExpressionKey => Ok(expression_key(node, nodes, decoded_text, source, bom)),
        SyntaxProperty::ExpressionPure => Ok(expression_pure(record)),
        SyntaxProperty::NumericSuffix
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
        | SyntaxProperty::BindingWrites
        | SyntaxProperty::BindingDepth
        | SyntaxProperty::BindingValueReads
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
        | SyntaxProperty::PatternSequence
        | SyntaxProperty::PatternIssue
        | SyntaxProperty::PatternReference => Err(FactMiss::Inapplicable),
    }
}

/// Resolve a pure lexical fact on a direct SQL token.
pub(in super::super) fn token_fact(
    token: SyntaxToken,
    source: SqlSource<'_>,
    bom: Offset,
    property: SyntaxProperty,
) -> Result<SyntaxValue, FactMiss> {
    let raw = raw_slice(token.span, source, bom);
    match property {
        SyntaxProperty::StaticName => Ok(SyntaxValue::Text(raw.0.into())),
        SyntaxProperty::StringDecoded => {
            let quoted_ident = syntax_types::kind_bits(Kind::Token(SqlToken::QuotedIdent));
            let single_str = syntax_types::kind_bits(Kind::Token(SqlToken::SingleQuotedString));
            let double_str = syntax_types::kind_bits(Kind::Token(SqlToken::DoubleQuotedString));
            if token.kind == quoted_ident || token.kind == single_str || token.kind == double_str {
                let decoded = strip_matching_quotes(raw);
                Ok(SyntaxValue::Text(decoded.0.into()))
            } else {
                Ok(SyntaxValue::Text(raw.0.into()))
            }
        }
        SyntaxProperty::NumericValue
        | SyntaxProperty::NumericRadix
        | SyntaxProperty::NumericDigits
        | SyntaxProperty::NumericFloat
        | SyntaxProperty::NumericOrder => {
            let num_kind = syntax_types::kind_bits(Kind::Token(SqlToken::Number));
            if token.kind != num_kind {
                return Err(FactMiss::Inapplicable);
            }
            numeric_from_raw(raw, property)
        }
        SyntaxProperty::StringRaw
        | SyntaxProperty::StringEscaped
        | SyntaxProperty::QualifiedName
        | SyntaxProperty::ExpressionKey
        | SyntaxProperty::ExpressionPure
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
        | SyntaxProperty::BindingWrites
        | SyntaxProperty::BindingDepth
        | SyntaxProperty::BindingValueReads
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
        | SyntaxProperty::PatternSequence
        | SyntaxProperty::PatternIssue
        | SyntaxProperty::PatternReference => Err(FactMiss::Inapplicable),
    }
}

/// Extract a decoded text slice from `decoded_text`.
pub(in super::super) fn decoded_slice(
    range: DecodedRange,
    decoded_text: SqlSlice<'_>,
) -> DecodedLookup<'_> {
    match range {
        DecodedRange::Absent => DecodedLookup::Absent,
        DecodedRange::Present { start, end } => {
            let low = usize::try_from(start.0).unwrap_or(0_usize);
            let high = usize::try_from(end.0).unwrap_or(low);
            match decoded_text.0.get(low..high) {
                Some(slice) => DecodedLookup::Found(SqlSlice(slice)),
                None => DecodedLookup::Absent,
            }
        }
    }
}

/// Extract raw source text covered by `span`.
pub(in super::super) fn raw_slice(
    span: ByteSpan,
    source: SqlSource<'_>,
    bom: Offset,
) -> SqlSlice<'_> {
    let shift = usize::try_from(u32::from(bom)).unwrap_or(0_usize);
    let low = usize::try_from(u32::from(span.start))
        .unwrap_or(0_usize)
        .saturating_sub(shift);
    let high = usize::try_from(u32::from(span.end))
        .unwrap_or(0_usize)
        .saturating_sub(shift);
    SqlSlice(source.0.get(low..high).unwrap_or_default())
}

/// Strip matching SQL quotes (`'...'`, `"..."`, `` `...` ``, `[...]`) from a token slice.
fn strip_matching_quotes(raw: SqlSlice<'_>) -> SqlDecodedText {
    let text = raw.0;
    if let Some(inner) = text
        .strip_prefix('\'')
        .and_then(|slice| slice.strip_suffix('\''))
    {
        return SqlDecodedText(inner.replace(ESCAPED_SINGLE_QUOTE, SINGLE_QUOTE_TEXT));
    }
    if let Some(inner) = text
        .strip_prefix('"')
        .and_then(|slice| slice.strip_suffix('"'))
    {
        return SqlDecodedText(inner.replace(ESCAPED_DOUBLE_QUOTE, DOUBLE_QUOTE_TEXT));
    }
    if let Some(inner) = text
        .strip_prefix('`')
        .and_then(|slice| slice.strip_suffix('`'))
    {
        return SqlDecodedText(inner.replace(ESCAPED_BACKTICK, BACKTICK_TEXT));
    }
    if let Some(inner) = text
        .strip_prefix('[')
        .and_then(|slice| slice.strip_suffix(']'))
    {
        return SqlDecodedText(inner.to_owned());
    }
    SqlDecodedText(text.to_owned())
}

/// String literal facts on `StringLit` nodes.
fn string_fact(
    record: &SqlNodeRecord,
    decoded_text: SqlSlice<'_>,
    source: SqlSource<'_>,
    bom: Offset,
    property: SyntaxProperty,
) -> Result<SyntaxValue, FactMiss> {
    if record.kind != Node::StringLit {
        return Err(FactMiss::Inapplicable);
    }
    let raw = raw_slice(record.span, source, bom);
    if property == SyntaxProperty::StringDecoded {
        let decoded = match decoded_slice(record.name, decoded_text) {
            DecodedLookup::Found(slice) => SqlDecodedText(slice.0.to_owned()),
            DecodedLookup::Absent => strip_matching_quotes(raw),
        };
        return Ok(SyntaxValue::Text(decoded.0.into()));
    }
    if property == SyntaxProperty::StringRaw {
        let is_raw = raw.0.starts_with(DOLLAR_QUOTE_PREFIX)
            || raw.0.starts_with(RAW_LOWER_PREFIX)
            || raw.0.starts_with(RAW_UPPER_PREFIX);
        return Ok(SyntaxValue::Number(i64::from(is_raw).into()));
    }
    if property == SyntaxProperty::StringEscaped {
        let escaped = raw.0.contains('\\') || raw.0.contains(ESCAPED_SINGLE_QUOTE);
        return Ok(SyntaxValue::Number(i64::from(escaped).into()));
    }
    Err(FactMiss::Inapplicable)
}

/// Numeric literal facts on `NumberLit` nodes.
fn numeric_fact(
    record: &SqlNodeRecord,
    decoded_text: SqlSlice<'_>,
    property: SyntaxProperty,
) -> Result<SyntaxValue, FactMiss> {
    if record.kind != Node::NumberLit {
        return Err(FactMiss::Inapplicable);
    }
    let DecodedLookup::Found(digits) = decoded_slice(record.name, decoded_text) else {
        return Err(FactMiss::Inapplicable);
    };
    numeric_from_raw(digits, property)
}

/// Evaluate numeric facts from raw SQL numeric literal spelling.
fn numeric_from_raw(raw: SqlSlice<'_>, property: SyntaxProperty) -> Result<SyntaxValue, FactMiss> {
    let text = raw.0;
    let form = if text.contains(['.', 'e', 'E']) {
        SqlNumberForm::Float
    } else {
        SqlNumberForm::Integer
    };
    if property == SyntaxProperty::NumericRadix {
        return Ok(SyntaxValue::Number(SQL_DECIMAL_RADIX.into()));
    }
    if property == SyntaxProperty::NumericDigits {
        return Ok(SyntaxValue::Text(text.into()));
    }
    if property == SyntaxProperty::NumericFloat {
        return Ok(SyntaxValue::Number(
            i64::from(form == SqlNumberForm::Float).into(),
        ));
    }
    if property == SyntaxProperty::NumericValue {
        if form != SqlNumberForm::Integer {
            return Err(FactMiss::Inapplicable);
        }
        let parsed = text.parse::<i64>().map_err(|err| {
            debug_assert!(!err.to_string().is_empty(), "parse error must be non-empty");
            FactMiss::Overflow
        })?;
        return Ok(SyntaxValue::Number(parsed.into()));
    }
    if property == SyntaxProperty::NumericOrder {
        return numeric_order_key(raw, form);
    }
    Err(FactMiss::Inapplicable)
}

/// Build a lexicographically sortable numeric key for a SQL number literal.
fn numeric_order_key(raw: SqlSlice<'_>, form: SqlNumberForm) -> Result<SyntaxValue, FactMiss> {
    match form {
        SqlNumberForm::Integer => {
            let signed = raw.0.parse::<i128>().map_err(|err| {
                debug_assert!(!err.to_string().is_empty(), "parse error must be non-empty");
                FactMiss::Overflow
            })?;
            let magnitude = signed.unsigned_abs();
            let (tag, bits) = if signed < 0_i128 {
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
        SqlNumberForm::Float => {
            let parsed = raw.0.parse::<f64>().map_err(|err| {
                debug_assert!(!err.to_string().is_empty(), "parse error must be non-empty");
                FactMiss::Inapplicable
            })?;
            if parsed.is_nan() {
                return Err(FactMiss::Inapplicable);
            }
            let bits = parsed.to_bits();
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
    }
}

/// Side-effect purity classification for pure SQL scalar expressions.
fn expression_pure(record: &SqlNodeRecord) -> SyntaxValue {
    let pure = matches!(
        record.kind,
        Node::NumberLit
            | Node::StringLit
            | Node::BooleanLit
            | Node::NullLit
            | Node::ColumnRef
            | Node::BinaryExpr
            | Node::UnaryExpr
            | Node::IsNullExpr
            | Node::BetweenExpr
            | Node::InListExpr
            | Node::CaseExpr
            | Node::CastExpr
            | Node::NestedExpr
    );
    SyntaxValue::Number(i64::from(pure).into())
}

/// Position-independent canonical structural key for SQL expressions and clauses.
fn expression_key(
    node: SqlNode,
    nodes: &[SqlNodeRecord],
    decoded_text: SqlSlice<'_>,
    source: SqlSource<'_>,
    bom: Offset,
) -> SyntaxValue {
    let mut buf = ShapeBuffer(String::new());
    write_canonical_node(node, nodes, decoded_text, source, bom, &mut buf);
    SyntaxValue::Expression(ExpressionKey {
        shape: buf.0.into_boxed_str(),
        literals: Vec::new().into_boxed_slice(),
    })
}

/// One pending work item for iterative canonical SQL node serialization.
enum CanonicalStep {
    /// Serialize a SQL AST node.
    Node(SqlNode),
    /// Emit a separating space before the next child.
    Space,
    /// Emit the closing parenthesis for a completed node.
    CloseParen,
}

/// Push child serialization steps onto `stack` in reverse child order.
fn push_child_steps(
    first_child: NodeLink,
    nodes: &[SqlNodeRecord],
    stack: &mut Vec<CanonicalStep>,
) {
    let mut children = Vec::new();
    let mut cursor = first_child;
    while let NodeLink::Node(child) = cursor {
        children.push(child);
        cursor = nodes
            .get(usize::try_from(child.0).unwrap_or(usize::MAX))
            .map_or(NodeLink::None, |rec| rec.next_sibling);
    }
    stack.push(CanonicalStep::CloseParen);
    for child in children.into_iter().rev() {
        stack.push(CanonicalStep::Node(child));
        stack.push(CanonicalStep::Space);
    }
}

/// Append `text` to `out` ASCII-lowercased in place without intermediate allocation.
fn push_ascii_lowercase(out: &mut String, text: &str) {
    let start = out.len();
    out.push_str(text);
    if let Some(appended) = out.get_mut(start..) {
        appended.make_ascii_lowercase();
    }
}

/// Serialize `root` iteratively into a whitespace-free canonical structural key.
fn write_canonical_node(
    root: SqlNode,
    nodes: &[SqlNodeRecord],
    decoded_text: SqlSlice<'_>,
    source: SqlSource<'_>,
    bom: Offset,
    out: &mut ShapeBuffer,
) {
    let mut stack = vec![CanonicalStep::Node(root)];
    while let Some(step) = stack.pop() {
        match step {
            CanonicalStep::Space => out.0.push(' '),
            CanonicalStep::CloseParen => out.0.push(')'),
            CanonicalStep::Node(node) => {
                let Some(record) = nodes.get(usize::try_from(node.0).unwrap_or(usize::MAX)) else {
                    continue;
                };
                out.0.push('(');
                out.0.push_str(<&str>::from(record.kind));
                if let DecodedLookup::Found(name) = decoded_slice(record.name, decoded_text) {
                    out.0.push(':');
                    push_ascii_lowercase(&mut out.0, name.0);
                }
                if let DecodedLookup::Found(qual) = decoded_slice(record.qualified, decoded_text) {
                    out.0.push('@');
                    push_ascii_lowercase(&mut out.0, qual.0);
                }
                if let NodeOperator::Present { span, .. } = record.operator {
                    out.0.push('#');
                    out.0.push_str(raw_slice(span, source, bom).0);
                }
                push_child_steps(record.first_child, nodes, &mut stack);
            }
        }
    }
}
