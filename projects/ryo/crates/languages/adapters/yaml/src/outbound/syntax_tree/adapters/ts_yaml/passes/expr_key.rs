//! Position-independent canonical YAML expression-key serialization.

use super::super::schemas;
use super::super::types::{FactMiss, MappedNode, ScalarText, SourceText, YamlGrammarTables};
use super::facts;
use crate::domain::nodes::types::Node;
use ryo_language::walk::concepts::syntax_stream::schema::{ExpressionKey, SyntaxValue};
use tree_sitter::Node as TsNode;

/// Position-independent canonical YAML value key for `ExpressionKey` comparison.
pub(super) fn expression_key(
    node: TsNode<'_>,
    source: SourceText<'_>,
    tables: &YamlGrammarTables,
) -> Result<SyntaxValue, FactMiss> {
    let mut buf = String::with_capacity(32_usize);
    write_canonical_yaml(node, source, tables, &mut buf);
    if buf.is_empty() {
        return Err(FactMiss::Inapplicable);
    }
    Ok(SyntaxValue::Expression(ExpressionKey {
        shape: buf.into_boxed_str(),
        literals: Vec::new().into_boxed_slice(),
    }))
}

/// One pending work item for iterative canonical YAML serialization.
enum CanonicalStep<'a> {
    /// Serialize a YAML AST node.
    Node(TsNode<'a>),
    /// Emit a literal delimiter or null marker.
    Literal(&'static str),
    /// Emit a quoted mapping key followed by `:`.
    Key(ScalarText<'a>),
}

/// Result of locating the first mapped child of a YAML sequence item.
enum FirstKnownChild<'a> {
    /// Found a mapped child node.
    Found(TsNode<'a>),
    /// No mapped child exists.
    Empty,
}

/// Find the first child of `node` that maps to a known YAML `Node` kind.
fn first_known_child<'a>(node: TsNode<'a>, tables: &YamlGrammarTables) -> FirstKnownChild<'a> {
    if let Some(first) = node.named_child(0_u32)
        && matches!(schemas::kind_of(first, tables), MappedNode::Known(_))
    {
        return FirstKnownChild::Found(first);
    }
    let mut cursor = node.walk();
    if cursor.goto_first_child() {
        loop {
            let child = cursor.node();
            if matches!(schemas::kind_of(child, tables), MappedNode::Known(_)) {
                return FirstKnownChild::Found(child);
            }
            if !cursor.goto_next_sibling() {
                break;
            }
        }
    }
    FirstKnownChild::Empty
}

/// Push canonical serialization steps for a YAML sequence onto `stack`.
fn push_sequence_steps<'a>(
    node: TsNode<'a>,
    tables: &YamlGrammarTables,
    stack: &mut Vec<CanonicalStep<'a>>,
) {
    let mut items = Vec::new();
    let mut cursor = node.walk();
    if cursor.goto_first_child() {
        loop {
            let child = cursor.node();
            if matches!(schemas::kind_of(child, tables), MappedNode::Known(_)) {
                items.push(child);
            }
            if !cursor.goto_next_sibling() {
                break;
            }
        }
    }
    stack.push(CanonicalStep::Literal("]"));
    for (idx, child) in items.into_iter().enumerate().rev() {
        stack.push(CanonicalStep::Node(child));
        if idx > 0_usize {
            stack.push(CanonicalStep::Literal(","));
        }
    }
}

/// Push canonical serialization steps for a YAML mapping (sorted by decoded key) onto `stack`.
fn push_mapping_steps<'a>(
    node: TsNode<'a>,
    source: SourceText<'a>,
    tables: &YamlGrammarTables,
    stack: &mut Vec<CanonicalStep<'a>>,
) {
    let mut entries: Vec<(ScalarText<'a>, usize, TsNode<'a>)> = Vec::new();
    let mut cursor = node.walk();
    if cursor.goto_first_child() {
        loop {
            let child = cursor.node();
            if let MappedNode::Known(Node::BlockMappingPair | Node::FlowPair) =
                schemas::kind_of(child, tables)
            {
                entries.push((
                    pair_key_text(child, source, tables),
                    child.start_byte(),
                    child,
                ));
            }
            if !cursor.goto_next_sibling() {
                break;
            }
        }
    }
    entries.sort_unstable_by(|lhs, rhs| {
        lhs.0
            .as_str()
            .cmp(rhs.0.as_str())
            .then_with(|| lhs.1.cmp(&rhs.1))
    });
    stack.push(CanonicalStep::Literal("}"));
    for (idx, (key_text, _, pair_node)) in entries.into_iter().enumerate().rev() {
        if let Some(val_node) = pair_node.child_by_field_id(tables.value_field_id) {
            stack.push(CanonicalStep::Node(val_node));
        } else {
            stack.push(CanonicalStep::Literal("null"));
        }
        stack.push(CanonicalStep::Key(key_text));
        if idx > 0_usize {
            stack.push(CanonicalStep::Literal(","));
        }
    }
}

/// Append `text` folded to ASCII lowercase without allocating an intermediate `String`.
fn push_ascii_lowercase(text: &str, out: &mut String) {
    for ch in text.chars() {
        out.push(ch.to_ascii_lowercase());
    }
}

/// Append a canonical representation of a YAML node into `out` iteratively.
fn write_canonical_yaml(
    root: TsNode<'_>,
    source: SourceText<'_>,
    tables: &YamlGrammarTables,
    out: &mut String,
) {
    let mut stack = vec![CanonicalStep::Node(root)];
    while let Some(step) = stack.pop() {
        match step {
            CanonicalStep::Literal(text) => out.push_str(text),
            CanonicalStep::Key(key_text) => {
                write_quoted(key_text.as_str(), out);
                out.push(':');
            }
            CanonicalStep::Node(node) => {
                let Ok((inner, kind)) = facts::unwrap_value_node_with_kind(node, tables) else {
                    continue;
                };
                match kind {
                    Node::BlockSequenceItem => match first_known_child(inner, tables) {
                        FirstKnownChild::Found(child) => stack.push(CanonicalStep::Node(child)),
                        FirstKnownChild::Empty => out.push_str("null"),
                    },
                    Node::DoubleQuoteScalar
                    | Node::SingleQuoteScalar
                    | Node::BlockScalar
                    | Node::StringScalar
                    | Node::TimestampScalar
                    | Node::PlainScalar => {
                        if let Ok(decoded) = facts::decode_scalar(inner, source, tables) {
                            write_quoted(decoded.as_str(), out);
                        }
                    }
                    Node::IntegerScalar | Node::FloatScalar => {
                        out.push_str("n:");
                        out.push_str(schemas::node_text(inner, source).trim());
                    }
                    Node::BooleanScalar => {
                        let raw = schemas::node_text(inner, source).trim();
                        if raw.eq_ignore_ascii_case("true") {
                            out.push_str("b:true");
                        } else if raw.eq_ignore_ascii_case("false") {
                            out.push_str("b:false");
                        } else {
                            out.push_str("b:");
                            push_ascii_lowercase(raw, out);
                        }
                    }
                    Node::NullScalar => out.push_str("null"),
                    Node::BlockSequence | Node::FlowSequence => {
                        out.push('[');
                        push_sequence_steps(inner, tables, &mut stack);
                    }
                    Node::BlockMapping | Node::FlowMapping => {
                        out.push('{');
                        push_mapping_steps(inner, source, tables, &mut stack);
                    }
                    Node::BlockMappingPair | Node::FlowPair => {
                        let key_text = pair_key_text(inner, source, tables);
                        write_quoted(key_text.as_str(), out);
                        out.push(':');
                        if let Some(val_node) = inner.child_by_field_id(tables.value_field_id) {
                            stack.push(CanonicalStep::Node(val_node));
                        } else {
                            out.push_str("null");
                        }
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
        }
    }
}

/// Decode a mapping pair's key scalar text, defaulting to empty text on missing/non-scalar keys.
fn pair_key_text<'a>(
    pair: TsNode<'_>,
    source: SourceText<'a>,
    tables: &YamlGrammarTables,
) -> ScalarText<'a> {
    match pair.child_by_field_id(tables.key_field_id) {
        Some(key_n) => match facts::decode_scalar(key_n, source, tables) {
            Ok(val) => val,
            Err(FactMiss::Inapplicable | FactMiss::Overflow) => ScalarText::Borrowed(""),
        },
        None => ScalarText::Borrowed(""),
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
