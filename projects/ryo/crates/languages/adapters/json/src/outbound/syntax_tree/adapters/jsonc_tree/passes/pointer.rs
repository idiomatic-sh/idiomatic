//! Lazy RFC 6901 JSON Pointer (`QualifiedName`) resolution for JSON/JSONC trees.

use super::super::schemas;
use super::super::types::{PointerKey, PointerTable};
use crate::domain::nodes::types::Node;
use jsonc_parser::ast::Value;
use jsonc_parser::common::Ranged as _;
use ryo_language::{ByteSpan, Offset};
use std::collections::HashMap;

/// Escape one reference token per RFC 6901 §3 (`~` -> `~0`, `/` -> `~1`).
fn push_rfc6901_segment(base: &str, token: &str) -> Box<str> {
    let mut out = String::with_capacity(base.len().saturating_add(token.len()).saturating_add(1_usize));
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

/// Append a numeric array index segment per RFC 6901 §4.
fn push_index_segment(base: &str, index: usize) -> Box<str> {
    format!("{base}/{index}").into_boxed_str()
}

/// Map a `jsonc_parser::ast::Value` variant to its `Node` kind.
const fn value_kind(value: &Value<'_>) -> Node {
    match value {
        Value::Object(_) => Node::Object,
        Value::Array(_) => Node::Array,
        Value::StringLit(_) => Node::String,
        Value::NumberLit(_) => Node::Number,
        Value::BooleanLit(_) => Node::Boolean,
        Value::NullKeyword(_) => Node::Null,
    }
}

/// Root value presence for RFC 6901 pointer collection.
#[derive(Clone, Copy)]
pub(in super::super) enum RootValue<'a> {
    /// Document contains no top-level value (empty JSONC).
    Empty,
    /// Document contains this root value.
    Present(&'a Value<'a>),
}

/// Build the complete RFC 6901 JSON Pointer table for a parsed JSON document in one linear pass.
pub(in super::super) fn collect_pointers(
    root_value: RootValue<'_>,
    bom: Offset,
    source_len: Offset,
) -> PointerTable {
    let mut by_node: HashMap<PointerKey, Box<str>> = HashMap::new();
    let root_ptr: Box<str> = "".into();
    drop(by_node.insert(
        PointerKey {
            span: ByteSpan {
                start: Offset::from(0_u32),
                end: source_len,
            },
            kind: Node::JsonText,
        },
        root_ptr.clone(),
    ));
    let RootValue::Present(root) = root_value else {
        return PointerTable { by_node };
    };
    let mut stack: Vec<(&Value<'_>, Box<str>)> = vec![(root, root_ptr)];
    while let Some((value, ptr)) = stack.pop() {
        let span = schemas::range_span(value.range(), bom);
        drop(by_node.insert(
            PointerKey {
                span,
                kind: value_kind(value),
            },
            ptr.clone(),
        ));
        match value {
            Value::Object(obj) => {
                for prop in &obj.properties {
                    let member_ptr = push_rfc6901_segment(&ptr, prop.name.as_str());
                    let member_span = schemas::range_span(prop.range(), bom);
                    let name_span = schemas::range_span(prop.name.range(), bom);
                    drop(by_node.insert(
                        PointerKey {
                            span: member_span,
                            kind: Node::Member,
                        },
                        member_ptr.clone(),
                    ));
                    drop(by_node.insert(
                        PointerKey {
                            span: name_span,
                            kind: Node::String,
                        },
                        member_ptr.clone(),
                    ));
                    stack.push((&prop.value, member_ptr));
                }
            }
            Value::Array(arr) => {
                for (index, elem) in arr.elements.iter().enumerate() {
                    let elem_ptr = push_index_segment(&ptr, index);
                    stack.push((elem, elem_ptr));
                }
            }
            Value::StringLit(_)
            | Value::NumberLit(_)
            | Value::BooleanLit(_)
            | Value::NullKeyword(_) => {}
        }
    }
    PointerTable { by_node }
}
