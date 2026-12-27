//! Pure YAML 1.2 scalar decoding, static-name, numeric, and expression-key facts.

use super::super::constants::{HEX_PREFIX, OCT_PREFIX};
use super::super::schemas;
use super::super::types::{
    BlockChomp, BlockIndent, BlockStyle, EscapedCodePoint, FactMiss, HexDigits, MappedNode,
    ScalarText, SourceText, YamlGrammarTables,
};
use super::expr_key;
use crate::domain::nodes::types::Node;
use core::fmt::Write as _;
use core::str::Chars;
use ryo_language::SyntaxProperty;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use tree_sitter::Node as TsNode;

/// Resolve node-local YAML syntax facts directly from a `tree_sitter::Node`.
pub(in super::super) fn node_local_fact(
    node: TsNode<'_>,
    source: SourceText<'_>,
    tables: &YamlGrammarTables,
    property: SyntaxProperty,
) -> Result<SyntaxValue, FactMiss> {
    if property == SyntaxProperty::StaticName {
        static_name(node, source, tables)
    } else if matches!(
        property,
        SyntaxProperty::StringDecoded | SyntaxProperty::StringRaw | SyntaxProperty::StringEscaped
    ) {
        string_fact(node, source, tables, property)
    } else if matches!(
        property,
        SyntaxProperty::NumericValue
            | SyntaxProperty::NumericRadix
            | SyntaxProperty::NumericDigits
            | SyntaxProperty::NumericFloat
            | SyntaxProperty::NumericOrder
    ) {
        numeric_fact(node, source, tables, property)
    } else if property == SyntaxProperty::ExpressionKey {
        expr_key::expression_key(node, source, tables)
    } else if property == SyntaxProperty::ExpressionPure {
        Ok(SyntaxValue::Number(1_i64.into()))
    } else {
        Err(FactMiss::Inapplicable)
    }
}

/// Find the first named child of `node` that is not an `Anchor` or `Tag` via a single `TreeCursor`.
#[inline]
fn first_value_child<'tree>(
    node: TsNode<'tree>,
    tables: &YamlGrammarTables,
) -> Result<(TsNode<'tree>, Node), FactMiss> {
    let mut cursor = node.walk();
    if cursor.goto_first_child() {
        loop {
            let child = cursor.node();
            if child.is_named()
                && let MappedNode::Known(child_kind) = schemas::kind_of(child, tables)
                && !matches!(child_kind, Node::Anchor | Node::Tag)
            {
                return Ok((child, child_kind));
            }
            if !cursor.goto_next_sibling() {
                break;
            }
        }
    }
    Err(FactMiss::Inapplicable)
}

/// Unwrap transparent YAML `block_node`, `flow_node`, and `plain_scalar` wrappers, returning `(node, kind)`.
#[inline]
pub(super) fn unwrap_value_node_with_kind<'tree>(
    mut node: TsNode<'tree>,
    tables: &YamlGrammarTables,
) -> Result<(TsNode<'tree>, Node), FactMiss> {
    let MappedNode::Known(mut kind) = schemas::kind_of(node, tables) else {
        return Err(FactMiss::Inapplicable);
    };
    while matches!(kind, Node::BlockValue | Node::FlowValue | Node::PlainScalar) {
        let Ok((child, child_kind)) = first_value_child(node, tables) else {
            return Ok((node, kind));
        };
        node = child;
        kind = child_kind;
    }
    Ok((node, kind))
}

/// Borrow or decode a YAML scalar node whose `kind` is already resolved, avoiding `plain_scalar` descent.
#[inline]
fn decode_scalar_with_kind<'a>(
    mut node: TsNode<'_>,
    mut kind: Node,
    source: SourceText<'a>,
    tables: &YamlGrammarTables,
) -> Result<ScalarText<'a>, FactMiss> {
    while matches!(kind, Node::BlockValue | Node::FlowValue) {
        let Ok((child, child_kind)) = first_value_child(node, tables) else {
            return Err(FactMiss::Inapplicable);
        };
        node = child;
        kind = child_kind;
    }
    if matches!(
        kind,
        Node::PlainScalar
            | Node::StringScalar
            | Node::BooleanScalar
            | Node::NullScalar
            | Node::IntegerScalar
            | Node::FloatScalar
            | Node::TimestampScalar
    ) {
        return Ok(ScalarText::Borrowed(
            schemas::node_text(node, source).trim(),
        ));
    }
    if kind == Node::DoubleQuoteScalar {
        let raw = schemas::node_text(node, source);
        let body = raw
            .strip_prefix('"')
            .and_then(|rest| rest.strip_suffix('"'))
            .ok_or(FactMiss::Inapplicable)?;
        return if body.as_bytes().contains(&b'\\') {
            decode_double_quoted(body).map(ScalarText::Owned)
        } else {
            Ok(ScalarText::Borrowed(body))
        };
    }
    if kind == Node::SingleQuoteScalar {
        let raw = schemas::node_text(node, source);
        let body = raw
            .strip_prefix('\'')
            .and_then(|rest| rest.strip_suffix('\''))
            .ok_or(FactMiss::Inapplicable)?;
        return if body.as_bytes().contains(&b'\'') {
            Ok(ScalarText::Owned(body.replace("''", "'")))
        } else {
            Ok(ScalarText::Borrowed(body))
        };
    }
    if kind == Node::BlockScalar {
        return Ok(ScalarText::Owned(decode_block_scalar(node, source, tables)));
    }
    Err(FactMiss::Inapplicable)
}

/// Borrow or decode a YAML scalar node (including through `block_node` / `flow_node` / `plain_scalar` wrappers).
#[inline]
pub(super) fn decode_scalar<'a>(
    node: TsNode<'_>,
    source: SourceText<'a>,
    tables: &YamlGrammarTables,
) -> Result<ScalarText<'a>, FactMiss> {
    let MappedNode::Known(kind) = schemas::kind_of(node, tables) else {
        return Err(FactMiss::Inapplicable);
    };
    decode_scalar_with_kind(node, kind, source, tables)
}

/// Borrow or decode the static spelling of a YAML mapping pair key, scalar, anchor, alias, or tag.
#[inline]
pub(in super::super) fn static_name_text<'a>(
    node: TsNode<'_>,
    source: SourceText<'a>,
    tables: &YamlGrammarTables,
) -> Result<ScalarText<'a>, FactMiss> {
    let MappedNode::Known(kind) = schemas::kind_of(node, tables) else {
        return Err(FactMiss::Inapplicable);
    };
    if matches!(kind, Node::BlockMappingPair | Node::FlowPair) {
        let key_node = node
            .child_by_field_id(tables.key_field_id)
            .ok_or(FactMiss::Inapplicable)?;
        let MappedNode::Known(key_kind) = schemas::kind_of(key_node, tables) else {
            return Err(FactMiss::Inapplicable);
        };
        return decode_scalar_with_kind(key_node, key_kind, source, tables);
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
        return Ok(ScalarText::Borrowed(stripped));
    }
    decode_scalar_with_kind(node, kind, source, tables)
}

/// Static spelling of a YAML mapping pair key, scalar, anchor, alias, or tag.
fn static_name(
    node: TsNode<'_>,
    source: SourceText<'_>,
    tables: &YamlGrammarTables,
) -> Result<SyntaxValue, FactMiss> {
    static_name_text(node, source, tables).map(ScalarText::into_syntax_value)
}

/// Borrow or decode a YAML string scalar for zero-copy `StringDecoded` queries.
#[inline]
pub(in super::super) fn string_decoded_text<'a>(
    node: TsNode<'_>,
    source: SourceText<'a>,
    tables: &YamlGrammarTables,
) -> Result<ScalarText<'a>, FactMiss> {
    let (inner, kind) = unwrap_value_node_with_kind(node, tables)?;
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
    decode_scalar_with_kind(inner, kind, source, tables)
}

/// Borrow trimmed numeric digits for zero-copy `NumericDigits` queries.
#[inline]
pub(in super::super) fn numeric_digits_str<'a>(
    node: TsNode<'_>,
    source: SourceText<'a>,
    tables: &YamlGrammarTables,
) -> Result<&'a str, FactMiss> {
    let (inner, kind) = unwrap_value_node_with_kind(node, tables)?;
    if !matches!(kind, Node::IntegerScalar | Node::FloatScalar) {
        return Err(FactMiss::Inapplicable);
    }
    Ok(schemas::node_text(inner, source).trim())
}

/// Decoded, raw, or escaped facts for YAML scalar strings.
fn string_fact(
    node: TsNode<'_>,
    source: SourceText<'_>,
    tables: &YamlGrammarTables,
    property: SyntaxProperty,
) -> Result<SyntaxValue, FactMiss> {
    let (inner, kind) = unwrap_value_node_with_kind(node, tables)?;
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
        let has_escape = if kind == Node::DoubleQuoteScalar {
            raw.contains('\\')
        } else if kind == Node::SingleQuoteScalar {
            raw.strip_prefix('\'')
                .and_then(|rest| rest.strip_suffix('\''))
                .is_some_and(|body| body.contains("''"))
        } else {
            false
        };
        return Ok(SyntaxValue::Number(i64::from(has_escape).into()));
    }
    decode_scalar_with_kind(inner, kind, source, tables).map(ScalarText::into_syntax_value)
}

/// Decode a YAML 1.2 double-quoted scalar body containing escape sequences.
fn decode_double_quoted(body: &str) -> Result<String, FactMiss> {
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
    Ok(out)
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

/// Previous non-empty content line category while folding a YAML 1.2 `>` block scalar.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PrevFoldLine {
    /// No non-empty content line emitted yet.
    None,
    /// Previous non-empty line started with a non-whitespace character (foldable).
    Normal,
    /// Previous non-empty line started with space or tab (more-indented, non-foldable).
    MoreIndented,
}

/// Append `count` newline characters to `out`.
fn push_newlines(out: &mut String, count: usize) {
    for _ in 0_usize..count {
        out.push('\n');
    }
}

/// Compute enclosing YAML 1.2 block indentation `n` for explicit block scalar indicators (`|2`, `>2`).
fn enclosing_block_indent(node: TsNode<'_>, tables: &YamlGrammarTables) -> usize {
    let Some(parent) = node.parent() else {
        return 0_usize;
    };
    let anchor = if matches!(
        schemas::kind_of(parent, tables),
        MappedNode::Known(Node::BlockValue)
    ) {
        parent.parent().unwrap_or(parent)
    } else {
        parent
    };
    if matches!(
        schemas::kind_of(anchor, tables),
        MappedNode::Known(Node::BlockMappingPair | Node::BlockSequenceItem)
    ) {
        anchor.start_position().column
    } else {
        0_usize
    }
}

/// Fold stripped content lines of a YAML 1.2 `>` block scalar per Section 8.1.3.
fn fold_block_lines(stripped: &[&str], out: &mut String) {
    let mut prev = PrevFoldLine::None;
    let mut pending_empty = 0_usize;
    for &line in stripped {
        if line.is_empty() {
            pending_empty = pending_empty.saturating_add(1_usize);
            continue;
        }
        let more_indented = line.starts_with([' ', '\t']);
        match prev {
            PrevFoldLine::None => {
                push_newlines(out, pending_empty);
            }
            PrevFoldLine::Normal if !more_indented => {
                if pending_empty == 0_usize {
                    out.push(' ');
                } else {
                    push_newlines(out, pending_empty);
                }
            }
            PrevFoldLine::Normal | PrevFoldLine::MoreIndented => {
                push_newlines(out, pending_empty.saturating_add(1_usize));
            }
        }
        out.push_str(line);
        pending_empty = 0_usize;
        prev = if more_indented {
            PrevFoldLine::MoreIndented
        } else {
            PrevFoldLine::Normal
        };
    }
}

/// Count empty trailing lines immediately following a `BlockChomp::Keep` node in `source`.
fn count_keep_trailing_empty(
    node: TsNode<'_>,
    raw: &str,
    source: SourceText<'_>,
    indent: usize,
) -> usize {
    let Some(after) = source.0.get(node.end_byte()..) else {
        return 0_usize;
    };
    let mut rem = if raw.ends_with('\n') {
        after
    } else if let Some(rest) = after.strip_prefix("\r\n") {
        rest
    } else if let Some(rest) = after.strip_prefix('\n') {
        rest
    } else {
        return 0_usize;
    };
    let mut extra = 0_usize;
    while let Some((line, next)) = rem.split_once('\n') {
        let trimmed = line.trim_end_matches('\r');
        if trimmed.len() <= indent && trimmed.trim_start_matches(' ').is_empty() {
            extra = extra.saturating_add(1_usize);
            rem = next;
        } else {
            break;
        }
    }
    extra
}

/// Decode a YAML 1.2 literal (`|`) or folded (`>`) block scalar.
fn decode_block_scalar(
    node: TsNode<'_>,
    source: SourceText<'_>,
    tables: &YamlGrammarTables,
) -> String {
    let raw = schemas::node_text(node, source);
    let (header, rest) = match raw.split_once('\n') {
        Some((head, tail)) => (head.trim_end_matches('\r'), tail),
        None => return String::new(),
    };
    let style = if header.starts_with('>') {
        BlockStyle::Folded
    } else {
        BlockStyle::Literal
    };
    let mut chomp = BlockChomp::Clip;
    let mut explicit_indent = BlockIndent::Auto;
    for &byte in header.as_bytes().get(1_usize..).unwrap_or_default() {
        if byte == b'#' {
            break;
        }
        match byte {
            b'-' => chomp = BlockChomp::Strip,
            b'+' => chomp = BlockChomp::Keep,
            b'1'..=b'9' => {
                explicit_indent = BlockIndent::Explicit(usize::from(byte - b'0'));
            }
            _ => {}
        }
    }
    if rest.is_empty() {
        return String::new();
    }
    let lines: Vec<&str> = rest
        .split('\n')
        .map(|line| line.trim_end_matches('\r'))
        .collect();
    let indent = match explicit_indent {
        BlockIndent::Explicit(cols) => enclosing_block_indent(node, tables).saturating_add(cols),
        BlockIndent::Auto => lines
            .iter()
            .find(|line| !line.trim_start_matches(' ').is_empty())
            .map_or(0_usize, |line| {
                line.len()
                    .saturating_sub(line.trim_start_matches(' ').len())
            }),
    };
    let mut stripped: Vec<&str> = lines
        .into_iter()
        .map(|line| {
            let spaces = line
                .len()
                .saturating_sub(line.trim_start_matches(' ').len());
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
        BlockStyle::Folded => fold_block_lines(&stripped, &mut out),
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
            let total_trailing =
                trailing_empty.saturating_add(count_keep_trailing_empty(node, raw, source, indent));
            push_newlines(&mut out, total_trailing);
        }
    }
    out
}

/// Numeric literal facts for YAML 1.2 integer and float scalars.
fn numeric_fact(
    node: TsNode<'_>,
    source: SourceText<'_>,
    tables: &YamlGrammarTables,
    property: SyntaxProperty,
) -> Result<SyntaxValue, FactMiss> {
    let (inner, kind) = unwrap_value_node_with_kind(node, tables)?;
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
