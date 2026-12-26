//! Pure YAML 1.2 scalar decoding, static-name, numeric, and expression-key facts.

use super::super::constants::{HEX_PREFIX, OCT_PREFIX};
use super::super::schemas;
use super::super::types::{
    BlockChomp, BlockIndent, BlockStyle, YamlDecodedText, EscapedCodePoint, FactMiss, HexDigits,
    MappedNode, SourceText, YamlGrammarTables,
};
use crate::domain::nodes::types::Node;
use core::fmt::Write as _;
use core::str::Chars;
use ryo_language::{Flag, SyntaxProperty};
use ryo_language::walk::concepts::syntax_stream::schema::{ExpressionKey, SyntaxValue};
use tree_sitter::Node as TsNode;

/// Resolve node-local YAML syntax facts directly from a `tree_sitter::Node`.
pub(in super::super) fn node_local_fact(
    node: TsNode<'_>,
    source: SourceText<'_>,
    tables: &YamlGrammarTables,
    property: SyntaxProperty,
) -> Result<SyntaxValue, FactMiss> {
    match property {
        SyntaxProperty::StaticName => static_name(node, source, tables),
        SyntaxProperty::StringDecoded
        | SyntaxProperty::StringRaw
        | SyntaxProperty::StringEscaped => string_fact(node, source, tables, property),
        SyntaxProperty::NumericValue
        | SyntaxProperty::NumericRadix
        | SyntaxProperty::NumericDigits
        | SyntaxProperty::NumericFloat
        | SyntaxProperty::NumericOrder => numeric_fact(node, source, tables, property),
        SyntaxProperty::ExpressionKey => expression_key(node, source, tables),
        SyntaxProperty::ExpressionPure => Ok(SyntaxValue::Number(1_i64.into())),
        SyntaxProperty::NumericSuffix
        | SyntaxProperty::NumericExact
        | SyntaxProperty::RangeStart
        | SyntaxProperty::RangeEnd
        | SyntaxProperty::QualifiedName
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

/// Unwrap transparent YAML `block_node`, `flow_node`, and `plain_scalar` wrappers (ignoring anchors/tags).
pub(super) fn unwrap_value_node<'tree>(
    mut node: TsNode<'tree>,
    tables: &YamlGrammarTables,
) -> TsNode<'tree> {
    loop {
        let MappedNode::Known(kind) = schemas::kind_of(node, tables) else {
            return node;
        };
        if !matches!(kind, Node::BlockValue | Node::FlowValue | Node::PlainScalar) {
            return node;
        }
        let mut found = node;
        let mut cursor = node.walk();
        if cursor.goto_first_child() {
            loop {
                let child = cursor.node();
                if let MappedNode::Known(child_kind) = schemas::kind_of(child, tables)
                    && !matches!(child_kind, Node::Anchor | Node::Tag)
                {
                    found = child;
                    break;
                }
                if !cursor.goto_next_sibling() {
                    break;
                }
            }
        }
        if found.id() == node.id() {
            return node;
        }
        node = found;
    }
}

/// Decode a YAML scalar node (including through `block_node` / `flow_node` / `plain_scalar` wrappers).
pub(super) fn decode_scalar(
    node: TsNode<'_>,
    source: SourceText<'_>,
    tables: &YamlGrammarTables,
) -> Result<YamlDecodedText, FactMiss> {
    let inner = unwrap_value_node(node, tables);
    let MappedNode::Known(kind) = schemas::kind_of(inner, tables) else {
        return Err(FactMiss::Inapplicable);
    };
    let raw = schemas::node_text(inner, source);
    match kind {
        Node::DoubleQuoteScalar => decode_double_quoted(raw),
        Node::SingleQuoteScalar => decode_single_quoted(raw),
        Node::BlockScalar => Ok(decode_block_scalar(raw)),
        Node::StringScalar
        | Node::BooleanScalar
        | Node::NullScalar
        | Node::IntegerScalar
        | Node::FloatScalar
        | Node::TimestampScalar
        | Node::PlainScalar => Ok(YamlDecodedText(raw.trim().to_owned())),
        Node::Stream
        | Node::Document
        | Node::BlockValue
        | Node::FlowValue
        | Node::BlockMapping
        | Node::BlockMappingPair
        | Node::BlockSequence
        | Node::BlockSequenceItem
        | Node::FlowMapping
        | Node::FlowPair
        | Node::FlowSequence
        | Node::EscapeSequence
        | Node::Alias
        | Node::AliasName
        | Node::Anchor
        | Node::AnchorName
        | Node::Tag
        | Node::YamlDirective
        | Node::YamlVersion
        | Node::TagDirective
        | Node::TagHandle
        | Node::TagPrefix
        | Node::ReservedDirective
        | Node::DirectiveName
        | Node::DirectiveParameter => Err(FactMiss::Inapplicable),
    }
}

/// Static spelling of a YAML mapping pair key, scalar, anchor, alias, or tag.
fn static_name(
    node: TsNode<'_>,
    source: SourceText<'_>,
    tables: &YamlGrammarTables,
) -> Result<SyntaxValue, FactMiss> {
    let MappedNode::Known(kind) = schemas::kind_of(node, tables) else {
        return Err(FactMiss::Inapplicable);
    };
    if matches!(kind, Node::BlockMappingPair | Node::FlowPair) {
        let key_node = node
            .child_by_field_id(tables.key_field_id)
            .ok_or(FactMiss::Inapplicable)?;
        return decode_scalar(key_node, source, tables).map(|val| SyntaxValue::Text(val.0.into()));
    }
    if matches!(
        kind,
        Node::Anchor | Node::AnchorName | Node::Alias | Node::AliasName | Node::Tag
    ) {
        let raw = schemas::node_text(node, source);
        let stripped = raw
            .strip_prefix('&')
            .or_else(|| raw.strip_prefix('*'))
            .unwrap_or(raw);
        return Ok(SyntaxValue::Text(stripped.into()));
    }
    decode_scalar(node, source, tables).map(|val| SyntaxValue::Text(val.0.into()))
}

/// Decoded, raw, or escaped facts for YAML scalar strings.
fn string_fact(
    node: TsNode<'_>,
    source: SourceText<'_>,
    tables: &YamlGrammarTables,
    property: SyntaxProperty,
) -> Result<SyntaxValue, FactMiss> {
    let inner = unwrap_value_node(node, tables);
    let MappedNode::Known(kind) = schemas::kind_of(inner, tables) else {
        return Err(FactMiss::Inapplicable);
    };
    if !matches!(
        kind,
        Node::DoubleQuoteScalar
            | Node::SingleQuoteScalar
            | Node::BlockScalar
            | Node::StringScalar
            | Node::TimestampScalar
            | Node::PlainScalar
    ) {
        return Err(FactMiss::Inapplicable);
    }
    if property == SyntaxProperty::StringRaw {
        let is_raw = !matches!(kind, Node::DoubleQuoteScalar);
        return Ok(SyntaxValue::Number(i64::from(is_raw).into()));
    }
    if property == SyntaxProperty::StringEscaped {
        let raw = schemas::node_text(inner, source);
        let has_escape = match kind {
            Node::DoubleQuoteScalar => raw.contains('\\'),
            Node::SingleQuoteScalar => raw
                .strip_prefix('\'')
                .and_then(|rest| rest.strip_suffix('\''))
                .is_some_and(|body| body.contains("''")),
            Node::BlockScalar
            | Node::StringScalar
            | Node::TimestampScalar
            | Node::PlainScalar
            | Node::Stream
            | Node::Document
            | Node::BlockValue
            | Node::FlowValue
            | Node::BlockMapping
            | Node::BlockMappingPair
            | Node::BlockSequence
            | Node::BlockSequenceItem
            | Node::FlowMapping
            | Node::FlowPair
            | Node::FlowSequence
            | Node::BooleanScalar
            | Node::FloatScalar
            | Node::IntegerScalar
            | Node::NullScalar
            | Node::EscapeSequence
            | Node::Alias
            | Node::AliasName
            | Node::Anchor
            | Node::AnchorName
            | Node::Tag
            | Node::YamlDirective
            | Node::YamlVersion
            | Node::TagDirective
            | Node::TagHandle
            | Node::TagPrefix
            | Node::ReservedDirective
            | Node::DirectiveName
            | Node::DirectiveParameter => false,
        };
        return Ok(SyntaxValue::Number(i64::from(has_escape).into()));
    }
    decode_scalar(inner, source, tables).map(|val| SyntaxValue::Text(val.0.into()))
}

/// Decode a YAML 1.2 double-quoted scalar `"..."`.
fn decode_double_quoted(raw: &str) -> Result<YamlDecodedText, FactMiss> {
    let body = raw
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .ok_or(FactMiss::Inapplicable)?;
    let mut out = String::with_capacity(body.len());
    let mut chars = body.chars();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            out.push(ch);
            continue;
        }
        let Some(esc) = chars.next() else {
            return Err(FactMiss::Inapplicable);
        };
        match esc {
            '0' => out.push('\0'),
            'a' => out.push('\x07'),
            'b' => out.push('\x08'),
            't' | '\t' => out.push('\t'),
            'n' => out.push('\n'),
            'v' => out.push('\x0b'),
            'f' => out.push('\x0c'),
            'r' => out.push('\r'),
            'e' => out.push('\x1b'),
            ' ' => out.push(' '),
            '"' => out.push('"'),
            '/' => out.push('/'),
            '\\' => out.push('\\'),
            'N' => out.push('\u{0085}'),
            '_' => out.push('\u{00A0}'),
            'L' => out.push('\u{2028}'),
            'P' => out.push('\u{2029}'),
            'x' => {
                let code = read_hex(&mut chars, HexDigits(2_u8))?;
                out.push(char::from_u32(code.0).ok_or(FactMiss::Inapplicable)?);
            }
            'u' => {
                let code = read_hex(&mut chars, HexDigits(4_u8))?;
                out.push(char::from_u32(code.0).ok_or(FactMiss::Inapplicable)?);
            }
            'U' => {
                let code = read_hex(&mut chars, HexDigits(8_u8))?;
                out.push(char::from_u32(code.0).ok_or(FactMiss::Inapplicable)?);
            }
            '\n' | '\r' => {
                // Escaped line break skips leading horizontal whitespace on the next line.
                let remaining = chars.as_str().trim_start_matches([' ', '\t', '\n']);
                chars = remaining.chars();
            }
            other => out.push(other),
        }
    }
    Ok(YamlDecodedText(out))
}

/// Read `count` hex digits from `chars`.
fn read_hex(chars: &mut Chars<'_>, count: HexDigits) -> Result<EscapedCodePoint, FactMiss> {
    let mut acc = 0_u32;
    for _ in 0_u8..count.0 {
        let digit = chars
            .next()
            .and_then(|ch| ch.to_digit(16_u32))
            .ok_or(FactMiss::Inapplicable)?;
        acc = acc.saturating_mul(16_u32).saturating_add(digit);
    }
    Ok(EscapedCodePoint(acc))
}

/// Decode a YAML 1.2 single-quoted scalar `'...'` (`''` -> `'`).
fn decode_single_quoted(raw: &str) -> Result<YamlDecodedText, FactMiss> {
    let body = raw
        .strip_prefix('\'')
        .and_then(|rest| rest.strip_suffix('\''))
        .ok_or(FactMiss::Inapplicable)?;
    Ok(YamlDecodedText(body.replace("''", "'")))
}

/// Decode a YAML 1.2 literal (`|`) or folded (`>`) block scalar.
fn decode_block_scalar(raw: &str) -> YamlDecodedText {
    let (header, rest) = match raw.split_once('\n') {
        Some((head, tail)) => (head.trim_end_matches('\r'), tail),
        None => return YamlDecodedText(String::new()),
    };
    let style = if header.starts_with('>') {
        BlockStyle::Folded
    } else {
        BlockStyle::Literal
    };
    let mut chomp = BlockChomp::Clip;
    let mut explicit_indent = BlockIndent::Auto;
    for ch in header.chars().skip(1_usize) {
        if ch == '#' {
            break;
        }
        match ch {
            '-' => chomp = BlockChomp::Strip,
            '+' => chomp = BlockChomp::Keep,
            '1'..='9' => {
                if let Some(val) = ch.to_digit(10_u32) {
                    explicit_indent = BlockIndent::Explicit(usize::try_from(val).unwrap_or(1_usize));
                }
            }
            _ => {}
        }
    }
    let lines: Vec<&str> = rest
        .split('\n')
        .map(|line| line.trim_end_matches('\r'))
        .collect();
    let indent = match explicit_indent {
        BlockIndent::Explicit(cols) => cols,
        BlockIndent::Auto => lines
            .iter()
            .find(|line| !line.trim_start_matches(' ').is_empty())
            .map_or(0_usize, |line| {
                line.len().saturating_sub(line.trim_start_matches(' ').len())
            }),
    };
    let mut stripped: Vec<&str> = lines
        .into_iter()
        .map(|line| {
            let spaces = line.len().saturating_sub(line.trim_start_matches(' ').len());
            let drop_len = spaces.min(indent);
            line.get(drop_len..).unwrap_or_default()
        })
        .collect();
    let mut trailing_empty = 0_usize;
    while stripped.last().is_some_and(|line| line.is_empty()) {
        stripped.truncate(stripped.len().saturating_sub(1_usize));
        trailing_empty = trailing_empty.saturating_add(1_usize);
    }
    let mut out = String::new();
    match style {
        BlockStyle::Literal => {
            for (idx, line) in stripped.iter().enumerate() {
                if idx > 0_usize {
                    out.push('\n');
                }
                out.push_str(line);
            }
        }
        BlockStyle::Folded => {
            for (idx, line) in stripped.iter().enumerate() {
                if idx > 0_usize {
                    let prev_empty = stripped
                        .get(idx.saturating_sub(1_usize))
                        .is_some_and(|prev| prev.is_empty());
                    if line.is_empty() || prev_empty || line.starts_with([' ', '\t']) {
                        out.push('\n');
                    } else {
                        out.push(' ');
                    }
                }
                out.push_str(line);
            }
        }
    }
    match chomp {
        BlockChomp::Strip => {}
        BlockChomp::Clip => {
            if !out.is_empty() {
                out.push('\n');
            }
        }
        BlockChomp::Keep => {
            if !out.is_empty() {
                out.push('\n');
            }
            for _ in 0_usize..trailing_empty {
                out.push('\n');
            }
        }
    }
    YamlDecodedText(out)
}

/// Numeric literal facts for YAML 1.2 integer and float scalars.
fn numeric_fact(
    node: TsNode<'_>,
    source: SourceText<'_>,
    tables: &YamlGrammarTables,
    property: SyntaxProperty,
) -> Result<SyntaxValue, FactMiss> {
    let inner = unwrap_value_node(node, tables);
    let MappedNode::Known(kind) = schemas::kind_of(inner, tables) else {
        return Err(FactMiss::Inapplicable);
    };
    if !matches!(kind, Node::IntegerScalar | Node::FloatScalar) {
        return Err(FactMiss::Inapplicable);
    }
    let raw = schemas::node_text(inner, source).trim();
    if property == SyntaxProperty::NumericFloat {
        return Ok(SyntaxValue::Number(
            i64::from(kind == Node::FloatScalar).into(),
        ));
    }
    if property == SyntaxProperty::NumericDigits {
        return Ok(SyntaxValue::Text(raw.into()));
    }
    if property == SyntaxProperty::NumericRadix {
        let radix = if raw.starts_with(HEX_PREFIX) {
            16_i64
        } else if raw.starts_with(OCT_PREFIX) {
            8_i64
        } else {
            10_i64
        };
        return Ok(SyntaxValue::Number(radix.into()));
    }
    if property == SyntaxProperty::NumericValue {
        if kind != Node::IntegerScalar {
            return Err(FactMiss::Inapplicable);
        }
        let parsed = parse_yaml_int(raw)?;
        return Ok(SyntaxValue::Number(parsed.into()));
    }
    if property == SyntaxProperty::NumericOrder {
        return numeric_order_key(kind, raw);
    }
    Err(FactMiss::Inapplicable)
}

/// Parse a YAML 1.2 integer scalar (decimal, `0x`, `0o`, optional sign).
fn parse_yaml_int(raw: &str) -> Result<i64, FactMiss> {
    if let Some(hex) = raw.strip_prefix(HEX_PREFIX) {
        return i64::from_str_radix(hex, 16_u32).map_err(|err| {
            debug_assert!(!err.to_string().is_empty(), "parse error must be non-empty");
            FactMiss::Overflow
        });
    }
    if let Some(oct) = raw.strip_prefix(OCT_PREFIX) {
        return i64::from_str_radix(oct, 8_u32).map_err(|err| {
            debug_assert!(!err.to_string().is_empty(), "parse error must be non-empty");
            FactMiss::Overflow
        });
    }
    raw.parse::<i64>().map_err(|err| {
        debug_assert!(!err.to_string().is_empty(), "parse error must be non-empty");
        FactMiss::Overflow
    })
}

/// Build a lexicographically sortable numeric key for a YAML numeric scalar.
fn numeric_order_key(kind: Node, raw: &str) -> Result<SyntaxValue, FactMiss> {
    if kind == Node::IntegerScalar {
        let signed = i128::from(parse_yaml_int(raw)?);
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
        return Ok(SyntaxValue::Text(key.into()));
    }
    let parsed = raw.parse::<f64>().map_err(|err| {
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

/// Position-independent canonical YAML value key for `ExpressionKey` comparison.
fn expression_key(
    node: TsNode<'_>,
    source: SourceText<'_>,
    tables: &YamlGrammarTables,
) -> Result<SyntaxValue, FactMiss> {
    let mut buf = String::new();
    write_canonical_yaml(node, source, tables, &mut buf);
    if buf.is_empty() {
        return Err(FactMiss::Inapplicable);
    }
    Ok(SyntaxValue::Expression(ExpressionKey {
        shape: buf.into_boxed_str(),
        literals: Vec::new().into_boxed_slice(),
    }))
}

/// Append a canonical representation of a YAML node into `out`.
fn write_canonical_yaml(
    node: TsNode<'_>,
    source: SourceText<'_>,
    tables: &YamlGrammarTables,
    out: &mut String,
) {
    let inner = unwrap_value_node(node, tables);
    let MappedNode::Known(kind) = schemas::kind_of(inner, tables) else {
        return;
    };
    match kind {
        Node::BlockSequenceItem => {
            let mut cursor = inner.walk();
            if cursor.goto_first_child() {
                loop {
                    let child = cursor.node();
                    if matches!(schemas::kind_of(child, tables), MappedNode::Known(_)) {
                        write_canonical_yaml(child, source, tables, out);
                        return;
                    }
                    if !cursor.goto_next_sibling() {
                        break;
                    }
                }
            }
            out.push_str("null");
        }
        Node::DoubleQuoteScalar
        | Node::SingleQuoteScalar
        | Node::BlockScalar
        | Node::StringScalar
        | Node::TimestampScalar
        | Node::PlainScalar => {
            if let Ok(decoded) = decode_scalar(inner, source, tables) {
                write_quoted(&decoded.0, out);
            }
        }
        Node::IntegerScalar | Node::FloatScalar => {
            out.push_str("n:");
            out.push_str(schemas::node_text(inner, source).trim());
        }
        Node::BooleanScalar => {
            let lower = schemas::node_text(inner, source).trim().to_ascii_lowercase();
            out.push_str("b:");
            out.push_str(&lower);
        }
        Node::NullScalar => out.push_str("null"),
        Node::BlockSequence | Node::FlowSequence => {
            write_canonical_sequence(inner, source, tables, out);
        }
        Node::BlockMapping | Node::FlowMapping => {
            write_canonical_mapping(inner, source, tables, out);
        }
        Node::BlockMappingPair | Node::FlowPair => {
            write_canonical_pair(inner, source, tables, out);
        }
        Node::Alias => {
            out.push('*');
            out.push_str(schemas::node_text(inner, source).trim_start_matches('*'));
        }
        Node::Stream
        | Node::Document
        | Node::BlockValue
        | Node::FlowValue
        | Node::EscapeSequence
        | Node::AliasName
        | Node::Anchor
        | Node::AnchorName
        | Node::Tag
        | Node::YamlDirective
        | Node::YamlVersion
        | Node::TagDirective
        | Node::TagHandle
        | Node::TagPrefix
        | Node::ReservedDirective
        | Node::DirectiveName
        | Node::DirectiveParameter => {
            out.push_str(schemas::node_text(inner, source));
        }
    }
}

/// Append canonical representation of a YAML sequence node into `out`.
fn write_canonical_sequence(
    node: TsNode<'_>,
    source: SourceText<'_>,
    tables: &YamlGrammarTables,
    out: &mut String,
) {
    out.push('[');
    let mut first = Flag::Raised;
    let mut cursor = node.walk();
    if cursor.goto_first_child() {
        loop {
            let child = cursor.node();
            if matches!(schemas::kind_of(child, tables), MappedNode::Known(_)) {
                if first == Flag::Lowered {
                    out.push(',');
                }
                first = Flag::Lowered;
                write_canonical_yaml(child, source, tables, out);
            }
            if !cursor.goto_next_sibling() {
                break;
            }
        }
    }
    out.push(']');
}

/// Append canonical representation of a YAML mapping node (sorted by decoded key) into `out`.
fn write_canonical_mapping(
    node: TsNode<'_>,
    source: SourceText<'_>,
    tables: &YamlGrammarTables,
    out: &mut String,
) {
    out.push('{');
    let mut entries: Vec<(String, usize, TsNode<'_>)> = Vec::new();
    let mut cursor = node.walk();
    if cursor.goto_first_child() {
        loop {
            let child = cursor.node();
            if let MappedNode::Known(Node::BlockMappingPair | Node::FlowPair) =
                schemas::kind_of(child, tables)
            {
                let key_text = match child.child_by_field_id(tables.key_field_id) {
                    Some(key_n) => match decode_scalar(key_n, source, tables) {
                        Ok(val) => val.0,
                        Err(FactMiss::Inapplicable | FactMiss::Overflow) => String::new(),
                    },
                    None => String::new(),
                };
                entries.push((key_text, child.start_byte(), child));
            }
            if !cursor.goto_next_sibling() {
                break;
            }
        }
    }
    entries.sort_by(|lhs, rhs| lhs.0.cmp(&rhs.0).then_with(|| lhs.1.cmp(&rhs.1)));
    for (idx, (key_text, _, pair_node)) in entries.into_iter().enumerate() {
        if idx > 0_usize {
            out.push(',');
        }
        write_quoted(&key_text, out);
        out.push(':');
        if let Some(val_node) = pair_node.child_by_field_id(tables.value_field_id) {
            write_canonical_yaml(val_node, source, tables, out);
        } else {
            out.push_str("null");
        }
    }
    out.push('}');
}

/// Append canonical representation of a single YAML mapping pair into `out`.
fn write_canonical_pair(
    pair: TsNode<'_>,
    source: SourceText<'_>,
    tables: &YamlGrammarTables,
    out: &mut String,
) {
    let key_text = match pair.child_by_field_id(tables.key_field_id) {
        Some(key_n) => match decode_scalar(key_n, source, tables) {
            Ok(val) => val.0,
            Err(FactMiss::Inapplicable | FactMiss::Overflow) => String::new(),
        },
        None => String::new(),
    };
    write_quoted(&key_text, out);
    out.push(':');
    if let Some(val_node) = pair.child_by_field_id(tables.value_field_id) {
        write_canonical_yaml(val_node, source, tables, out);
    } else {
        out.push_str("null");
    }
}

/// Append a quoted escaped string into `out`.
fn write_quoted(text: &str, out: &mut String) {
    out.push('"');
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out.push('"');
}
