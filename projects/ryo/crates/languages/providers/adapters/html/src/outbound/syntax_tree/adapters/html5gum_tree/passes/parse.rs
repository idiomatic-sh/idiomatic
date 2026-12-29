//! Single-pass WHATWG HTML5 tokenizer (`html5gum`) and flat-arena DOM tree builder.

mod emitter;
mod tree_builder;

use super::super::schemas;
use super::super::types::{
    ArenaNode, ArenaNodeKind, HtmlArena, HtmlNamespace, NODE_FLAG_ESCAPED, NODE_FLAG_FOREIGN_NS,
    NODE_FLAG_HAS_VALUE, NODE_FLAG_QUOTED, NodeIdx, SourceText, TextRef, TokenBuffer,
};
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use html5gum::Tokenizer;
use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, TokenSignificance};
use ryo_language::{ByteSpan, Flag, KindBits, Offset};

/// Active tag kind currently being accumulated by [`FlatHtmlEmitter`].
#[derive(Clone, Copy, PartialEq, Eq)]
enum ActiveTagKind {
    /// No tag currently open.
    None,
    /// Accumulating a start tag (`<tag ...>`).
    Start,
    /// Accumulating an end tag (`</tag>`).
    End,
}

/// Document insertion phase for HTML5 implied `<html>`/`<head>`/`<body>` wrappers.
#[derive(Clone, Copy, PartialEq, Eq)]
enum DocPhase {
    /// Before any `<html>`, `<head>`, or `<body>` element.
    BeforeHtml,
    /// Inside `<html>`, before `<head>` or `<body>`.
    BeforeHead,
    /// Inside `<head>`.
    InHead,
    /// After `</head>`, before `<body>`.
    AfterHead,
    /// Inside `<body>` or after body content started.
    InBody,
}

/// Open element entry on the iterative tree-builder stack.
struct OpenElement {
    /// Arena index of the open `Element` node.
    elem_idx: NodeIdx,
    /// Container index receiving children (differs from `elem_idx` for `<template>`).
    container_idx: NodeIdx,
    /// Element namespace (`Html`, `Svg`, or `MathMl`).
    ns: HtmlNamespace,
    /// Whether this element was synthesized with a `0..0` span.
    implied: Flag,
    /// Tag name reference inside `source` or `arena.slab`.
    tag_name: TextRef,
}

/// Staged attribute accumulated before a start tag closes.
struct PendingAttr {
    /// Full attribute name reference (including foreign prefix when present).
    name: TextRef,
    /// Decoded attribute value reference (or `TextRef::ABSENT` for boolean attrs).
    value: TextRef,
    /// Exact original-file byte span covering name through closing quote/value.
    span: ByteSpan,
    /// Attribute namespace (`Html`, `Xlink`, `Xml`, `Xmlns`).
    ns: HtmlNamespace,
    /// Packed `NODE_FLAG_*` bits.
    flags: u8,
    /// Prefix byte length before `:` (0 when unprefixed).
    prefix_len: u8,
}

/// Single-pass `html5gum::Emitter` populating [`HtmlArena`] and [`TokenBuffer`] directly.
struct FlatHtmlEmitter<'a> {
    /// Borrowed UTF-8 HTML source text (after optional BOM).
    source: &'a str,
    /// Optional leading BOM byte shift.
    bom: Offset,
    /// Destination reusable flat arena.
    arena: &'a mut HtmlArena,
    /// Current reader byte offset inside `source`.
    pos: usize,
    /// Start byte offset of current `<...` tag, comment, or doctype.
    taglike_start: usize,
    /// Insertion phase for implied `<html>`/`<head>`/`<body>`.
    phase: DocPhase,
    /// Open element stack (index 0 is never the `Document` root).
    open_stack: Vec<OpenElement>,
    /// Index of the open or closed `<html>` element if created.
    html_idx: NodeIdx,
    /// Index of the open or closed `<head>` element if created.
    head_idx: NodeIdx,
    /// Index of the open or closed `<body>` element if created.
    body_idx: NodeIdx,
    /// Token-kind presence mask accumulated in one pass.
    present_mask: KindMask,
    /// Adjacent identical significant token-kind mask accumulated in one pass.
    adjacent_mask: KindMask,
    /// Previous significant token kind for adjacency detection.
    prev_sig_kind: Option<KindBits>,
    /// Current text run accumulator.
    cur_text: Vec<u8>,
    /// Start byte offset of `cur_text`.
    text_start: usize,
    /// End byte offset of `cur_text`.
    text_end: usize,
    /// Current comment text accumulator.
    cur_comment: Vec<u8>,
    /// Most recently emitted start tag name bytes (for RCDATA/RAWTEXT/SCRIPT end-tag matching).
    last_start_tag: Vec<u8>,
    /// Current tag kind.
    cur_tag_kind: ActiveTagKind,
    /// Whether current start tag had a trailing `/`.
    cur_tag_self_closing: Flag,
    /// Whether current end tag had attributes.
    cur_tag_had_attrs: Flag,
    /// Current tag name bytes.
    cur_tag_name: Vec<u8>,
    /// Staged attributes for the current start tag.
    pending_attrs: Vec<PendingAttr>,
    /// Current attribute name bytes.
    cur_attr_name: Vec<u8>,
    /// Start byte offset of current attribute name.
    attr_name_start: usize,
    /// End byte offset of current attribute name.
    attr_name_end: usize,
    /// Whether `=` was seen for the current attribute.
    attr_has_value: Flag,
    /// Current attribute value bytes.
    cur_attr_val: Vec<u8>,
    /// End byte offset of current attribute value.
    attr_val_end: usize,
    /// Current doctype name bytes.
    doctype_name: Vec<u8>,
    /// Whether current doctype specified a public identifier.
    doctype_has_public: Flag,
    /// Current doctype public identifier bytes.
    doctype_public: Vec<u8>,
    /// Whether current doctype specified a system identifier.
    doctype_has_system: Flag,
    /// Current doctype system identifier bytes.
    doctype_system: Vec<u8>,
    /// Whether current doctype set force-quirks.
    doctype_force_quirks: Flag,
}

impl<'a> FlatHtmlEmitter<'a> {
    /// Construct a fresh single-pass emitter writing into `arena`.
    fn new(source: &'a str, bom: Offset, arena: &'a mut HtmlArena) -> Self {
        Self {
            source,
            bom,
            arena,
            pos: 0_usize,
            taglike_start: 0_usize,
            phase: DocPhase::BeforeHtml,
            open_stack: Vec::with_capacity(32_usize),
            html_idx: NodeIdx::NONE,
            head_idx: NodeIdx::NONE,
            body_idx: NodeIdx::NONE,
            present_mask: KindMask::EMPTY,
            adjacent_mask: KindMask::EMPTY,
            prev_sig_kind: None,
            cur_text: Vec::with_capacity(128_usize),
            text_start: 0_usize,
            text_end: 0_usize,
            cur_comment: Vec::with_capacity(64_usize),
            last_start_tag: Vec::with_capacity(16_usize),
            cur_tag_kind: ActiveTagKind::None,
            cur_tag_self_closing: Flag::Lowered,
            cur_tag_had_attrs: Flag::Lowered,
            cur_tag_name: Vec::with_capacity(16_usize),
            pending_attrs: Vec::with_capacity(8_usize),
            cur_attr_name: Vec::with_capacity(16_usize),
            attr_name_start: 0_usize,
            attr_name_end: 0_usize,
            attr_has_value: Flag::Lowered,
            cur_attr_val: Vec::with_capacity(64_usize),
            attr_val_end: 0_usize,
            doctype_name: Vec::with_capacity(16_usize),
            doctype_has_public: Flag::Lowered,
            doctype_public: Vec::new(),
            doctype_has_system: Flag::Lowered,
            doctype_system: Vec::new(),
            doctype_force_quirks: Flag::Lowered,
        }
    }

    /// Current parent container receiving new DOM children.
    #[inline]
    fn current_parent(&self) -> NodeIdx {
        self.open_stack
            .last()
            .map_or(NodeIdx(0_u32), |top| top.container_idx)
    }

    /// Namespace for a new child element inside the current open container.
    #[inline]
    fn current_child_ns(&self) -> HtmlNamespace {
        let Some(top) = self.open_stack.last() else {
            return HtmlNamespace::Html;
        };
        if top.ns == HtmlNamespace::Html {
            return HtmlNamespace::Html;
        }
        let tag = top
            .tag_name
            .resolve(self.source, &self.arena.slab)
            .unwrap_or_default();
        let is_html_integration = match top.ns {
            HtmlNamespace::Svg => matches!(tag, "foreignObject" | "desc" | "title"),
            HtmlNamespace::MathMl => {
                matches!(tag, "mi" | "mo" | "mn" | "ms" | "mtext" | "annotation-xml")
            }
            HtmlNamespace::Html
            | HtmlNamespace::Xlink
            | HtmlNamespace::Xml
            | HtmlNamespace::Xmlns => true,
        };
        if is_html_integration {
            HtmlNamespace::Html
        } else {
            top.ns
        }
    }

    /// Record one lexical token in `arena.tokens` and update `present_mask`/`adjacent_mask`.
    fn record_token(&mut self, kind: Token, span: ByteSpan, significance: TokenSignificance) {
        if kind == Token::Characters
            && let (Some(last_span), Some(last_meta)) = (
                self.arena.tokens.spans.last_mut(),
                self.arena.tokens.meta.last_mut(),
            )
            && matches!(TokenBuffer::unpack_meta(*last_meta), (Token::Characters, _))
            && span.start <= last_span.end
        {
            last_span.end = last_span.end.max(span.end);
            let (_, last_sig) = TokenBuffer::unpack_meta(*last_meta);
            if last_sig == TokenSignificance::Trivia
                && significance == TokenSignificance::Significant
            {
                *last_meta =
                    TokenBuffer::pack_meta(Token::Characters, TokenSignificance::Significant);
                let bits = syntax_types::kind_bits(Kind::Token(Token::Characters));
                if self.prev_sig_kind == Some(bits) {
                    self.adjacent_mask.extend([bits]);
                }
                self.prev_sig_kind = Some(bits);
            }
            return;
        }
        self.arena.tokens.push(kind, span, significance);
        let bits = syntax_types::kind_bits(Kind::Token(kind));
        self.present_mask.extend([bits]);
        if significance == TokenSignificance::Significant {
            if self.prev_sig_kind == Some(bits) {
                self.adjacent_mask.extend([bits]);
            }
            self.prev_sig_kind = Some(bits);
        }
    }

    /// Push an implied zero-span `<html>`, `<head>`, or `<body>` element onto `open_stack`.
    fn push_implied_element(&mut self, tag: &str) -> NodeIdx {
        let parent = self.current_parent();
        let name = self.arena.intern_slab(tag);
        let zero = ByteSpan {
            start: Offset::from(0_u32),
            end: Offset::from(0_u32),
        };
        let Ok(idx) = self.arena.push_node(ArenaNode {
            kind: ArenaNodeKind::Element,
            ns: HtmlNamespace::Html,
            flags: 0_u8,
            prefix_len: 0_u8,
            span: zero,
            name,
            value: TextRef::ABSENT,
            first_child: NodeIdx::NONE,
            last_child: NodeIdx::NONE,
            next_sibling: NodeIdx::NONE,
        }) else {
            return parent;
        };
        self.arena.append_child(parent, idx);
        self.open_stack.push(OpenElement {
            elem_idx: idx,
            container_idx: idx,
            ns: HtmlNamespace::Html,
            implied: Flag::Raised,
            tag_name: name,
        });
        idx
    }

    /// Ensure an implied `<html>` root exists before inserting `<head>` or `<body>`.
    fn ensure_html(&mut self) {
        if self.phase == DocPhase::BeforeHtml {
            self.html_idx = self.push_implied_element("html");
            self.phase = DocPhase::BeforeHead;
        }
    }

    /// Ensure implied `<html>`/`<head>`/`<body>` wrappers exist before body content.
    fn ensure_body(&mut self) {
        if self.phase == DocPhase::InBody {
            return;
        }
        self.ensure_html();
        if self.phase == DocPhase::BeforeHead {
            self.head_idx = self.push_implied_element("head");
            if let Some(closed) = self.open_stack.pop() {
                debug_assert_eq!(closed.implied, Flag::Raised, "popped head must be implied");
            }
            self.phase = DocPhase::AfterHead;
        } else if self.phase == DocPhase::InHead {
            self.close_head_if_open(None);
            self.phase = DocPhase::AfterHead;
        } else {
            // Already `AfterHead`.
        }
        self.body_idx = self.push_implied_element("body");
        self.phase = DocPhase::InBody;
    }

    /// Pop `<head>` from `open_stack` if it is currently open.
    fn close_head_if_open(&mut self, close_end: Option<Offset>) {
        if let Some(pos) = self.open_stack.iter().rposition(|open| {
            open.ns == HtmlNamespace::Html
                && open
                    .tag_name
                    .resolve(self.source, &self.arena.slab)
                    .is_ok_and(|name| name == "head")
        }) {
            self.pop_open_down_to(pos, close_end);
        }
    }

    /// Flush buffered character bytes as a lexical token and DOM `Text` node.
    fn flush_text(&mut self) {
        if self.cur_text.is_empty() {
            return;
        }
        let span = schemas::offset_span(self.text_start, self.text_end, self.bom);
        let has_non_ws = self
            .cur_text
            .iter()
            .any(|&byte| !matches!(byte, b'\t' | b'\n' | b'\x0c' | b'\r' | b' '));
        let significance = if has_non_ws {
            TokenSignificance::Significant
        } else {
            TokenSignificance::Trivia
        };
        self.record_token(Token::Characters, span, significance);

        if has_non_ws && self.phase != DocPhase::InHead && self.phase != DocPhase::InBody {
            self.ensure_body();
        }
        if !has_non_ws && matches!(self.phase, DocPhase::BeforeHtml | DocPhase::BeforeHead) {
            self.cur_text.clear();
            return;
        }

        let decoded_str = String::from_utf8_lossy(&self.cur_text);
        let raw_slice = self
            .source
            .get(self.text_start..self.text_end)
            .unwrap_or_default();
        let escaped = raw_slice.contains('&') && raw_slice != decoded_str.as_ref();
        let value_ref =
            self.arena
                .store_text(self.source, self.text_start, self.text_end, &decoded_str);
        let flags = if escaped { NODE_FLAG_ESCAPED } else { 0_u8 };
        let parent = self.current_parent();
        if let Ok(idx) = self.arena.push_node(ArenaNode {
            kind: ArenaNodeKind::Text,
            ns: HtmlNamespace::Html,
            flags,
            prefix_len: 0_u8,
            span,
            name: TextRef::ABSENT,
            value: value_ref,
            first_child: NodeIdx::NONE,
            last_child: NodeIdx::NONE,
            next_sibling: NodeIdx::NONE,
        }) {
            self.arena.append_child(parent, idx);
        }
        self.cur_text.clear();
    }

    /// Stage the currently accumulated attribute into `pending_attrs`.
    fn flush_current_attr(&mut self, elem_ns: HtmlNamespace) {
        if self.cur_attr_name.is_empty() {
            return;
        }
        if self.cur_tag_kind != ActiveTagKind::Start {
            self.cur_attr_name.clear();
            self.cur_attr_val.clear();
            self.attr_has_value = Flag::Lowered;
            return;
        }
        let name_cow = String::from_utf8_lossy(&self.cur_attr_name);
        let name_str = name_cow.as_ref();
        let is_dup = self.pending_attrs.iter().any(|existing| {
            existing
                .name
                .resolve(self.source, &self.arena.slab)
                .is_ok_and(|prev| prev == name_str)
        });
        if is_dup {
            let diag = schemas::offset_span(self.attr_name_start, self.attr_name_end, self.bom);
            self.arena.diagnostics.push(diag);
        }

        let (attr_ns, prefix_len) = schemas::foreign_attr_namespace(elem_ns, name_str);
        let name_ref = self.arena.store_text(
            self.source,
            self.attr_name_start,
            self.attr_name_end,
            name_str,
        );

        let mut flags = if attr_ns == HtmlNamespace::Html {
            0_u8
        } else {
            NODE_FLAG_FOREIGN_NS
        };
        let (value_ref, span_end) = if self.attr_has_value == Flag::Raised {
            flags |= NODE_FLAG_HAS_VALUE;
            let bytes = self.source.as_bytes();
            let mut cursor = self.attr_name_end;
            while cursor < bytes.len()
                && matches!(
                    bytes.get(cursor).copied(),
                    Some(b'\t' | b'\n' | b'\x0c' | b'\r' | b' ')
                )
            {
                cursor += 1_usize;
            }
            if bytes.get(cursor).copied() == Some(b'=') {
                cursor += 1_usize;
            }
            while cursor < bytes.len()
                && matches!(
                    bytes.get(cursor).copied(),
                    Some(b'\t' | b'\n' | b'\x0c' | b'\r' | b' ')
                )
            {
                cursor += 1_usize;
            }
            let quote = bytes.get(cursor).copied();
            let (raw_start, raw_end, end_byte) = if matches!(quote, Some(b'"' | b'\'')) {
                flags |= NODE_FLAG_QUOTED;
                let r_start = cursor.saturating_add(1_usize);
                let r_end = self.attr_val_end.max(r_start);
                let closing = if bytes.get(r_end).copied() == quote {
                    r_end.saturating_add(1_usize)
                } else {
                    r_end
                };
                (r_start, r_end, closing)
            } else {
                let r_start = cursor;
                let r_end = self.attr_val_end.max(r_start);
                (r_start, r_end, r_end)
            };
            let decoded_cow = String::from_utf8_lossy(&self.cur_attr_val);
            let raw_slice = self.source.get(raw_start..raw_end).unwrap_or_default();
            if raw_slice.contains('&') && raw_slice != decoded_cow.as_ref() {
                flags |= NODE_FLAG_ESCAPED;
            }
            let v_ref = self
                .arena
                .store_text(self.source, raw_start, raw_end, &decoded_cow);
            (v_ref, end_byte)
        } else {
            (TextRef::ABSENT, self.attr_name_end)
        };

        let span = schemas::offset_span(self.attr_name_start, span_end, self.bom);
        self.pending_attrs.push(PendingAttr {
            name: name_ref,
            value: value_ref,
            span,
            ns: attr_ns,
            flags,
            prefix_len,
        });
        self.cur_attr_name.clear();
        self.cur_attr_val.clear();
        self.attr_has_value = Flag::Lowered;
    }
}

/// Parse an HTML5 document in one pass into `arena`, populating DOM nodes, tokens, and masks.
pub(in super::super) fn parse_document(
    source: SourceText<'_>,
    bom: Offset,
    source_len: Offset,
    arena: &mut HtmlArena,
) {
    arena.clear_and_trim();
    let root_span = ByteSpan {
        start: Offset::from(0_u32),
        end: source_len,
    };
    let root_ok = arena.push_node(ArenaNode {
        kind: ArenaNodeKind::Document,
        ns: HtmlNamespace::Html,
        flags: 0_u8,
        prefix_len: 0_u8,
        span: root_span,
        name: TextRef::ABSENT,
        value: TextRef::ABSENT,
        first_child: NodeIdx::NONE,
        last_child: NodeIdx::NONE,
        next_sibling: NodeIdx::NONE,
    });
    debug_assert_eq!(
        root_ok,
        Ok(NodeIdx(0_u32)),
        "document root must occupy slot 0"
    );

    let emitter = FlatHtmlEmitter::new(source.0, bom, arena);
    let tokenizer = Tokenizer::new_with_emitter(source.0, emitter);
    let finished = tokenizer.finish();
    debug_assert!(finished.is_ok(), "in-memory &str reader is infallible");
}
