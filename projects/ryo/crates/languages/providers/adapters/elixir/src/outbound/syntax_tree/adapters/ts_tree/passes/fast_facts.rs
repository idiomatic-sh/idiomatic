//! Zero-copy fast-path fact dispatch for `ExTreeReader::with_fact_bytes`.

use super::super::types::{ExFactMiss, ExNameText, ExNode, ExSlice, ExSourceText};
use super::facts;
use ryo_language::SyntaxProperty;
use ryo_parser::FlatNode;
use ryo_parser_elixir::{ElixirField, ElixirNodeKind, ElixirOperator};

/// Fast-path result for zero-copy local text properties in `with_fact_bytes`.
pub(in super::super) enum FastFactText<'ast> {
    /// Static name (borrowed or normalized).
    Name(ExNameText<'ast>),
    /// Borrowed raw source slice.
    Slice(ExSlice<'ast>),
    /// Property is handled by this fast path and absent on this node.
    Absent,
    /// Delegate to `ExpressionKey`, `QualifiedName`, or general `fact()`.
    Delegate,
}

/// Dispatch `StaticName`, `StringRaw`, and `NumericDigits` lookups for `with_fact_bytes`.
#[inline]
pub(in super::super) fn fast_fact_text<'ast>(
    nodes: &[FlatNode<ElixirNodeKind, ElixirField>],
    operators: &[ElixirOperator],
    node: ExNode,
    source: ExSourceText<'ast>,
    property: SyntaxProperty,
) -> FastFactText<'ast> {
    if property == SyntaxProperty::StaticName {
        return match facts::static_name_text(nodes, operators, node, source) {
            Ok(text) => FastFactText::Name(text),
            Err(ExFactMiss::Inapplicable | ExFactMiss::Overflow) => FastFactText::Absent,
        };
    }
    let slice_res = if property == SyntaxProperty::StringRaw {
        facts::string_raw_slice(nodes, node, source)
    } else if property == SyntaxProperty::NumericDigits {
        facts::numeric_digits_slice(nodes, node, source)
    } else {
        return FastFactText::Delegate;
    };
    match slice_res {
        Ok(text) => FastFactText::Slice(text),
        Err(ExFactMiss::Inapplicable | ExFactMiss::Overflow) => FastFactText::Absent,
    }
}
