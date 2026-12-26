//! Lazy RFC 6901 JSON Pointer (`QualifiedName`) resolution for YAML 1.2 trees.

use super::super::schemas;
use super::super::types::{
    FactMiss, MappedNode, PointerKey, PointerTable, SourceText, YamlGrammarTables,
};
use super::facts;
use crate::domain::nodes::types::Node;
use ryo_language::Offset;
use std::collections::HashMap;
use tree_sitter::Node as TsNode;

/// Escape one reference token per RFC 6901 §3 (`~` -> `~0`, `/` -> `~1`).
fn push_rfc6901_segment(base: &str, token: &str) -> Box<str> {
    let mut out = String::with_capacity(
        base.len()
            .saturating_add(token.len())
            .saturating_add(1_usize),
    );
    out.push_str(base);
    out.push('/');
    for ch in token.chars() {
        match ch {
            '~' => out.push_str("~0"),
            '/' => out.push_str("~1"),
            other => out.push(other),
        }
    }
    out.into_boxed_str()
}

/// Append a numeric sequence index segment per RFC 6901 §4.
fn push_index_segment(base: &str, index: usize) -> Box<str> {
    format!("{base}/{index}").into_boxed_str()
}

/// Enqueue direct children of transparent wrapper nodes sharing `ptr`.
fn enqueue_transparent<'tree>(
    node: TsNode<'tree>,
    ptr: &str,
    tables: &YamlGrammarTables,
    stack: &mut Vec<(TsNode<'tree>, Box<str>)>,
) {
    let mut cursor = node.walk();
    if cursor.goto_first_child() {
        loop {
            let child = cursor.node();
            if let MappedNode::Known(child_kind) = schemas::kind_of(child, tables)
                && !matches!(
                    child_kind,
                    Node::Anchor
                        | Node::Tag
                        | Node::YamlDirective
                        | Node::TagDirective
                        | Node::ReservedDirective
                )
            {
                stack.push((child, ptr.into()));
            }
            if !cursor.goto_next_sibling() {
                break;
            }
        }
    }
}

/// Enqueue mapping pair children with RFC 6901 escaped key segments appended to `ptr`.
fn enqueue_mapping<'tree>(
    node: TsNode<'tree>,
    ptr: &str,
    source: SourceText<'_>,
    tables: &YamlGrammarTables,
    stack: &mut Vec<(TsNode<'tree>, Box<str>)>,
) {
    let mut cursor = node.walk();
    if cursor.goto_first_child() {
        loop {
            let child = cursor.node();
            if let MappedNode::Known(Node::BlockMappingPair | Node::FlowPair) =
                schemas::kind_of(child, tables)
            {
                let key_text = match child.child_by_field_id(tables.key_field_id) {
                    Some(key_node) => match facts::decode_scalar(key_node, source, tables) {
                        Ok(val) => val.0,
                        Err(FactMiss::Inapplicable | FactMiss::Overflow) => String::new(),
                    },
                    None => String::new(),
                };
                stack.push((child, push_rfc6901_segment(ptr, &key_text)));
            }
            if !cursor.goto_next_sibling() {
                break;
            }
        }
    }
}

/// Enqueue sequence elements with zero-based numeric index segments appended to `ptr`.
fn enqueue_sequence<'tree>(
    node: TsNode<'tree>,
    ptr: &str,
    tables: &YamlGrammarTables,
    stack: &mut Vec<(TsNode<'tree>, Box<str>)>,
) {
    let mut index = 0_usize;
    let mut cursor = node.walk();
    if cursor.goto_first_child() {
        loop {
            let child = cursor.node();
            if let MappedNode::Known(child_kind) = schemas::kind_of(child, tables)
                && !matches!(child_kind, Node::Anchor | Node::Tag)
            {
                let elem_ptr = push_index_segment(ptr, index);
                index = index.saturating_add(1_usize);
                stack.push((child, elem_ptr));
            }
            if !cursor.goto_next_sibling() {
                break;
            }
        }
    }
}

/// Build the complete RFC 6901 JSON Pointer table for a YAML stream in one linear traversal.
pub(in super::super) fn collect_pointers(
    root: TsNode<'_>,
    source: SourceText<'_>,
    bom: Offset,
    source_len: Offset,
    tables: &YamlGrammarTables,
) -> PointerTable {
    let mut by_node: HashMap<PointerKey, Box<str>> = HashMap::new();
    let mut stack: Vec<(TsNode<'_>, Box<str>)> = vec![(root, "".into())];
    while let Some((node, ptr)) = stack.pop() {
        let MappedNode::Known(kind) = schemas::kind_of(node, tables) else {
            continue;
        };
        let span = schemas::node_span(node, bom, source_len);
        drop(by_node.insert(PointerKey { span, kind }, ptr.clone()));
        match kind {
            Node::Stream
            | Node::Document
            | Node::BlockValue
            | Node::FlowValue
            | Node::PlainScalar
            | Node::BlockSequenceItem => enqueue_transparent(node, &ptr, tables, &mut stack),
            Node::BlockMapping | Node::FlowMapping => {
                enqueue_mapping(node, &ptr, source, tables, &mut stack);
            }
            Node::BlockMappingPair | Node::FlowPair => {
                if let Some(key_node) = node.child_by_field_id(tables.key_field_id) {
                    stack.push((key_node, ptr.clone()));
                }
                if let Some(val_node) = node.child_by_field_id(tables.value_field_id) {
                    stack.push((val_node, ptr));
                }
            }
            Node::BlockSequence | Node::FlowSequence => {
                enqueue_sequence(node, &ptr, tables, &mut stack);
            }
            Node::BlockScalar
            | Node::SingleQuoteScalar
            | Node::DoubleQuoteScalar
            | Node::BooleanScalar
            | Node::FloatScalar
            | Node::IntegerScalar
            | Node::NullScalar
            | Node::StringScalar
            | Node::TimestampScalar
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
            | Node::DirectiveParameter => {}
        }
    }
    PointerTable { by_node }
}
