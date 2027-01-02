//! Stateful tree-builder data and text/attribute/stack helpers for single-pass `html5gum` parsing.

use super::super::constants::{
    EMPTY_TEXT, MATHML_HTML_INTEGRATION_TAGS, NODE_FLAG_ESCAPED, NODE_FLAG_FOREIGN_NS,
    NODE_FLAG_HAS_VALUE, NODE_FLAG_QUOTED, RETAIN_SCRATCH_CAP, SVG_HTML_INTEGRATION_TAGS, TAG_BODY,
    TAG_HEAD, TAG_HTML,
};
use super::super::schemas;
use super::super::types::{
    ArenaNode, ArenaNodeKind, ByteBuf, ForeignAttrNs, HtmlArena, HtmlBytePos, HtmlNamespace,
    HtmlSlice, NodeFlags, NodeIdx, PrefixLen, SourceText, StackDepth, TextRef,
};
use super::arena_ops::{self, ABSENT_TEXT_REF, NONE_NODE};
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use ryo_language::walk::concepts::syntax_tree::schema::{EMPTY_KIND_MASK, KindMask, TokenSignificance};
use ryo_language::{ByteSpan, Flag, KindBits, Offset};

/// Active tag kind currently being accumulated by `HtmlTreeBuilder`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in super::super) enum ActiveTagKind {
    /// No tag currently open.
    None,
    /// Accumulating a start tag (`<tag ...>`).
    Start,
    /// Accumulating an end tag (`</tag>`).
    End,
}

/// Document insertion phase for HTML5 implied `<html>`/`<head>`/`<body>` wrappers.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum DocPhase {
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

/// Optional previous significant token kind for adjacency mask tracking.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum PrevSigKind {
    /// No significant token recorded yet.
    None,
    /// Last recorded significant token kind.
    Kind(KindBits),
}

/// Optional explicit closing end-tag offset when popping open elements.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ClosingEnd {
    /// Popped implicitly or at EOF without an explicit closing tag offset.
    Implicit,
    /// Popped by an explicit closing tag ending at this offset.
    At(Offset),
}

/// Open element entry on the iterative tree-builder stack.
pub(super) struct OpenElement {
    /// Arena index of the open `Element` node.
    pub(super) elem_idx: NodeIdx,
    /// Container index receiving children (differs from `elem_idx` for `<template>`).
    pub(super) container_idx: NodeIdx,
    /// Element namespace (`Html`, `Svg`, or `MathMl`).
    pub(super) ns: HtmlNamespace,
    /// Whether this element was synthesized with a `0..0` span.
    pub(super) implied: Flag,
    /// Tag name reference inside `source` or `arena.slab`.
    pub(super) tag_name: TextRef,
}

/// Staged attribute accumulated before a start tag closes.
pub(super) struct PendingAttr {
    /// Full attribute name reference (including foreign prefix when present).
    pub(super) name: TextRef,
    /// Decoded attribute value reference (or `ABSENT_TEXT_REF` for boolean attrs).
    pub(super) value: TextRef,
    /// Exact original-file byte span covering name through closing quote/value.
    pub(super) span: ByteSpan,
    /// Attribute namespace (`Html`, `Xlink`, `Xml`, `Xmlns`).
    pub(super) ns: HtmlNamespace,
    /// Packed `NODE_FLAG_*` bits.
    pub(super) flags: NodeFlags,
    /// Prefix byte length before `:` (0 when unprefixed).
    pub(super) prefix_len: PrefixLen,
}

/// Resolved value reference, closing byte offset, and flag bits for one staged attribute.
struct AttrValueSpan {
    /// Decoded value reference (or `ABSENT_TEXT_REF` for boolean attributes).
    value: TextRef,
    /// Exclusive byte offset where the attribute ends in BOM-stripped source.
    span_end: HtmlBytePos,
    /// Final packed `NODE_FLAG_*` bitset for the attribute node.
    flags: NodeFlags,
}

/// Pure stateful HTML5 tree builder populating `HtmlArena` and `TokenBuffer` in one pass.
pub(in super::super) struct HtmlTreeBuilder<'a> {
    /// Borrowed UTF-8 HTML source text (after optional BOM).
    pub(super) source: SourceText<'a>,
    /// Optional leading BOM byte shift.
    pub(super) bom: Offset,
    /// Destination reusable flat arena.
    pub(super) arena: &'a mut HtmlArena,
    /// Current reader byte offset inside `source`.
    pub(in super::super) pos: HtmlBytePos,
    /// Start byte offset of current `<...` tag, comment, or doctype.
    pub(super) taglike_start: HtmlBytePos,
    /// Insertion phase for implied `<html>`/`<head>`/`<body>`.
    pub(super) phase: DocPhase,
    /// Open element stack (index 0 is never the `Document` root).
    pub(super) open_stack: Vec<OpenElement>,
    /// Index of the open or closed `<html>` element if created.
    pub(super) html_idx: NodeIdx,
    /// Index of the open or closed `<head>` element if created.
    pub(super) head_idx: NodeIdx,
    /// Index of the open or closed `<body>` element if created.
    pub(super) body_idx: NodeIdx,
    /// Token-kind presence mask accumulated in one pass.
    pub(super) present_mask: KindMask,
    /// Adjacent identical significant token-kind mask accumulated in one pass.
    pub(super) adjacent_mask: KindMask,
    /// Previous significant token kind for adjacency detection.
    pub(super) prev_sig_kind: PrevSigKind,
    /// Current text run accumulator.
    pub(super) cur_text: ByteBuf,
    /// Start byte offset of `cur_text`.
    pub(super) text_start: HtmlBytePos,
    /// End byte offset of `cur_text`.
    pub(super) text_end: HtmlBytePos,
    /// Current comment text accumulator.
    pub(in super::super) cur_comment: ByteBuf,
    /// Most recently emitted start tag name bytes (for RCDATA/RAWTEXT/SCRIPT end-tag matching).
    pub(super) last_start_tag: ByteBuf,
    /// Current tag kind.
    pub(super) cur_tag_kind: ActiveTagKind,
    /// Whether current start tag had a trailing `/`.
    pub(super) cur_tag_self_closing: Flag,
    /// Whether current end tag had attributes.
    pub(super) cur_tag_had_attrs: Flag,
    /// Current tag name bytes.
    pub(in super::super) cur_tag_name: ByteBuf,
    /// Staged attributes for the current start tag.
    pub(super) pending_attrs: Vec<PendingAttr>,
    /// Current attribute name bytes.
    pub(in super::super) cur_attr_name: ByteBuf,
    /// Start byte offset of current attribute name.
    pub(super) attr_name_start: HtmlBytePos,
    /// End byte offset of current attribute name.
    pub(in super::super) attr_name_end: HtmlBytePos,
    /// Whether `=` was seen for the current attribute.
    pub(in super::super) attr_has_value: Flag,
    /// Current attribute value bytes.
    pub(in super::super) cur_attr_val: ByteBuf,
    /// End byte offset of current attribute value.
    pub(in super::super) attr_val_end: HtmlBytePos,
    /// Current doctype name bytes.
    pub(in super::super) doctype_name: ByteBuf,
    /// Whether current doctype specified a public identifier.
    pub(super) doctype_has_public: Flag,
    /// Current doctype public identifier bytes.
    pub(in super::super) doctype_public: ByteBuf,
    /// Whether current doctype specified a system identifier.
    pub(super) doctype_has_system: Flag,
    /// Current doctype system identifier bytes.
    pub(in super::super) doctype_system: ByteBuf,
    /// Whether current doctype set force-quirks.
    pub(in super::super) doctype_force_quirks: Flag,
}

/// Construct a fresh `HtmlTreeBuilder` writing into `arena`.
pub(in super::super) fn create_builder<'a>(
    source: SourceText<'a>,
    bom: Offset,
    arena: &'a mut HtmlArena,
) -> HtmlTreeBuilder<'a> {
    HtmlTreeBuilder {
        source,
        bom,
        arena,
        pos: HtmlBytePos(0_usize),
        taglike_start: HtmlBytePos(0_usize),
        phase: DocPhase::BeforeHtml,
        open_stack: Vec::with_capacity(32_usize),
        html_idx: NONE_NODE,
        head_idx: NONE_NODE,
        body_idx: NONE_NODE,
        present_mask: EMPTY_KIND_MASK,
        adjacent_mask: EMPTY_KIND_MASK,
        prev_sig_kind: PrevSigKind::None,
        cur_text: ByteBuf(Vec::with_capacity(128_usize)),
        text_start: HtmlBytePos(0_usize),
        text_end: HtmlBytePos(0_usize),
        cur_comment: ByteBuf(Vec::with_capacity(64_usize)),
        last_start_tag: ByteBuf(Vec::with_capacity(16_usize)),
        cur_tag_kind: ActiveTagKind::None,
        cur_tag_self_closing: Flag::Lowered,
        cur_tag_had_attrs: Flag::Lowered,
        cur_tag_name: ByteBuf(Vec::with_capacity(16_usize)),
        pending_attrs: Vec::with_capacity(8_usize),
        cur_attr_name: ByteBuf(Vec::with_capacity(16_usize)),
        attr_name_start: HtmlBytePos(0_usize),
        attr_name_end: HtmlBytePos(0_usize),
        attr_has_value: Flag::Lowered,
        cur_attr_val: ByteBuf(Vec::with_capacity(64_usize)),
        attr_val_end: HtmlBytePos(0_usize),
        doctype_name: ByteBuf(Vec::with_capacity(16_usize)),
        doctype_has_public: Flag::Lowered,
        doctype_public: ByteBuf(Vec::new()),
        doctype_has_system: Flag::Lowered,
        doctype_system: ByteBuf(Vec::new()),
        doctype_force_quirks: Flag::Lowered,
    }
}

impl HtmlTreeBuilder<'_> {
    /// Current parent container receiving new DOM children.
    #[inline]
    pub(super) fn current_parent(&self) -> NodeIdx {
        self.open_stack
            .last()
            .map_or(NodeIdx(0_u32), |top| top.container_idx)
    }

    /// Namespace for a new child element inside the current open container.
    #[inline]
    pub(super) fn current_child_ns(&self) -> HtmlNamespace {
        let Some(top) = self.open_stack.last() else {
            return HtmlNamespace::Html;
        };
        if top.ns == HtmlNamespace::Html {
            return HtmlNamespace::Html;
        }
        let tag = match arena_ops::resolve_text(top.tag_name, self.source, &self.arena.slab) {
            Ok(slice) => slice.0,
            Err(_) => EMPTY_TEXT,
        };
        let is_html_integration = match top.ns {
            HtmlNamespace::Svg => SVG_HTML_INTEGRATION_TAGS.contains(&tag),
            HtmlNamespace::MathMl => MATHML_HTML_INTEGRATION_TAGS.contains(&tag),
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
    pub(super) fn record_token(
        &mut self,
        kind: Token,
        span: ByteSpan,
        significance: TokenSignificance,
    ) {
        if kind == Token::Characters
            && let (Some(last_span), Some(last_meta)) = (
                self.arena.tokens.spans.last_mut(),
                self.arena.tokens.meta.last_mut(),
            )
            && arena_ops::unpack_token_meta(*last_meta).kind == Token::Characters
            && span.start <= last_span.end
        {
            last_span.end = last_span.end.max(span.end);
            let last_sig = arena_ops::unpack_token_meta(*last_meta).significance;
            if last_sig == TokenSignificance::Trivia
                && significance == TokenSignificance::Significant
            {
                *last_meta =
                    arena_ops::pack_token_meta(Token::Characters, TokenSignificance::Significant);
                let bits = syntax_types::kind_bits(Kind::Token(Token::Characters));
                if self.prev_sig_kind == PrevSigKind::Kind(bits) {
                    self.adjacent_mask.extend([bits]);
                }
                self.prev_sig_kind = PrevSigKind::Kind(bits);
            }
            return;
        }
        arena_ops::push_token(&mut self.arena.tokens, kind, span, significance);
        let bits = syntax_types::kind_bits(Kind::Token(kind));
        self.present_mask.extend([bits]);
        if significance == TokenSignificance::Significant {
            if self.prev_sig_kind == PrevSigKind::Kind(bits) {
                self.adjacent_mask.extend([bits]);
            }
            self.prev_sig_kind = PrevSigKind::Kind(bits);
        }
    }

    /// Push an implied zero-span `<html>`, `<head>`, or `<body>` element onto `open_stack`.
    pub(super) fn push_implied_element(&mut self, tag: HtmlSlice<'_>) -> NodeIdx {
        let parent = self.current_parent();
        let name = arena_ops::intern_slab(self.arena, tag);
        let zero = ByteSpan {
            start: Offset::from(0_u32),
            end: Offset::from(0_u32),
        };
        let Ok(idx) = arena_ops::push_node(
            self.arena,
            ArenaNode {
                kind: ArenaNodeKind::Element,
                ns: HtmlNamespace::Html,
                flags: NodeFlags(0_u8),
                prefix_len: PrefixLen(0_u8),
                span: zero,
                name,
                value: ABSENT_TEXT_REF,
                first_child: NONE_NODE,
                last_child: NONE_NODE,
                next_sibling: NONE_NODE,
            },
        ) else {
            return parent;
        };
        arena_ops::append_child(self.arena, parent, idx);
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
    pub(super) fn ensure_html(&mut self) {
        if self.phase == DocPhase::BeforeHtml {
            self.html_idx = self.push_implied_element(HtmlSlice(TAG_HTML));
            self.phase = DocPhase::BeforeHead;
        }
    }

    /// Ensure implied `<html>`/`<head>`/`<body>` wrappers exist before body content.
    pub(super) fn ensure_body(&mut self) {
        if self.phase == DocPhase::InBody {
            return;
        }
        self.ensure_html();
        if self.phase == DocPhase::BeforeHead {
            self.head_idx = self.push_implied_element(HtmlSlice(TAG_HEAD));
            if let Some(closed) = self.open_stack.pop() {
                debug_assert_eq!(closed.implied, Flag::Raised, "popped head must be implied");
            }
            self.phase = DocPhase::AfterHead;
        } else if self.phase == DocPhase::InHead {
            self.close_head_if_open(ClosingEnd::Implicit);
            self.phase = DocPhase::AfterHead;
        } else {
            // Already `AfterHead`.
        }
        self.body_idx = self.push_implied_element(HtmlSlice(TAG_BODY));
        self.phase = DocPhase::InBody;
    }

    /// Pop `<head>` from `open_stack` if it is currently open.
    pub(super) fn close_head_if_open(&mut self, close_end: ClosingEnd) {
        if let Some(pos) = self.open_stack.iter().rposition(|open| {
            open.ns == HtmlNamespace::Html
                && arena_ops::resolve_text(open.tag_name, self.source, &self.arena.slab)
                    .is_ok_and(|name| name.0 == TAG_HEAD)
        }) {
            self.pop_open_down_to(StackDepth(pos), close_end);
        }
    }

    /// Pop open elements from `open_stack` down to `target_pos` (inclusive), updating end spans.
    pub(super) fn pop_open_down_to(&mut self, target_pos: StackDepth, closing_end: ClosingEnd) {
        while self.open_stack.len() > target_pos.0 {
            let Some(open) = self.open_stack.pop() else {
                break;
            };
            let is_target = self.open_stack.len() == target_pos.0;
            if open.implied == Flag::Lowered
                && let Ok(e_idx) = arena_ops::node_index(open.elem_idx)
            {
                let deep_end = self.last_descendant_end(open.container_idx);
                if let Some(node) = self.arena.nodes.get_mut(e_idx.0) {
                    if is_target
                        && let ClosingEnd::At(end_off) = closing_end
                        && end_off > node.span.end
                    {
                        node.span.end = end_off;
                    } else if deep_end > node.span.end {
                        node.span.end = deep_end;
                    } else {
                        // Existing span already covers descendants.
                    }
                }
            }
            if open.container_idx != open.elem_idx {
                self.update_fragment_span(open.container_idx);
            }
        }
    }

    /// Update a `<template>` `DocumentFragment` span to enclose its first through last child.
    fn update_fragment_span(&mut self, frag_idx: NodeIdx) {
        let Ok(f_idx) = arena_ops::node_index(frag_idx) else {
            return;
        };
        let Some((first_c, last_c)) = self
            .arena
            .nodes
            .get(f_idx.0)
            .map(|node| (node.first_child, node.last_child))
        else {
            return;
        };
        if let (Ok(fi), Ok(li)) = (
            arena_ops::node_index(first_c),
            arena_ops::node_index(last_c),
        ) && let (Some(first_node), Some(last_node)) =
            (self.arena.nodes.get(fi.0), self.arena.nodes.get(li.0))
        {
            let start = first_node.span.start;
            let end = last_node.span.end.max(start);
            if let Some(frag) = self.arena.nodes.get_mut(f_idx.0) {
                frag.span = ByteSpan { start, end };
            }
        }
    }

    /// Compute the furthest non-zero end offset among direct children of `container_idx`.
    fn last_descendant_end(&self, container_idx: NodeIdx) -> Offset {
        let Ok(c_idx) = arena_ops::node_index(container_idx) else {
            return Offset::from(0_u32);
        };
        let Some(last_child) = self.arena.nodes.get(c_idx.0).map(|node| node.last_child) else {
            return Offset::from(0_u32);
        };
        let Ok(l_idx) = arena_ops::node_index(last_child) else {
            return Offset::from(0_u32);
        };
        if let Some(node) = self.arena.nodes.get(l_idx.0) {
            node.span.end
        } else {
            Offset::from(0_u32)
        }
    }

    /// Flush buffered character bytes as a lexical token and DOM `Text` node.
    pub(super) fn flush_text(&mut self) {
        if self.cur_text.0.is_empty() {
            return;
        }
        let span = schemas::offset_span(self.text_start.0, self.text_end.0, self.bom);
        let has_non_ws = self
            .cur_text
            .0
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
            self.cur_text.0.clear();
            if self.cur_text.0.capacity() > RETAIN_SCRATCH_CAP {
                self.cur_text.0.shrink_to(RETAIN_SCRATCH_CAP);
            }
            return;
        }

        let decoded_str = String::from_utf8_lossy(&self.cur_text.0);
        let raw_slice = if let Some(slice) = self.source.0.get(self.text_start.0..self.text_end.0) {
            slice
        } else {
            EMPTY_TEXT
        };
        let escaped = raw_slice.contains('&') && raw_slice != decoded_str.as_ref();
        let value_ref = arena_ops::store_text(
            self.arena,
            self.source,
            self.text_start,
            self.text_end,
            HtmlSlice(&decoded_str),
        );
        let flags = if escaped {
            NodeFlags(NODE_FLAG_ESCAPED)
        } else {
            NodeFlags(0_u8)
        };
        let parent = self.current_parent();
        if let Ok(idx) = arena_ops::push_node(
            self.arena,
            ArenaNode {
                kind: ArenaNodeKind::Text,
                ns: HtmlNamespace::Html,
                flags,
                prefix_len: PrefixLen(0_u8),
                span,
                name: ABSENT_TEXT_REF,
                value: value_ref,
                first_child: NONE_NODE,
                last_child: NONE_NODE,
                next_sibling: NONE_NODE,
            },
        ) {
            arena_ops::append_child(self.arena, parent, idx);
        }
        self.cur_text.0.clear();
        if self.cur_text.0.capacity() > RETAIN_SCRATCH_CAP {
            self.cur_text.0.shrink_to(RETAIN_SCRATCH_CAP);
        }
    }

    /// Resolve an explicit `=` attribute value's decoded `TextRef`, closing span offset, and flags.
    fn resolve_attr_value(&mut self, base_flags: NodeFlags) -> AttrValueSpan {
        if self.attr_has_value == Flag::Lowered {
            return AttrValueSpan {
                value: ABSENT_TEXT_REF,
                span_end: self.attr_name_end,
                flags: base_flags,
            };
        }
        let mut flags = base_flags.0 | NODE_FLAG_HAS_VALUE;
        let bytes = self.source.0.as_bytes();
        let mut cursor = self.attr_name_end.0;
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
            let r_end = self.attr_val_end.0.max(r_start);
            let closing = if bytes.get(r_end).copied() == quote {
                r_end.saturating_add(1_usize)
            } else {
                r_end
            };
            (r_start, r_end, closing)
        } else {
            let r_start = cursor;
            let r_end = self.attr_val_end.0.max(r_start);
            (r_start, r_end, r_end)
        };
        let decoded_cow = String::from_utf8_lossy(&self.cur_attr_val.0);
        let raw_slice = if let Some(slice) = self.source.0.get(raw_start..raw_end) {
            slice
        } else {
            EMPTY_TEXT
        };
        if raw_slice.contains('&') && raw_slice != decoded_cow.as_ref() {
            flags |= NODE_FLAG_ESCAPED;
        }
        let value = arena_ops::store_text(
            self.arena,
            self.source,
            HtmlBytePos(raw_start),
            HtmlBytePos(raw_end),
            HtmlSlice(&decoded_cow),
        );
        AttrValueSpan {
            value,
            span_end: HtmlBytePos(end_byte),
            flags: NodeFlags(flags),
        }
    }

    /// Stage the currently accumulated attribute into `pending_attrs`.
    pub(super) fn flush_current_attr(&mut self, elem_ns: HtmlNamespace) {
        if self.cur_attr_name.0.is_empty() {
            return;
        }
        if self.cur_tag_kind != ActiveTagKind::Start {
            self.cur_attr_name.0.clear();
            if self.cur_attr_name.0.capacity() > RETAIN_SCRATCH_CAP {
                self.cur_attr_name.0.shrink_to(RETAIN_SCRATCH_CAP);
            }
            self.cur_attr_val.0.clear();
            if self.cur_attr_val.0.capacity() > RETAIN_SCRATCH_CAP {
                self.cur_attr_val.0.shrink_to(RETAIN_SCRATCH_CAP);
            }
            self.attr_has_value = Flag::Lowered;
            return;
        }
        let name_cow = String::from_utf8_lossy(&self.cur_attr_name.0);
        let name_str = name_cow.as_ref();
        let is_dup = self.pending_attrs.iter().any(|existing| {
            arena_ops::resolve_text(existing.name, self.source, &self.arena.slab)
                .is_ok_and(|prev| prev.0 == name_str)
        });
        if is_dup {
            let diag = schemas::offset_span(self.attr_name_start.0, self.attr_name_end.0, self.bom);
            self.arena.diagnostics.push(diag);
        }

        let ForeignAttrNs {
            ns: attr_ns,
            prefix_len,
        } = schemas::foreign_attr_namespace(elem_ns, name_str);
        let name_ref = arena_ops::store_text(
            self.arena,
            self.source,
            self.attr_name_start,
            self.attr_name_end,
            HtmlSlice(name_str),
        );
        drop(name_cow);

        let base_flags = if attr_ns == HtmlNamespace::Html {
            NodeFlags(0_u8)
        } else {
            NodeFlags(NODE_FLAG_FOREIGN_NS)
        };
        let resolved = self.resolve_attr_value(base_flags);
        let span = schemas::offset_span(self.attr_name_start.0, resolved.span_end.0, self.bom);
        self.pending_attrs.push(PendingAttr {
            name: name_ref,
            value: resolved.value,
            span,
            ns: attr_ns,
            flags: resolved.flags,
            prefix_len,
        });
        self.cur_attr_name.0.clear();
        if self.cur_attr_name.0.capacity() > RETAIN_SCRATCH_CAP {
            self.cur_attr_name.0.shrink_to(RETAIN_SCRATCH_CAP);
        }
        self.cur_attr_val.0.clear();
        if self.cur_attr_val.0.capacity() > RETAIN_SCRATCH_CAP {
            self.cur_attr_val.0.shrink_to(RETAIN_SCRATCH_CAP);
        }
        self.attr_has_value = Flag::Lowered;
    }
}
