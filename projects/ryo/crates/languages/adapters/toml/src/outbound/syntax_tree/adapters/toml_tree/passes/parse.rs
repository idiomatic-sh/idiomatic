//! Event-stream parsing pass populating `TomlTreeArena` directly from `toml_parser`.

use super::super::constants::MAX_NESTING_DEPTH;
use super::super::schemas;
use super::super::types::{
    AstNode, BoolValue, NodeDetail, NodeLink, SourceText, StoredToken, StringForm,
    TableHeaderPhase, TextSlice, TomlNodeId, TomlTreeStorage,
};
use crate::domain::extras::types::Extra;
use crate::domain::fields::types::Field;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, TokenSignificance};
use ryo_language::{ByteSpan, Offset, TokenDemand};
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
    /// Caller's lexical token demand.
    demand: TokenDemand,
    /// Exact mask of observed lexical token kinds when `demand == WithTokens`.
    token_kinds: KindMask,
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
        let id = self.current_parent();
        self.storage
            .arena
            .nodes
            .get(usize::try_from(id.0).unwrap_or(0_usize))
            .map_or(Node::Document, |node| node.kind)
    }

    /// Record a lexical token when `demand == WithTokens`.
    fn push_token(&mut self, kind: Kind, span: Span, significance: TokenSignificance) {
        if self.demand != TokenDemand::WithTokens {
            return;
        }
        let bits = syntax_types::kind_bits(kind);
        self.token_kinds.extend([bits]);
        self.storage.arena.tokens.push(StoredToken {
            kind: bits,
            span: schemas::span_to_bytes(span, self.bom),
            significance,
        });
    }

    /// Append a decoded UTF-8 slice into `arena.decoded_text` and return its handle.
    fn intern_decoded(&mut self, text: &str) -> TextSlice {
        let start = u32::try_from(self.storage.arena.decoded_text.len()).unwrap_or(u32::MAX);
        self.storage.arena.decoded_text.push_str(text);
        let len = u32::try_from(text.len()).unwrap_or(u32::MAX);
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
        let new_id = TomlNodeId(u32::try_from(self.storage.arena.nodes.len()).unwrap_or(u32::MAX));
        let parent_idx = usize::try_from(parent.0).unwrap_or(0_usize);
        let prev_last = self
            .storage
            .arena
            .nodes
            .get(parent_idx)
            .map_or(NodeLink::Absent, |node| node.last_child);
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
                .get_mut(usize::try_from(prev_id.0).unwrap_or(0_usize))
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
            .get_mut(usize::try_from(node_id.0).unwrap_or(0_usize))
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
            let closed_end = self
                .storage
                .arena
                .nodes
                .get(usize::try_from(closed_id.0).unwrap_or(0_usize))
                .map_or(Offset::from(0_u32), |node| node.span.end);
            let parent = self.current_parent();
            if parent != TomlNodeId(0_u32) {
                self.extend_span_end(parent, closed_end);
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

    /// Close every open container back to `Document`.
    fn close_to_document(&mut self) {
        while self.storage.open_stack.len() > 1_usize {
            self.pop_open();
        }
    }

    /// Close an enclosing `Pair` right after its value finishes.
    fn finish_value(&mut self, value_end: Offset) {
        let parent = self.current_parent();
        if parent != TomlNodeId(0_u32) {
            self.extend_span_end(parent, value_end);
        }
        if self.top_kind() == Node::Pair {
            self.pop_open();
        }
    }

    /// Open a standard `[table]` or `[[array-table]]` section under `Document`.
    fn open_section(&mut self, kind: Node, tok: Token, span: Span) {
        self.close_to_document();
        let table_id = self.append_node(
            TomlNodeId(0_u32),
            kind,
            Field::None,
            schemas::span_to_bytes(span, self.bom),
            NodeDetail::None,
        );
        self.storage.open_stack.push(table_id);
        self.phase = TableHeaderPhase::Header;
        self.push_token(Kind::Token(tok), span, TokenSignificance::Significant);
    }

    /// Close a table header bracket `]` or `]]` and transition into table body entries.
    fn close_section_header(&mut self, tok: Token, span: Span) {
        if self.top_kind() == Node::Key {
            self.pop_open();
        }
        let table_id = self.current_parent();
        self.extend_span_end(table_id, schemas::to_offset(span.end(), self.bom));
        self.phase = TableHeaderPhase::Entries;
        self.push_token(Kind::Token(tok), span, TokenSignificance::Significant);
    }

    /// Open an `Array` or `InlineTable` value container.
    fn open_value_container(&mut self, kind: Node, tok: Token, span: Span) {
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
        self.push_token(Kind::Token(tok), span, TokenSignificance::Significant);
    }

    /// Close an `Array` or `InlineTable` value container.
    fn close_value_container(&mut self, kind: Node, tok: Token, span: Span) {
        if kind == Node::InlineTable {
            self.close_entry();
        }
        self.push_token(Kind::Token(tok), span, TokenSignificance::Significant);
        let end = schemas::to_offset(span.end(), self.bom);
        if self.top_kind() == kind {
            let container_id = self.current_parent();
            self.extend_span_end(container_id, end);
            self.pop_open();
        }
        self.finish_value(end);
    }

    /// Consume one `toml_parser::parser::Event`.
    fn on_event(&mut self, event: Event) {
        let span = event.span();
        let form = event
            .encoding()
            .map_or(StringForm::Bare, schemas::read_encoding);
        match event.kind() {
            EventKind::StdTableOpen => {
                self.open_section(Node::Table, Token::StdTableOpen, span);
            }
            EventKind::ArrayTableOpen => {
                self.open_section(Node::ArrayTable, Token::ArrayTableOpen, span);
            }
            EventKind::StdTableClose => {
                self.close_section_header(Token::StdTableClose, span);
            }
            EventKind::ArrayTableClose => {
                self.close_section_header(Token::ArrayTableClose, span);
            }
            EventKind::SimpleKey => self.on_simple_key(span, form),
            EventKind::KeySep => {
                self.push_token(Kind::Token(Token::Dot), span, TokenSignificance::Significant);
            }
            EventKind::KeyValSep => {
                if self.top_kind() == Node::Key {
                    self.pop_open();
                }
                self.push_token(
                    Kind::Token(Token::Equals),
                    span,
                    TokenSignificance::Significant,
                );
            }
            EventKind::Scalar => self.on_scalar(span, form),
            EventKind::ArrayOpen => {
                self.open_value_container(Node::Array, Token::ArrayOpen, span);
            }
            EventKind::ArrayClose => {
                self.close_value_container(Node::Array, Token::ArrayClose, span);
            }
            EventKind::InlineTableOpen => {
                self.open_value_container(Node::InlineTable, Token::InlineTableOpen, span);
            }
            EventKind::InlineTableClose => {
                self.close_value_container(Node::InlineTable, Token::InlineTableClose, span);
            }
            EventKind::ValueSep => {
                self.close_entry();
                self.push_token(
                    Kind::Token(Token::Comma),
                    span,
                    TokenSignificance::Significant,
                );
            }
            EventKind::Comment => {
                self.close_entry();
                self.push_token(Kind::Token(Token::Comment), span, TokenSignificance::Trivia);
            }
            EventKind::Newline => {
                self.close_entry();
                self.push_token(Kind::Token(Token::Newline), span, TokenSignificance::Trivia);
            }
            EventKind::Whitespace => {
                self.push_token(Kind::Extra(Extra::Ws), span, TokenSignificance::Trivia);
            }
            EventKind::Error => {
                self.storage.errors.push(schemas::span_to_bytes(span, self.bom));
                self.push_token(
                    Kind::Token(Token::ErrorLex),
                    span,
                    TokenSignificance::Significant,
                );
            }
        }
    }

    /// Decode and append one key segment, opening `Pair`/`Key` nodes as needed.
    fn on_simple_key(&mut self, span: Span, form: StringForm) {
        let byte_span = schemas::span_to_bytes(span, self.bom);
        let raw_slice = self
            .source
            .0
            .get(span.start()..span.end())
            .unwrap_or_default();
        self.storage.decode_buf.clear();
        let raw = schemas::raw_from_form(raw_slice, form, span);
        let mut decode_errors: Vec<ByteSpan> = Vec::new();
        let bom = self.bom;
        raw.decode_key(&mut self.storage.decode_buf, &mut |err: ParseError| {
            let loc = err.unexpected().or_else(|| err.context()).unwrap_or(span);
            decode_errors.push(schemas::span_to_bytes(loc, bom));
        });
        self.storage.errors.extend(decode_errors);
        let decoded_str = self.storage.decode_buf.clone();
        let decoded = self.intern_decoded(&decoded_str);

        if self.top_kind() != Node::Key {
            let parent = self.current_parent();
            let key_owner = if self.phase == TableHeaderPhase::Header {
                parent
            } else {
                let pair_id = self.append_node(
                    parent,
                    Node::Pair,
                    Field::None,
                    byte_span,
                    NodeDetail::None,
                );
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
        self.push_token(
            Kind::Token(schemas::string_token(form)),
            span,
            TokenSignificance::Significant,
        );
    }

    /// Decode and append one scalar value, validating range/calendar rules via `toml_parser`/`toml`.
    fn on_scalar(&mut self, span: Span, form: StringForm) {
        let byte_span = schemas::span_to_bytes(span, self.bom);
        if span.is_empty() {
            self.storage.errors.push(byte_span);
            self.finish_value(byte_span.end);
            return;
        }
        let raw_slice = self
            .source
            .0
            .get(span.start()..span.end())
            .unwrap_or_default();
        self.storage.decode_buf.clear();
        let raw = schemas::raw_from_form(raw_slice, form, span);
        let mut decode_errors: Vec<ByteSpan> = Vec::new();
        let bom = self.bom;
        let classified = raw.decode_scalar(&mut self.storage.decode_buf, &mut |err: ParseError| {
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
            self.append_unquoted_scalar(parent, field, span, byte_span, raw_slice, classified);
        } else {
            let decoded_str = self.storage.decode_buf.clone();
            let decoded = self.intern_decoded(&decoded_str);
            let node_id = self.append_node(
                parent,
                Node::String,
                field,
                byte_span,
                NodeDetail::String { form, decoded },
            );
            debug_assert!(node_id.0 > 0_u32, "string node must not be root");
            self.push_token(
                Kind::Token(schemas::string_token(form)),
                span,
                TokenSignificance::Significant,
            );
        }
        self.finish_value(byte_span.end);
    }

    /// Append a decoded unquoted TOML scalar (boolean, integer, float, or datetime).
    fn append_unquoted_scalar(
        &mut self,
        parent: TomlNodeId,
        field: Field,
        span: Span,
        byte_span: ByteSpan,
        raw_slice: &str,
        classified: ScalarKind,
    ) {
        match classified {
            ScalarKind::Boolean(val) => {
                let detail = NodeDetail::Boolean(if val {
                    BoolValue::True
                } else {
                    BoolValue::False
                });
                let node_id = self.append_node(parent, Node::Boolean, field, byte_span, detail);
                debug_assert!(node_id.0 > 0_u32, "boolean node must not be root");
                self.push_token(
                    Kind::Token(Token::BooleanLit),
                    span,
                    TokenSignificance::Significant,
                );
            }
            ScalarKind::Integer(radix) => {
                let radix_kind = schemas::read_radix(radix);
                if let Ok(value) = i64::from_str_radix(&self.storage.decode_buf, radix.value()) {
                    let node_id = self.append_node(
                        parent,
                        Node::Integer,
                        field,
                        byte_span,
                        NodeDetail::Integer {
                            radix: radix_kind,
                            value,
                        },
                    );
                    debug_assert!(node_id.0 > 0_u32, "integer node must not be root");
                } else {
                    self.storage.errors.push(byte_span);
                }
                self.push_token(
                    Kind::Token(Token::IntegerLit),
                    span,
                    TokenSignificance::Significant,
                );
            }
            ScalarKind::Float => {
                let mut cleaned = String::with_capacity(raw_slice.len());
                for ch in raw_slice.chars() {
                    if ch != '_' {
                        cleaned.push(ch);
                    }
                }
                if cleaned.parse::<f64>().is_err() {
                    self.storage.errors.push(byte_span);
                }
                let node_id =
                    self.append_node(parent, Node::Float, field, byte_span, NodeDetail::Float);
                debug_assert!(node_id.0 > 0_u32, "float node must not be root");
                self.push_token(
                    Kind::Token(Token::FloatLit),
                    span,
                    TokenSignificance::Significant,
                );
            }
            ScalarKind::DateTime => {
                if raw_slice.parse::<Datetime>().is_err() {
                    self.storage.errors.push(byte_span);
                }
                let node_id = self.append_node(
                    parent,
                    Node::Datetime,
                    field,
                    byte_span,
                    NodeDetail::Datetime,
                );
                debug_assert!(node_id.0 > 0_u32, "datetime node must not be root");
                self.push_token(
                    Kind::Token(Token::DatetimeLit),
                    span,
                    TokenSignificance::Significant,
                );
            }
            ScalarKind::String => {
                self.storage.errors.push(byte_span);
                self.push_token(
                    Kind::Token(Token::ErrorLex),
                    span,
                    TokenSignificance::Significant,
                );
            }
        }
    }
}

/// Parse `source` with `toml_parser` into `storage.arena` and return the observed token mask.
pub(in super::super) fn parse_into_storage(
    source: SourceText<'_>,
    bom: Offset,
    source_len: Offset,
    demand: TokenDemand,
    storage: &mut TomlTreeStorage,
) -> KindMask {
    storage.arena.nodes.clear();
    storage.arena.decoded_text.clear();
    storage.arena.tokens.clear();
    storage.errors.clear();
    storage.decode_buf.clear();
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
        demand,
        token_kinds: KindMask::default(),
        storage,
        phase: TableHeaderPhase::Entries,
    };
    let mut parse_errors: Vec<ParseError> = Vec::new();
    {
        let mut receive = |event: Event| builder.on_event(event);
        let mut guard = RecursionGuard::new(&mut receive, MAX_NESTING_DEPTH);
        parser::parse_document(&lexed, &mut guard, &mut |err: ParseError| {
            parse_errors.push(err);
        });
    }
    builder.close_to_document();
    for err in &parse_errors {
        let loc = err
            .unexpected()
            .or_else(|| err.context())
            .unwrap_or_else(|| Span::new_unchecked(0_usize, 0_usize));
        builder.storage.errors.push(schemas::span_to_bytes(loc, bom));
    }
    builder.token_kinds
}
