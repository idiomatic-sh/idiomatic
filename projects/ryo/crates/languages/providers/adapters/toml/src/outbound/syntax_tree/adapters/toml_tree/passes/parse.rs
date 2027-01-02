//! Event-stream parsing pass populating `TomlTreeArena` directly from `toml_parser`.

use super::super::constants::{EMPTY_TEXT, MAX_NESTING_DEPTH};
use super::super::schemas;
use super::super::types::{
    AstNode, AstNodeLookup, BoolValue, NodeDetail, NodeLink, SourceText, StringForm,
    TableHeaderPhase, TextByteLen, TextSlice, TomlIntValue, TomlNodeId, TomlText, TomlTreeStorage,
};
use crate::domain::fields::types::Field;
use crate::domain::nodes::types::Node;
use ryo_language::{ByteSpan, Flag, Offset};
use toml::value::Datetime;
use toml_parser::decoder::ScalarKind;
use toml_parser::parser::{self, Event, EventKind, RecursionGuard};
use toml_parser::{ParseError, Source, Span};

/// Stateful builder streaming `toml_parser` events directly into `TomlTreeStorage`.
struct ArenaBuilder<'src, 'store> {
    /// Validated UTF-8 TOML source text (after optional BOM).
    source: SourceText<'src>,
    /// Leading BOM byte shift.
    bom: Offset,
    /// Reusable worker storage being populated.
    storage: &'store mut TomlTreeStorage,
    /// Whether the parser is currently inside a table header `[...]` or `[[...]]`.
    phase: TableHeaderPhase,
}

impl ArenaBuilder<'_, '_> {
    /// Current innermost open container node id (`Document` when stack is empty).
    #[inline]
    fn current_parent(&self) -> TomlNodeId {
        self.storage
            .open_stack
            .last()
            .copied()
            .unwrap_or(TomlNodeId(0_u32))
    }

    /// Concrete `Node` kind of the innermost open container.
    #[inline]
    fn top_kind(&self) -> Node {
        let id = self
            .storage
            .open_stack
            .last()
            .copied()
            .unwrap_or(TomlNodeId(0_u32));
        if let AstNodeLookup::Found(node) = schemas::node_at(&self.storage.arena, id) {
            node.kind
        } else {
            Node::Document
        }
    }

    /// Append `storage.decode_buf` into `arena.decoded_text` without cloning and return its handle.
    fn intern_decode_buf(&mut self) -> TextSlice {
        let text = self.storage.decode_buf.0.as_str();
        let start = Offset::from(schemas::usize_to_u32(
            self.storage.arena.decoded_text.0.len(),
        ));
        self.storage.arena.decoded_text.0.push_str(text);
        let len = TextByteLen(schemas::usize_to_u32(text.len()));
        TextSlice { start, len }
    }

    /// Allocate a new AST node and link it as the last direct child of `parent`.
    fn append_node(
        &mut self,
        parent: TomlNodeId,
        kind: Node,
        field: Field,
        span: ByteSpan,
        detail: NodeDetail,
    ) -> TomlNodeId {
        let new_id = TomlNodeId(schemas::usize_to_u32(self.storage.arena.nodes.len()));
        let parent_idx = schemas::u32_to_usize(parent.0);
        let prev_last = if let Some(node) = self.storage.arena.nodes.get(parent_idx) {
            node.last_child
        } else {
            NodeLink::Absent
        };
        self.storage.arena.nodes.push(AstNode {
            kind,
            field,
            span,
            first_child: NodeLink::Absent,
            last_child: NodeLink::Absent,
            prev_sibling: prev_last,
            next_sibling: NodeLink::Absent,
            key_child: NodeLink::Absent,
            value_child: NodeLink::Absent,
            detail,
        });
        if let NodeLink::Node(prev_id) = prev_last
            && let Some(prev_node) = self
                .storage
                .arena
                .nodes
                .get_mut(schemas::u32_to_usize(prev_id.0))
        {
            prev_node.next_sibling = NodeLink::Node(new_id);
        }
        if let Some(parent_node) = self.storage.arena.nodes.get_mut(parent_idx) {
            if matches!(parent_node.first_child, NodeLink::Absent) {
                parent_node.first_child = NodeLink::Node(new_id);
            }
            parent_node.last_child = NodeLink::Node(new_id);
            match field {
                Field::Key => parent_node.key_child = NodeLink::Node(new_id),
                Field::Value => parent_node.value_child = NodeLink::Node(new_id),
                Field::None => {}
            }
        }
        new_id
    }

    /// Extend `node_id`'s span end so parent spans strictly cover all children.
    fn extend_span_end(&mut self, node_id: TomlNodeId, end: Offset) {
        if let Some(node) = self
            .storage
            .arena
            .nodes
            .get_mut(schemas::u32_to_usize(node_id.0))
            && end > node.span.end
        {
            node.span.end = end;
        }
    }

    /// Pop the innermost open node (never popping `Document`) and propagate its span end upward.
    fn pop_open(&mut self) {
        if self.storage.open_stack.len() <= 1_usize {
            return;
        }
        if let Some(closed_id) = self.storage.open_stack.pop() {
            let closed_end = if let AstNodeLookup::Found(node) =
                schemas::node_at(&self.storage.arena, closed_id)
            {
                node.span.end
            } else {
                Offset::from(0_u32)
            };
            let parent = self
                .storage
                .open_stack
                .last()
                .copied()
                .unwrap_or(TomlNodeId(0_u32));
            if parent != TomlNodeId(0_u32)
                && let Some(node) = self
                    .storage
                    .arena
                    .nodes
                    .get_mut(schemas::u32_to_usize(parent.0))
                && closed_end > node.span.end
            {
                node.span.end = closed_end;
            }
        }
    }

    /// Close open `Key` and `Pair` containers when an entry or line terminates.
    fn close_entry(&mut self) {
        if self.top_kind() == Node::Key {
            self.pop_open();
        }
        if self.top_kind() == Node::Pair {
            self.pop_open();
        }
    }

    /// Open a standard `[table]` or `[[array-table]]` section under `Document`.
    fn open_section(&mut self, kind: Node, span: Span) {
        while self.storage.open_stack.len() > 1_usize {
            self.pop_open();
        }
        let table_id = self.append_node(
            TomlNodeId(0_u32),
            kind,
            Field::None,
            schemas::span_to_bytes(span, self.bom),
            NodeDetail::None,
        );
        self.storage.open_stack.push(table_id);
        self.phase = TableHeaderPhase::Header;
    }

    /// Close a table header bracket `]` or `]]` and transition into table body entries.
    fn close_section_header(&mut self, span: Span) {
        if self.top_kind() == Node::Key {
            self.pop_open();
        }
        let table_id = self.current_parent();
        self.extend_span_end(table_id, schemas::to_offset(span.end(), self.bom));
        self.phase = TableHeaderPhase::Entries;
    }

    /// Open an `Array` or `InlineTable` value container.
    fn open_value_container(&mut self, kind: Node, span: Span) {
        let parent = self.current_parent();
        let field = if self.top_kind() == Node::Pair {
            Field::Value
        } else {
            Field::None
        };
        let container_id = self.append_node(
            parent,
            kind,
            field,
            schemas::span_to_bytes(span, self.bom),
            NodeDetail::None,
        );
        self.storage.open_stack.push(container_id);
    }

    /// Close an `Array` or `InlineTable` value container.
    fn close_value_container(&mut self, kind: Node, span: Span) {
        if kind == Node::InlineTable {
            if self.top_kind() == Node::Key {
                self.pop_open();
            }
            if self.top_kind() == Node::Pair {
                self.pop_open();
            }
        }
        let end = schemas::to_offset(span.end(), self.bom);
        if self.top_kind() == kind {
            let container_id = self.current_parent();
            self.extend_span_end(container_id, end);
            self.pop_open();
        }
        let parent = self.current_parent();
        if parent != TomlNodeId(0_u32) {
            self.extend_span_end(parent, end);
        }
        if self.top_kind() == Node::Pair {
            self.pop_open();
        }
    }

    /// Decode and append one key segment, opening `Pair`/`Key` nodes as needed.
    fn on_simple_key(&mut self, span: Span, form: StringForm) {
        let byte_span = schemas::span_to_bytes(span, self.bom);
        let raw_slice = if let Some(sub) = self.source.0.get(span.start()..span.end()) {
            TomlText(sub)
        } else {
            TomlText(EMPTY_TEXT)
        };
        self.storage.decode_buf.0.clear();
        if self.storage.decode_buf.0.capacity() > 1_024_usize {
            self.storage.decode_buf.0.shrink_to(1_024_usize);
        }
        let raw = schemas::raw_from_form(raw_slice, form, span);
        let mut decode_errors: Vec<ByteSpan> = Vec::new();
        let bom = self.bom;
        raw.decode_key(&mut self.storage.decode_buf.0, &mut |err: ParseError| {
            let loc = err.unexpected().or_else(|| err.context()).unwrap_or(span);
            decode_errors.push(schemas::span_to_bytes(loc, bom));
        });
        self.storage.errors.extend(decode_errors);
        let decoded = self.intern_decode_buf();

        if self.top_kind() != Node::Key {
            let parent = self.current_parent();
            let key_owner = if self.phase == TableHeaderPhase::Header {
                parent
            } else {
                let pair_id =
                    self.append_node(parent, Node::Pair, Field::None, byte_span, NodeDetail::None);
                self.storage.open_stack.push(pair_id);
                pair_id
            };
            let key_id = self.append_node(
                key_owner,
                Node::Key,
                Field::Key,
                byte_span,
                NodeDetail::None,
            );
            self.storage.open_stack.push(key_id);
        }
        let key_id = self.current_parent();
        let seg_id = self.append_node(
            key_id,
            Node::KeySegment,
            Field::None,
            byte_span,
            NodeDetail::String { form, decoded },
        );
        debug_assert!(seg_id.0 > 0_u32, "key segment must not be root");
        self.extend_span_end(key_id, byte_span.end);
    }

    /// Decode and append one scalar value, validating range/calendar rules via `toml_parser`/`toml`.
    fn on_scalar(&mut self, span: Span, form: StringForm) {
        let byte_span = schemas::span_to_bytes(span, self.bom);
        if span.is_empty() {
            self.storage.errors.push(byte_span);
            let parent = self.current_parent();
            if parent != TomlNodeId(0_u32) {
                self.extend_span_end(parent, byte_span.end);
            }
            if self.top_kind() == Node::Pair {
                self.pop_open();
            }
            return;
        }
        let raw_slice = if let Some(sub) = self.source.0.get(span.start()..span.end()) {
            TomlText(sub)
        } else {
            TomlText(EMPTY_TEXT)
        };
        self.storage.decode_buf.0.clear();
        if self.storage.decode_buf.0.capacity() > 1_024_usize {
            self.storage.decode_buf.0.shrink_to(1_024_usize);
        }
        let raw = schemas::raw_from_form(raw_slice, form, span);
        let mut decode_errors: Vec<ByteSpan> = Vec::new();
        let bom = self.bom;
        let classified =
            raw.decode_scalar(&mut self.storage.decode_buf.0, &mut |err: ParseError| {
                let loc = err.unexpected().or_else(|| err.context()).unwrap_or(span);
                decode_errors.push(schemas::span_to_bytes(loc, bom));
            });
        self.storage.errors.extend(decode_errors);

        let parent = self.current_parent();
        let field = if self.top_kind() == Node::Pair {
            Field::Value
        } else {
            Field::None
        };

        if form == StringForm::Bare {
            match classify_bare_scalar(
                classified,
                raw_slice,
                TomlText(self.storage.decode_buf.0.as_str()),
            ) {
                BareScalarOutcome::Emit {
                    kind,
                    detail,
                    valid,
                } => {
                    if valid == Flag::Lowered {
                        self.storage.errors.push(byte_span);
                    }
                    let node_id = self.append_node(parent, kind, field, byte_span, detail);
                    debug_assert!(node_id.0 > 0_u32, "bare scalar node must not be root");
                }
                BareScalarOutcome::ErrorOnly => self.storage.errors.push(byte_span),
            }
        } else {
            let decoded = self.intern_decode_buf();
            let node_id = self.append_node(
                parent,
                Node::String,
                field,
                byte_span,
                NodeDetail::String { form, decoded },
            );
            debug_assert!(node_id.0 > 0_u32, "string node must not be root");
        }
        if parent != TomlNodeId(0_u32) {
            self.extend_span_end(parent, byte_span.end);
        }
        if self.top_kind() == Node::Pair {
            self.pop_open();
        }
    }
}

/// Classification result for a bare TOML scalar token.
enum BareScalarOutcome {
    /// Emit a scalar node of `kind`/`detail`, recording a diagnostic when `valid == Flag::Lowered`.
    Emit {
        /// AST node kind (`Boolean`, `Integer`, `Float`, or `Datetime`).
        kind: Node,
        /// Decoded scalar metadata.
        detail: NodeDetail,
        /// Whether the bare scalar passed strict range/calendar validation.
        valid: Flag,
    },
    /// Invalid bare scalar: record a diagnostic without emitting a node.
    ErrorOnly,
}

/// Pure classifier for bare TOML scalars (`Boolean`, `Integer`, `Float`, `DateTime`).
fn classify_bare_scalar(
    classified: ScalarKind,
    raw_slice: TomlText<'_>,
    decode_buf: TomlText<'_>,
) -> BareScalarOutcome {
    match classified {
        ScalarKind::Boolean(val) => BareScalarOutcome::Emit {
            kind: Node::Boolean,
            detail: NodeDetail::Boolean(if val {
                BoolValue::True
            } else {
                BoolValue::False
            }),
            valid: Flag::Raised,
        },
        ScalarKind::Integer(radix) => {
            let radix_kind = schemas::read_radix(radix);
            if let Ok(value) = i64::from_str_radix(decode_buf.0, radix.value()) {
                BareScalarOutcome::Emit {
                    kind: Node::Integer,
                    detail: NodeDetail::Integer {
                        radix: radix_kind,
                        value: TomlIntValue(value),
                    },
                    valid: Flag::Raised,
                }
            } else {
                BareScalarOutcome::ErrorOnly
            }
        }
        ScalarKind::Float => {
            let mut cleaned = String::with_capacity(raw_slice.0.len());
            for ch in raw_slice.0.chars() {
                if ch != '_' {
                    cleaned.push(ch);
                }
            }
            let valid = if cleaned.parse::<f64>().is_ok() {
                Flag::Raised
            } else {
                Flag::Lowered
            };
            BareScalarOutcome::Emit {
                kind: Node::Float,
                detail: NodeDetail::Float,
                valid,
            }
        }
        ScalarKind::DateTime => {
            let valid = if raw_slice.0.parse::<Datetime>().is_ok() {
                Flag::Raised
            } else {
                Flag::Lowered
            };
            BareScalarOutcome::Emit {
                kind: Node::Datetime,
                detail: NodeDetail::Datetime,
                valid,
            }
        }
        ScalarKind::String => BareScalarOutcome::ErrorOnly,
    }
}

/// Parse `source` with `toml_parser` into `storage.arena` without building lexical tokens.
pub(in super::super) fn parse_into_storage(
    source: SourceText<'_>,
    bom: Offset,
    source_len: Offset,
    storage: &mut TomlTreeStorage,
) {
    storage.arena.nodes.clear();
    storage.arena.decoded_text.0.clear();
    storage.errors.clear();
    storage.decode_buf.0.clear();
    storage.open_stack.clear();

    storage.arena.nodes.push(AstNode {
        kind: Node::Document,
        field: Field::None,
        span: ByteSpan {
            start: Offset::from(0_u32),
            end: source_len,
        },
        first_child: NodeLink::Absent,
        last_child: NodeLink::Absent,
        prev_sibling: NodeLink::Absent,
        next_sibling: NodeLink::Absent,
        key_child: NodeLink::Absent,
        value_child: NodeLink::Absent,
        detail: NodeDetail::None,
    });
    storage.open_stack.push(TomlNodeId(0_u32));

    let parser_src = Source::new(source.0);
    let lexed = parser_src.lex().into_vec();
    let mut builder = ArenaBuilder {
        source,
        bom,
        storage,
        phase: TableHeaderPhase::Entries,
    };
    let mut parse_errors: Vec<ParseError> = Vec::new();
    {
        let mut receive = |event: Event| {
            let span = event.span();
            let form = event
                .encoding()
                .map_or(StringForm::Bare, schemas::read_encoding);
            match event.kind() {
                EventKind::StdTableOpen => builder.open_section(Node::Table, span),
                EventKind::ArrayTableOpen => builder.open_section(Node::ArrayTable, span),
                EventKind::StdTableClose | EventKind::ArrayTableClose => {
                    builder.close_section_header(span);
                }
                EventKind::SimpleKey => builder.on_simple_key(span, form),
                EventKind::KeySep | EventKind::Whitespace => {}
                EventKind::KeyValSep => {
                    if builder.top_kind() == Node::Key {
                        builder.pop_open();
                    }
                }
                EventKind::Scalar => builder.on_scalar(span, form),
                EventKind::ArrayOpen => builder.open_value_container(Node::Array, span),
                EventKind::ArrayClose => builder.close_value_container(Node::Array, span),
                EventKind::InlineTableOpen => builder.open_value_container(Node::InlineTable, span),
                EventKind::InlineTableClose => {
                    builder.close_value_container(Node::InlineTable, span);
                }
                EventKind::ValueSep | EventKind::Comment | EventKind::Newline => {
                    builder.close_entry();
                }
                EventKind::Error => {
                    builder
                        .storage
                        .errors
                        .push(schemas::span_to_bytes(span, builder.bom));
                }
            }
        };
        let mut guard = RecursionGuard::new(&mut receive, MAX_NESTING_DEPTH);
        parser::parse_document(&lexed, &mut guard, &mut |err: ParseError| {
            parse_errors.push(err);
        });
    }
    while builder.storage.open_stack.len() > 1_usize {
        builder.pop_open();
    }
    for err in &parse_errors {
        let loc = err
            .unexpected()
            .or_else(|| err.context())
            .unwrap_or_else(|| Span::new_unchecked(0_usize, 0_usize));
        builder
            .storage
            .errors
            .push(schemas::span_to_bytes(loc, bom));
    }
}
