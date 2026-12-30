//! Pure node-local TOML literal, static-name, numeric, and expression-key facts.

use super::super::constants::{
    BOOL_FALSE_KEY, BOOL_TRUE_KEY, CLOSE_BRACE_TEXT, CLOSE_BRACKET_TEXT, COMMA_TEXT,
    DATETIME_KEY_PREFIX, DECIMAL_RADIX, EMPTY_TEXT, ESC_BACKSLASH, ESC_CR, ESC_NEWLINE, ESC_QUOTE,
    ESC_TAB, FLOAT_KEY_PREFIX, KEY_PREFIX, LIT_FALSE, LIT_TRUE,
};
use super::super::schemas;
use super::super::types::{
    AstNode, AstNodeLookup, BoolValue, FactMiss, NodeDetail, NodeLink, SourceText, StringForm,
    TomlEntryIdx, TomlKeyPos, TomlNodeId, TomlPunct, TomlText, TomlTextBuf, TomlTreeArena,
};
use crate::domain::nodes::types::Node;
use core::fmt::Write as _;
use ryo_language::walk::concepts::syntax_stream::schema::{
    ExpressionKey, FloatOrderValue, SignedIntOrder, SyntaxValue,
};
use ryo_language::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers,
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxPropertyMask,
};
use ryo_language::{Offset, SyntaxProperty};

/// Immutable capability contract for the canonical TOML adapter.
pub(in super::super) fn capabilities() -> ProviderCapabilities {
    let supported_properties = SyntaxPropertyMask::ALL
        - SyntaxProperty::NumericSuffix
        - SyntaxProperty::NumericExact
        - SyntaxProperty::RangeStart
        - SyntaxProperty::RangeEnd
        - SyntaxProperty::DecorationTarget
        - SyntaxProperty::DecorationArguments
        - SyntaxProperty::DecorationItem
        - SyntaxProperty::BindingId
        - SyntaxProperty::BindingKind
        - SyntaxProperty::BindingState
        - SyntaxProperty::BindingAccess
        - SyntaxProperty::BindingReads
        - SyntaxProperty::BindingWrites
        - SyntaxProperty::BindingDepth
        - SyntaxProperty::BindingValueReads
        - SyntaxProperty::BindingDeclaration
        - SyntaxProperty::BindingTarget
        - SyntaxProperty::ConstantKey
        - SyntaxProperty::ScopeId
        - SyntaxProperty::FlowReachable
        - SyntaxProperty::FlowImplicitReturn
        - SyntaxProperty::FlowPath
        - SyntaxProperty::PatternStatus
        - SyntaxProperty::PatternFlags
        - SyntaxProperty::PatternCharacter
        - SyntaxProperty::PatternClass
        - SyntaxProperty::PatternSequence
        - SyntaxProperty::PatternIssue
        - SyntaxProperty::PatternReference;
    ProviderCapabilities {
        supported_properties,
        token_properties: [SyntaxProperty::StaticName].into_iter().collect(),
        static_name_raw_bytes: RawNameNormalization::VerbatimOrBackslashEscaped,
        string_decoded_source: StringDecodedSource::LocalSpan,
        multi_valued_fields: MultiValuedFields::EMPTY,
        escape_introducers: EscapeIntroducers::Backslash,
        binding_target_source: BindingTargetSource::Verbatim,
        scoped_directives: DirectiveSupport::Unsupported,
        binding_root_axis: BindingRootSupport::Unsupported,
    }
}

/// Zero-copy borrowed UTF-8 lookup for direct textual TOML facts when no formatting is required.
#[inline]
pub(in super::super) fn borrowed_text_fact<'a>(
    arena: &'a TomlTreeArena,
    node_id: TomlNodeId,
    source: SourceText<'a>,
    bom: Offset,
    property: SyntaxProperty,
) -> Result<TomlText<'a>, FactMiss> {
    let AstNodeLookup::Found(node) = schemas::node_at(arena, node_id) else {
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
                NodeDetail::Boolean(BoolValue::True) => Ok(TomlText(LIT_TRUE)),
                NodeDetail::Boolean(BoolValue::False) => Ok(TomlText(LIT_FALSE)),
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
    let AstNodeLookup::Found(node) = schemas::node_at(arena, node_id) else {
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
            let mut formatted = TomlTextBuf(String::new());
            schemas::format_key(arena, key_id, &mut formatted);
            Ok(SyntaxValue::Text(formatted.0.into()))
        }
        Node::Key => {
            let mut formatted = TomlTextBuf(String::new());
            schemas::format_key(arena, node_id, &mut formatted);
            Ok(SyntaxValue::Text(formatted.0.into()))
        }
        Node::KeySegment | Node::String => {
            let NodeDetail::String { decoded, .. } = node.detail else {
                return Err(FactMiss::Inapplicable);
            };
            Ok(SyntaxValue::Text(
                schemas::decoded_str(arena, decoded).0.into(),
            ))
        }
        Node::Boolean => {
            let word = match node.detail {
                NodeDetail::Boolean(BoolValue::True) => LIT_TRUE,
                NodeDetail::Boolean(BoolValue::False) => LIT_FALSE,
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
            Ok(SyntaxValue::Text(raw.0.into()))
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
            schemas::decoded_str(arena, decoded).0.into(),
        ));
    }
    if property == SyntaxProperty::StringRaw {
        let is_raw = matches!(form, StringForm::Literal | StringForm::MlLiteral);
        return Ok(SyntaxValue::Number(i64::from(is_raw).into()));
    }
    if property == SyntaxProperty::StringEscaped {
        let is_escaped = matches!(form, StringForm::Basic | StringForm::MlBasic)
            && schemas::raw_source_slice(source, node.span, bom)
                .0
                .contains('\\');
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
                return Ok(SyntaxValue::Text(raw.0.into()));
            }
            if property == SyntaxProperty::NumericFloat {
                return Ok(SyntaxValue::Number(0_i64.into()));
            }
            if property == SyntaxProperty::NumericValue {
                return Ok(SyntaxValue::Number(value.0.into()));
            }
            if property == SyntaxProperty::NumericOrder {
                return Ok(SyntaxValue::from(SignedIntOrder(i128::from(value.0))));
            }
            Err(FactMiss::Inapplicable)
        }
        NodeDetail::Float => {
            if property == SyntaxProperty::NumericRadix {
                return Ok(SyntaxValue::Number(DECIMAL_RADIX.into()));
            }
            if property == SyntaxProperty::NumericDigits {
                return Ok(SyntaxValue::Text(raw.0.into()));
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
fn float_order_key(raw: TomlText<'_>) -> Result<SyntaxValue, FactMiss> {
    let mut cleaned = String::with_capacity(raw.0.len());
    for ch in raw.0.chars() {
        if ch != '_' {
            cleaned.push(ch);
        }
    }
    let parsed = cleaned.parse::<f64>().map_err(|err| {
        debug_assert!(!err.to_string().is_empty(), "parse error must be non-empty");
        FactMiss::Inapplicable
    })?;
    Ok(SyntaxValue::from(FloatOrderValue(parsed)))
}

/// Position-independent canonical TOML structural key for `ExpressionKey` comparison.
fn expression_key(
    arena: &TomlTreeArena,
    node: AstNode,
    node_id: TomlNodeId,
    source: SourceText<'_>,
    bom: Offset,
) -> Result<SyntaxValue, FactMiss> {
    let mut out = TomlTextBuf(String::with_capacity(32_usize));
    write_expression_key(arena, node, node_id, source, bom, &mut out)?;
    Ok(SyntaxValue::Expression(ExpressionKey {
        shape: out.0.into_boxed_str(),
        literals: Vec::new().into_boxed_slice(),
    }))
}

/// Format the canonical TOML structural key for `node` into reusable `out`.
pub(in super::super) fn write_expression_key(
    arena: &TomlTreeArena,
    node: AstNode,
    node_id: TomlNodeId,
    source: SourceText<'_>,
    bom: Offset,
    out: &mut TomlTextBuf,
) -> Result<(), FactMiss> {
    if matches!(node.kind, Node::Document | Node::Table | Node::ArrayTable) {
        return Err(FactMiss::Inapplicable);
    }
    let mut writer = CanonicalWriter {
        arena,
        source,
        bom,
        out,
        key_arena: TomlTextBuf(String::new()),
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
        table_id: TomlNodeId,
        /// Current pair node identifier.
        pair_id: TomlNodeId,
    },
}

/// One pending work item for iterative canonical TOML serialization.
enum CanonicalStep {
    /// Serialize a TOML AST node.
    Node(TomlNodeId),
    /// Emit a literal delimiter.
    Punct(TomlPunct),
    /// Advance through array element siblings in forward source order.
    ArrayNext(TomlNodeId),
    /// Emit one pre-sorted inline-table pair at `idx` belonging to `table_id`.
    InlineTableEmit {
        /// Owning inline-table node identifier.
        table_id: TomlNodeId,
        /// Index into the sorted `CanonicalWriter::entries` slice.
        idx: TomlEntryIdx,
    },
}

/// Sorted inline-table pair entry for deterministic key-order serialization.
#[derive(Clone, Copy)]
struct SortedInlineEntry {
    /// Owning inline-table node id.
    table_id: TomlNodeId,
    /// Inclusive start byte offset in `key_arena`.
    key_start: TomlKeyPos,
    /// Exclusive end byte offset in `key_arena`.
    key_end: TomlKeyPos,
    /// Pair node id for deterministic duplicate tie-breaking.
    pair_id: TomlNodeId,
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
    out: &'out mut TomlTextBuf,
    /// Scratch formatted-key arena holding inline-table pair keys for sorting.
    key_arena: TomlTextBuf,
    /// Sorted entries for all inline tables in the subtree.
    entries: Vec<SortedInlineEntry>,
}

impl CanonicalWriter<'_, '_> {
    /// Emit one leaf TOML node or schedule container expansion steps onto `stack`.
    fn expand_node(&mut self, node_id: TomlNodeId, stack: &mut Vec<CanonicalStep>) {
        let AstNodeLookup::Found(node) = schemas::node_at(self.arena, node_id) else {
            return;
        };
        match node.kind {
            Node::String | Node::KeySegment => {
                if let NodeDetail::String { decoded, .. } = node.detail {
                    let text = schemas::decoded_str(self.arena, decoded);
                    self.out.0.push('"');
                    for ch in text.0.chars() {
                        match ch {
                            '"' => self.out.0.push_str(ESC_QUOTE),
                            '\\' => self.out.0.push_str(ESC_BACKSLASH),
                            '\n' => self.out.0.push_str(ESC_NEWLINE),
                            '\r' => self.out.0.push_str(ESC_CR),
                            '\t' => self.out.0.push_str(ESC_TAB),
                            other => self.out.0.push(other),
                        }
                    }
                    self.out.0.push('"');
                }
            }
            Node::Integer => {
                if let NodeDetail::Integer { value, .. } = node.detail {
                    let res = write!(self.out.0, "i:{}", value.0);
                    debug_assert!(res.is_ok(), "writing to String is infallible");
                }
            }
            Node::Float => {
                self.out.0.push_str(FLOAT_KEY_PREFIX);
                self.out
                    .0
                    .push_str(schemas::raw_source_slice(self.source, node.span, self.bom).0);
            }
            Node::Boolean => match node.detail {
                NodeDetail::Boolean(BoolValue::True) => self.out.0.push_str(BOOL_TRUE_KEY),
                NodeDetail::Boolean(BoolValue::False) => self.out.0.push_str(BOOL_FALSE_KEY),
                NodeDetail::None
                | NodeDetail::String { .. }
                | NodeDetail::Integer { .. }
                | NodeDetail::Float
                | NodeDetail::Datetime => {}
            },
            Node::Datetime => {
                self.out.0.push_str(DATETIME_KEY_PREFIX);
                self.out
                    .0
                    .push_str(schemas::raw_source_slice(self.source, node.span, self.bom).0);
            }
            Node::Key => {
                self.out.0.push_str(KEY_PREFIX);
                schemas::format_key(self.arena, node_id, self.out);
            }
            Node::Pair => {
                if let NodeLink::Node(key_id) = node.key_child {
                    schemas::format_key(self.arena, key_id, self.out);
                }
                self.out.0.push('=');
                if let NodeLink::Node(val_id) = node.value_child {
                    stack.push(CanonicalStep::Node(val_id));
                }
            }
            Node::Array => {
                self.out.0.push('[');
                stack.push(CanonicalStep::Punct(TomlPunct(CLOSE_BRACKET_TEXT)));
                if let NodeLink::Node(first_id) = node.first_child {
                    stack.push(CanonicalStep::ArrayNext(first_id));
                }
            }
            Node::InlineTable => {
                self.out.0.push('{');
                stack.push(CanonicalStep::Punct(TomlPunct(CLOSE_BRACE_TEXT)));
                let start = self
                    .entries
                    .partition_point(|entry| entry.table_id < node_id);
                if self
                    .entries
                    .get(start)
                    .is_some_and(|entry| entry.table_id == node_id)
                {
                    stack.push(CanonicalStep::InlineTableEmit {
                        table_id: node_id,
                        idx: TomlEntryIdx(start),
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
                    let AstNodeLookup::Found(node) = schemas::node_at(self.arena, cur_id) else {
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
                                    table_id: cur_id,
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
                    if let AstNodeLookup::Found(elem) = schemas::node_at(self.arena, elem_id)
                        && let NodeLink::Node(next_id) = elem.next_sibling
                    {
                        scan.push(ScanStep::ArraySeq(next_id));
                    }
                    scan.push(ScanStep::Value(elem_id));
                }
                ScanStep::TablePair { table_id, pair_id } => {
                    if let AstNodeLookup::Found(pair) = schemas::node_at(self.arena, pair_id) {
                        let key_start = TomlKeyPos(self.key_arena.0.len());
                        if let NodeLink::Node(key_id) = pair.key_child {
                            schemas::format_key(self.arena, key_id, &mut self.key_arena);
                        }
                        self.entries.push(SortedInlineEntry {
                            table_id,
                            key_start,
                            key_end: TomlKeyPos(self.key_arena.0.len()),
                            pair_id,
                        });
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
        let keys = self.key_arena.0.as_str();
        self.entries.sort_unstable_by(|lhs, rhs| {
            let mut lhs_key = EMPTY_TEXT;
            if let Some(sub) = keys.get(lhs.key_start.0..lhs.key_end.0) {
                lhs_key = sub;
            }
            let mut rhs_key = EMPTY_TEXT;
            if let Some(sub) = keys.get(rhs.key_start.0..rhs.key_end.0) {
                rhs_key = sub;
            }
            lhs.table_id
                .cmp(&rhs.table_id)
                .then_with(|| lhs_key.cmp(rhs_key))
                .then_with(|| lhs.pair_id.cmp(&rhs.pair_id))
        });
    }

    /// Serialize `root_id` canonically using pre-sorted inline-table entries.
    fn write_node(&mut self, root_id: TomlNodeId) {
        let mut stack = Vec::with_capacity(16_usize);
        stack.push(CanonicalStep::Node(root_id));
        while let Some(step) = stack.pop() {
            match step {
                CanonicalStep::Punct(text) => self.out.0.push_str(text.0),
                CanonicalStep::ArrayNext(elem_id) => {
                    if let AstNodeLookup::Found(elem) = schemas::node_at(self.arena, elem_id)
                        && let NodeLink::Node(next_id) = elem.next_sibling
                    {
                        stack.push(CanonicalStep::ArrayNext(next_id));
                        stack.push(CanonicalStep::Punct(TomlPunct(COMMA_TEXT)));
                    }
                    stack.push(CanonicalStep::Node(elem_id));
                }
                CanonicalStep::InlineTableEmit { table_id, idx } => {
                    if let Some(&entry) = self.entries.get(idx.0) {
                        let next_idx = TomlEntryIdx(idx.0.saturating_add(1_usize));
                        if self
                            .entries
                            .get(next_idx.0)
                            .is_some_and(|next| next.table_id == table_id)
                        {
                            stack.push(CanonicalStep::InlineTableEmit {
                                table_id,
                                idx: next_idx,
                            });
                            stack.push(CanonicalStep::Punct(TomlPunct(COMMA_TEXT)));
                        }
                        stack.push(CanonicalStep::Node(entry.pair_id));
                    }
                }
                CanonicalStep::Node(node_id) => self.expand_node(node_id, &mut stack),
            }
        }
    }
}

/// Cap retained capacity of a reusable TOML text buffer and restore it into `slot`.
#[inline]
pub(in super::super) fn restore_text_buf(mut buf: TomlTextBuf, slot: &mut TomlTextBuf) {
    if buf.0.capacity() > super::super::constants::SCRATCH_RETAIN_BYTES {
        buf.0.clear();
        buf.0
            .shrink_to(super::super::constants::SCRATCH_RETAIN_BYTES);
    }
    if buf.0.capacity() >= slot.0.capacity() {
        slot.0 = buf.0;
    }
}
