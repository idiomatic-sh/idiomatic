//! Lazy O(depth log N) RFC 6901 JSON Pointer (`QualifiedName`) resolution for JSON/JSONC trees.

use super::super::schemas;
use crate::domain::nodes::types::Node;
use jsonc_parser::ast::Value;
use jsonc_parser::common::Ranged as _;
use ryo_language::{ByteSpan, Offset};
use std::fmt::Write as _;

/// Escape one reference token per RFC 6901 §3 (`~` -> `~0`, `/` -> `~1`) into `out`.
fn push_rfc6901_segment(out: &mut String, token: &str) {
    out.push('/');
    if !token
        .as_bytes()
        .iter()
        .any(|&byte| byte == b'~' || byte == b'/')
    {
        out.push_str(token);
        return;
    }
    for ch in token.chars() {
        match ch {
            '~' => out.push_str("~0"),
            '/' => out.push_str("~1"),
            other => out.push(other),
        }
    }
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

/// Root value presence for RFC 6901 pointer resolution.
#[derive(Clone, Copy)]
pub(in super::super) enum RootValue<'a> {
    /// Document contains no top-level value (empty JSONC).
    Empty,
    /// Document contains this root value.
    Present(&'a Value<'a>),
}

/// Outcome of resolving a single node's RFC 6901 JSON Pointer.
pub(in super::super) enum PointerLookup {
    /// Target node was found with this RFC 6901 pointer.
    Found(String),
    /// Target node does not exist inside the parsed JSON tree.
    Absent,
}

/// Resolve the RFC 6901 JSON Pointer of `(target_span, target_kind)` in O(depth * log N) with zero whole-file map.
pub(in super::super) fn resolve_pointer(
    root_value: RootValue<'_>,
    target_span: ByteSpan,
    target_kind: Node,
    bom: Offset,
    source_len: Offset,
) -> PointerLookup {
    if target_kind == Node::JsonText
        && target_span
            == (ByteSpan {
                start: Offset::from(0_u32),
                end: source_len,
            })
    {
        return PointerLookup::Found(String::new());
    }
    let RootValue::Present(mut cur) = root_value else {
        return PointerLookup::Absent;
    };
    let shift = usize::try_from(u32::from(bom)).unwrap_or(0_usize);
    let target_start = usize::try_from(u32::from(target_span.start))
        .unwrap_or(0_usize)
        .saturating_sub(shift);
    let mut out = String::new();
    loop {
        let cur_span = schemas::range_span(cur.range(), bom);
        if target_kind == value_kind(cur) && cur_span == target_span {
            return PointerLookup::Found(out);
        }
        match cur {
            Value::Object(obj) => {
                let idx = obj
                    .properties
                    .partition_point(|prop| prop.range().end <= target_start);
                let Some(prop) = obj.properties.get(idx) else {
                    return PointerLookup::Absent;
                };
                let prop_span = schemas::range_span(prop.range(), bom);
                if target_span.start < prop_span.start || target_span.end > prop_span.end {
                    return PointerLookup::Absent;
                }
                push_rfc6901_segment(&mut out, prop.name.as_str());
                if target_kind == Node::Member && prop_span == target_span {
                    return PointerLookup::Found(out);
                }
                if target_kind == Node::String
                    && schemas::range_span(prop.name.range(), bom) == target_span
                {
                    return PointerLookup::Found(out);
                }
                cur = &prop.value;
            }
            Value::Array(arr) => {
                let idx = arr
                    .elements
                    .partition_point(|elem| elem.range().end <= target_start);
                let Some(elem) = arr.elements.get(idx) else {
                    return PointerLookup::Absent;
                };
                let elem_span = schemas::range_span(elem.range(), bom);
                if target_span.start < elem_span.start || target_span.end > elem_span.end {
                    return PointerLookup::Absent;
                }
                out.push('/');
                if write!(&mut out, "{idx}").is_err() {
                    return PointerLookup::Absent;
                }
                cur = elem;
            }
            Value::StringLit(_)
            | Value::NumberLit(_)
            | Value::BooleanLit(_)
            | Value::NullKeyword(_) => return PointerLookup::Absent,
        }
    }
}
