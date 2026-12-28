//! Pure node-local TOML literal, static-name, numeric, and expression-key facts.

use super::super::constants::DECIMAL_RADIX;
use super::super::schemas;
use super::super::types::{
    AstNode, BoolValue, FactMiss, NodeDetail, NodeLink, SourceText, StringForm, TomlNodeId,
    TomlTreeArena,
};
use crate::domain::nodes::types::Node;
use core::cell::RefCell;
use core::fmt::Write as _;
use ryo_language::walk::concepts::syntax_stream::schema::{
    ExpressionKey, SyntaxValue, encode_float_order, encode_i128_order,
};
use ryo_language::walk::concepts::syntax_tree::schema::FactBytesMatch;
use ryo_language::{Offset, SyntaxProperty};

/// Maximum retained capacity for per-file `ExpressionKey` scratch buffer.
const EXPR_KEY_SCRATCH_CAP: usize = 4_096_usize;

/// Zero-alloc `with_fact_bytes` path for `SyntaxProperty::ExpressionKey` using a reusable scratch buffer.
pub(in super::super) fn with_expression_key_bytes<R>(
    arena: &TomlTreeArena,
    node_id: TomlNodeId,
    source: SourceText<'_>,
    bom: Offset,
    scratch: &RefCell<String>,
    mut inspect: impl FnMut(&[u8]) -> R,
) -> FactBytesMatch<R> {
    let Some(&node) = arena
        .nodes
        .get(usize::try_from(node_id.0).unwrap_or(0_usize))
    else {
        return FactBytesMatch::Absent;
    };
    let mut buf = {
        let mut slot = scratch.borrow_mut();
        core::mem::take(&mut *slot)
    };
    buf.clear();
    let outcome = match write_expression_key(arena, node, node_id, source, bom, &mut buf) {
        Ok(()) => FactBytesMatch::Found(inspect(buf.as_bytes())),
        Err(_) => FactBytesMatch::Absent,
    };
    if buf.capacity() > EXPR_KEY_SCRATCH_CAP {
        buf.clear();
        buf.shrink_to(EXPR_KEY_SCRATCH_CAP);
    }
    let mut slot = scratch.borrow_mut();
    if buf.capacity() >= slot.capacity() {
        *slot = buf;
    }
    outcome
}

/// Zero-copy borrowed UTF-8 lookup for direct textual TOML facts when no formatting is required.
#[inline]
pub(in super::super) fn borrowed_text_fact<'a>(
    arena: &'a TomlTreeArena,
    node_id: TomlNodeId,
    source: SourceText<'a>,
    bom: Offset,
    property: SyntaxProperty,
) -> Result<&'a str, FactMiss> {
    let Some(node) = arena
        .nodes
        .get(usize::try_from(node_id.0).unwrap_or(0_usize))
    else {
        return Err(FactMiss::Inapplicable);
    };
    match property {
        SyntaxProperty::StaticName => match node.kind {
            Node::KeySegment | Node::String => {
                let NodeDetail::String { decoded, .. } = node.detail else {
                    return Err(FactMiss::Inapplicable);
                };
                Ok(schemas::decoded_str(arena, decoded))
            }
            Node::Boolean => match node.detail {
                NodeDetail::Boolean(BoolValue::True) => Ok("true"),
                NodeDetail::Boolean(BoolValue::False) => Ok("false"),
                NodeDetail::None
                | NodeDetail::String { .. }
                | NodeDetail::Integer { .. }
                | NodeDetail::Float
                | NodeDetail::Datetime => Err(FactMiss::Inapplicable),
            },
            Node::Integer | Node::Float | Node::Datetime => {
                Ok(schemas::raw_source_slice(source, node.span, bom))
            }
            Node::Document
            | Node::Table
            | Node::ArrayTable
            | Node::Pair
            | Node::Key
            | Node::Array
            | Node::InlineTable => Err(FactMiss::Inapplicable),
        },
        SyntaxProperty::StringDecoded => {
            if !matches!(node.kind, Node::String | Node::KeySegment) {
                return Err(FactMiss::Inapplicable);
            }
            let NodeDetail::String { decoded, .. } = node.detail else {
                return Err(FactMiss::Inapplicable);
            };
            Ok(schemas::decoded_str(arena, decoded))
        }
        SyntaxProperty::NumericDigits => {
            if !matches!(node.kind, Node::Integer | Node::Float) {
                return Err(FactMiss::Inapplicable);
            }
            Ok(schemas::raw_source_slice(source, node.span, bom))
        }
        SyntaxProperty::ExpressionKey
        | SyntaxProperty::ExpressionPure
        | SyntaxProperty::NumericRadix
        | SyntaxProperty::NumericValue
        | SyntaxProperty::NumericSuffix
        | SyntaxProperty::NumericFloat
        | SyntaxProperty::RangeStart
        | SyntaxProperty::NumericOrder
        | SyntaxProperty::RangeEnd
        | SyntaxProperty::QualifiedName
        | SyntaxProperty::NumericExact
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
        | SyntaxProperty::ScopeId
        | SyntaxProperty::FlowReachable
        | SyntaxProperty::FlowImplicitReturn
        | SyntaxProperty::PatternStatus
        | SyntaxProperty::PatternFlags
        | SyntaxProperty::PatternCharacter
        | SyntaxProperty::PatternClass
        | SyntaxProperty::BindingDepth
        | SyntaxProperty::BindingValueReads
        | SyntaxProperty::BindingDeclaration
        | SyntaxProperty::FlowPath
        | SyntaxProperty::PatternSequence
        | SyntaxProperty::PatternIssue
        | SyntaxProperty::PatternReference
        | SyntaxProperty::BindingTarget
        | SyntaxProperty::ConstantKey => Err(FactMiss::Inapplicable),
    }
}

/// Resolve node-local TOML syntax facts directly from `arena`.
pub(in super::super) fn node_local_fact(
    arena: &TomlTreeArena,
    node_id: TomlNodeId,
    source: SourceText<'_>,
    bom: Offset,
    property: SyntaxProperty,
) -> Result<SyntaxValue, FactMiss> {
    let Some(node) = arena
        .nodes
        .get(usize::try_from(node_id.0).unwrap_or(0_usize))
    else {
        return Err(FactMiss::Inapplicable);
    };
    match property {
        SyntaxProperty::StaticName => static_name(arena, *node, node_id, source, bom),
        SyntaxProperty::StringDecoded
        | SyntaxProperty::StringRaw
        | SyntaxProperty::StringEscaped => string_fact(arena, *node, source, bom, property),
        SyntaxProperty::NumericValue
        | SyntaxProperty::NumericRadix
        | SyntaxProperty::NumericDigits
        | SyntaxProperty::NumericFloat
        | SyntaxProperty::NumericOrder => numeric_fact(*node, source, bom, property),
        SyntaxProperty::ExpressionKey => expression_key(arena, *node, node_id, source, bom),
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

/// Static spelling of a TOML key, pair, table header, or scalar literal.
fn static_name(
    arena: &TomlTreeArena,
    node: AstNode,
    node_id: TomlNodeId,
    source: SourceText<'_>,
    bom: Offset,
) -> Result<SyntaxValue, FactMiss> {
    match node.kind {
        Node::Table | Node::ArrayTable | Node::Pair => {
            let NodeLink::Node(key_id) = node.key_child else {
                return Err(FactMiss::Inapplicable);
            };
            let mut formatted = String::new();
            schemas::format_key(arena, key_id, &mut formatted);
            Ok(SyntaxValue::Text(formatted.into()))
        }
        Node::Key => {
            let mut formatted = String::new();
            schemas::format_key(arena, node_id, &mut formatted);
            Ok(SyntaxValue::Text(formatted.into()))
        }
        Node::KeySegment | Node::String => {
            let NodeDetail::String { decoded, .. } = node.detail else {
                return Err(FactMiss::Inapplicable);
            };
            Ok(SyntaxValue::Text(
                schemas::decoded_str(arena, decoded).into(),
            ))
        }
        Node::Boolean => {
            let word = match node.detail {
                NodeDetail::Boolean(BoolValue::True) => "true",
                NodeDetail::Boolean(BoolValue::False) => "false",
                NodeDetail::None
                | NodeDetail::String { .. }
                | NodeDetail::Integer { .. }
                | NodeDetail::Float
                | NodeDetail::Datetime => return Err(FactMiss::Inapplicable),
            };
            Ok(SyntaxValue::Text(word.into()))
        }
        Node::Integer | Node::Float | Node::Datetime => {
            let raw = schemas::raw_source_slice(source, node.span, bom);
            Ok(SyntaxValue::Text(raw.into()))
        }
        Node::Document | Node::Array | Node::InlineTable => Err(FactMiss::Inapplicable),
    }
}

/// Decoded, raw-literal, or escaped facts for TOML strings and key segments.
fn string_fact(
    arena: &TomlTreeArena,
    node: AstNode,
    source: SourceText<'_>,
    bom: Offset,
    property: SyntaxProperty,
) -> Result<SyntaxValue, FactMiss> {
    let NodeDetail::String { form, decoded } = node.detail else {
        return Err(FactMiss::Inapplicable);
    };
    if property == SyntaxProperty::StringDecoded {
        return Ok(SyntaxValue::Text(
            schemas::decoded_str(arena, decoded).into(),
        ));
    }
    if property == SyntaxProperty::StringRaw {
        let is_raw = matches!(form, StringForm::Literal | StringForm::MlLiteral);
        return Ok(SyntaxValue::Number(i64::from(is_raw).into()));
    }
    if property == SyntaxProperty::StringEscaped {
        let is_escaped = matches!(form, StringForm::Basic | StringForm::MlBasic)
            && schemas::raw_source_slice(source, node.span, bom).contains('\\');
        return Ok(SyntaxValue::Number(i64::from(is_escaped).into()));
    }
    Err(FactMiss::Inapplicable)
}

/// Numeric literal facts for TOML integer and floating-point literals.
fn numeric_fact(
    node: AstNode,
    source: SourceText<'_>,
    bom: Offset,
    property: SyntaxProperty,
) -> Result<SyntaxValue, FactMiss> {
    let raw = schemas::raw_source_slice(source, node.span, bom);
    match node.detail {
        NodeDetail::Integer { radix, value } => {
            if property == SyntaxProperty::NumericRadix {
                return Ok(SyntaxValue::Number(i64::from(radix).into()));
            }
            if property == SyntaxProperty::NumericDigits {
                return Ok(SyntaxValue::Text(raw.into()));
            }
            if property == SyntaxProperty::NumericFloat {
                return Ok(SyntaxValue::Number(0_i64.into()));
            }
            if property == SyntaxProperty::NumericValue {
                return Ok(SyntaxValue::Number(value.into()));
            }
            if property == SyntaxProperty::NumericOrder {
                return Ok(encode_i128_order(i128::from(value)));
            }
            Err(FactMiss::Inapplicable)
        }
        NodeDetail::Float => {
            if property == SyntaxProperty::NumericRadix {
                return Ok(SyntaxValue::Number(DECIMAL_RADIX.into()));
            }
            if property == SyntaxProperty::NumericDigits {
                return Ok(SyntaxValue::Text(raw.into()));
            }
            if property == SyntaxProperty::NumericFloat {
                return Ok(SyntaxValue::Number(1_i64.into()));
            }
            if property == SyntaxProperty::NumericOrder {
                return float_order_key(raw);
            }
            Err(FactMiss::Inapplicable)
        }
        NodeDetail::None
        | NodeDetail::String { .. }
        | NodeDetail::Boolean(_)
        | NodeDetail::Datetime => Err(FactMiss::Inapplicable),
    }
}

/// Build a lexicographically sortable IEEE-754 key for a TOML float literal.
fn float_order_key(raw: &str) -> Result<SyntaxValue, FactMiss> {
    let mut cleaned = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch != '_' {
            cleaned.push(ch);
        }
    }
    let parsed = cleaned.parse::<f64>().map_err(|err| {
        debug_assert!(!err.to_string().is_empty(), "parse error must be non-empty");
        FactMiss::Inapplicable
    })?;
    Ok(encode_float_order(parsed))
}

/// Position-independent canonical TOML structural key for `ExpressionKey` comparison.
fn expression_key(
    arena: &TomlTreeArena,
    node: AstNode,
    node_id: TomlNodeId,
    source: SourceText<'_>,
    bom: Offset,
) -> Result<SyntaxValue, FactMiss> {
    let mut out = String::with_capacity(32_usize);
    write_expression_key(arena, node, node_id, source, bom, &mut out)?;
    Ok(SyntaxValue::Expression(ExpressionKey {
        shape: out.into_boxed_str(),
        literals: Vec::new().into_boxed_slice(),
    }))
}

/// Format the canonical TOML structural key for `node` into `out`.
fn write_expression_key(
    arena: &TomlTreeArena,
    node: AstNode,
    node_id: TomlNodeId,
    source: SourceText<'_>,
    bom: Offset,
    out: &mut String,
) -> Result<(), FactMiss> {
    if matches!(node.kind, Node::Document | Node::Table | Node::ArrayTable) {
        return Err(FactMiss::Inapplicable);
    }
    let mut writer = CanonicalWriter {
        arena,
        source,
        bom,
        out,
        key_arena: String::new(),
        entries: Vec::new(),
    };
    writer.collect_and_sort_tables(node_id);
    writer.write_node(node_id);
    Ok(())
}

/// One pending work item for pre-collecting inline-table pairs in a TOML subtree.
enum ScanStep {
    /// Inspect one value node for nested arrays or inline tables.
    Value(TomlNodeId),
    /// Walk array element siblings in source order.
    ArraySeq(TomlNodeId),
    /// Collect one pair belonging to `table_id` and continue through its siblings and value.
    TablePair {
        /// Owning inline-table node identifier.
        table_id: u32,
        /// Current pair node identifier.
        pair_id: TomlNodeId,
    },
}

/// One pending work item for iterative canonical TOML serialization.
enum CanonicalStep {
    /// Serialize a TOML AST node.
    Node(TomlNodeId),
    /// Emit a literal delimiter.
    Punct(&'static str),
    /// Advance through array element siblings in forward source order.
    ArrayNext(TomlNodeId),
    /// Emit one pre-sorted inline-table pair at `idx` belonging to `table_id`.
    InlineTableEmit {
        /// Owning inline-table node identifier.
        table_id: u32,
        /// Index into the sorted `CanonicalWriter::entries` slice.
        idx: usize,
    },
}

/// Reusable state for two-phase flat canonical TOML expression-key serialization.
struct CanonicalWriter<'a, 'out> {
    /// Borrowed TOML AST arena.
    arena: &'a TomlTreeArena,
    /// Borrowed TOML source text.
    source: SourceText<'a>,
    /// Leading BOM byte shift.
    bom: Offset,
    /// Accumulated canonical expression-key buffer.
    out: &'out mut String,
    /// Scratch formatted-key arena holding inline-table pair keys for sorting.
    key_arena: String,
    /// Sorted `(table_id, key_start, key_end, pair_id)` entries for all inline tables in the subtree.
    entries: Vec<(u32, usize, usize, TomlNodeId)>,
}

impl CanonicalWriter<'_, '_> {
    /// Emit one leaf TOML node or schedule container expansion steps onto `stack`.
    fn expand_node(&mut self, node_id: TomlNodeId, stack: &mut Vec<CanonicalStep>) {
        let Some(node) = self
            .arena
            .nodes
            .get(usize::try_from(node_id.0).unwrap_or(0_usize))
        else {
            return;
        };
        match node.kind {
            Node::String | Node::KeySegment => {
                if let NodeDetail::String { decoded, .. } = node.detail {
                    let text = schemas::decoded_str(self.arena, decoded);
                    self.out.push('"');
                    for ch in text.chars() {
                        match ch {
                            '"' => self.out.push_str("\\\""),
                            '\\' => self.out.push_str("\\\\"),
                            '\n' => self.out.push_str("\\n"),
                            '\r' => self.out.push_str("\\r"),
                            '\t' => self.out.push_str("\\t"),
                            other => self.out.push(other),
                        }
                    }
                    self.out.push('"');
                }
            }
            Node::Integer => {
                if let NodeDetail::Integer { value, .. } = node.detail {
                    let res = write!(self.out, "i:{value}");
                    debug_assert!(res.is_ok(), "writing to String is infallible");
                }
            }
            Node::Float => {
                self.out.push_str("f:");
                self.out
                    .push_str(schemas::raw_source_slice(self.source, node.span, self.bom));
            }
            Node::Boolean => match node.detail {
                NodeDetail::Boolean(BoolValue::True) => self.out.push_str("b:true"),
                NodeDetail::Boolean(BoolValue::False) => self.out.push_str("b:false"),
                NodeDetail::None
                | NodeDetail::String { .. }
                | NodeDetail::Integer { .. }
                | NodeDetail::Float
                | NodeDetail::Datetime => {}
            },
            Node::Datetime => {
                self.out.push_str("d:");
                self.out
                    .push_str(schemas::raw_source_slice(self.source, node.span, self.bom));
            }
            Node::Key => {
                self.out.push_str("k:");
                schemas::format_key(self.arena, node_id, self.out);
            }
            Node::Pair => {
                if let NodeLink::Node(key_id) = node.key_child {
                    schemas::format_key(self.arena, key_id, self.out);
                }
                self.out.push('=');
                if let NodeLink::Node(val_id) = node.value_child {
                    stack.push(CanonicalStep::Node(val_id));
                }
            }
            Node::Array => {
                self.out.push('[');
                stack.push(CanonicalStep::Punct("]"));
                if let NodeLink::Node(first_id) = node.first_child {
                    stack.push(CanonicalStep::ArrayNext(first_id));
                }
            }
            Node::InlineTable => {
                self.out.push('{');
                stack.push(CanonicalStep::Punct("}"));
                let start = self.entries.partition_point(|entry| entry.0 < node_id.0);
                if self
                    .entries
                    .get(start)
                    .is_some_and(|entry| entry.0 == node_id.0)
                {
                    stack.push(CanonicalStep::InlineTableEmit {
                        table_id: node_id.0,
                        idx: start,
                    });
                }
            }
            Node::Document | Node::Table | Node::ArrayTable => {}
        }
    }

    /// Pre-collect and canonically sort all inline-table pairs within `root_id`.
    fn collect_and_sort_tables(&mut self, root_id: TomlNodeId) {
        let mut scan = Vec::with_capacity(16_usize);
        scan.push(ScanStep::Value(root_id));
        while let Some(step) = scan.pop() {
            match step {
                ScanStep::Value(cur_id) => {
                    let Some(node) = self
                        .arena
                        .nodes
                        .get(usize::try_from(cur_id.0).unwrap_or(0_usize))
                    else {
                        continue;
                    };
                    match node.kind {
                        Node::Pair => {
                            if let NodeLink::Node(val_id) = node.value_child {
                                scan.push(ScanStep::Value(val_id));
                            }
                        }
                        Node::Array => {
                            if let NodeLink::Node(first_id) = node.first_child {
                                scan.push(ScanStep::ArraySeq(first_id));
                            }
                        }
                        Node::InlineTable => {
                            if let NodeLink::Node(first_id) = node.first_child {
                                scan.push(ScanStep::TablePair {
                                    table_id: cur_id.0,
                                    pair_id: first_id,
                                });
                            }
                        }
                        Node::Document
                        | Node::Table
                        | Node::ArrayTable
                        | Node::Key
                        | Node::KeySegment
                        | Node::String
                        | Node::Integer
                        | Node::Float
                        | Node::Boolean
                        | Node::Datetime => {}
                    }
                }
                ScanStep::ArraySeq(elem_id) => {
                    if let Some(elem) = self
                        .arena
                        .nodes
                        .get(usize::try_from(elem_id.0).unwrap_or(0_usize))
                        && let NodeLink::Node(next_id) = elem.next_sibling
                    {
                        scan.push(ScanStep::ArraySeq(next_id));
                    }
                    scan.push(ScanStep::Value(elem_id));
                }
                ScanStep::TablePair { table_id, pair_id } => {
                    if let Some(pair) = self
                        .arena
                        .nodes
                        .get(usize::try_from(pair_id.0).unwrap_or(0_usize))
                    {
                        let key_start = self.key_arena.len();
                        if let NodeLink::Node(key_id) = pair.key_child {
                            schemas::format_key(self.arena, key_id, &mut self.key_arena);
                        }
                        self.entries
                            .push((table_id, key_start, self.key_arena.len(), pair_id));
                        if let NodeLink::Node(next_id) = pair.next_sibling {
                            scan.push(ScanStep::TablePair {
                                table_id,
                                pair_id: next_id,
                            });
                        }
                        if let NodeLink::Node(val_id) = pair.value_child {
                            scan.push(ScanStep::Value(val_id));
                        }
                    }
                }
            }
        }
        let keys = self.key_arena.as_str();
        self.entries.sort_unstable_by(|lhs, rhs| {
            let mut lhs_key = "";
            if let Some(sub) = keys.get(lhs.1..lhs.2) {
                lhs_key = sub;
            }
            let mut rhs_key = "";
            if let Some(sub) = keys.get(rhs.1..rhs.2) {
                rhs_key = sub;
            }
            lhs.0
                .cmp(&rhs.0)
                .then_with(|| lhs_key.cmp(rhs_key))
                .then_with(|| lhs.3.0.cmp(&rhs.3.0))
        });
    }

    /// Serialize `root_id` canonically using pre-sorted inline-table entries.
    fn write_node(&mut self, root_id: TomlNodeId) {
        let mut stack = Vec::with_capacity(16_usize);
        stack.push(CanonicalStep::Node(root_id));
        while let Some(step) = stack.pop() {
            match step {
                CanonicalStep::Punct(text) => self.out.push_str(text),
                CanonicalStep::ArrayNext(elem_id) => {
                    if let Some(elem) = self
                        .arena
                        .nodes
                        .get(usize::try_from(elem_id.0).unwrap_or(0_usize))
                        && let NodeLink::Node(next_id) = elem.next_sibling
                    {
                        stack.push(CanonicalStep::ArrayNext(next_id));
                        stack.push(CanonicalStep::Punct(","));
                    }
                    stack.push(CanonicalStep::Node(elem_id));
                }
                CanonicalStep::InlineTableEmit { table_id, idx } => {
                    if let Some(&(_, _, _, pair_id)) = self.entries.get(idx) {
                        let next_idx = idx.saturating_add(1_usize);
                        if self
                            .entries
                            .get(next_idx)
                            .is_some_and(|entry| entry.0 == table_id)
                        {
                            stack.push(CanonicalStep::InlineTableEmit {
                                table_id,
                                idx: next_idx,
                            });
                            stack.push(CanonicalStep::Punct(","));
                        }
                        stack.push(CanonicalStep::Node(pair_id));
                    }
                }
                CanonicalStep::Node(node_id) => self.expand_node(node_id, &mut stack),
            }
        }
    }
}
