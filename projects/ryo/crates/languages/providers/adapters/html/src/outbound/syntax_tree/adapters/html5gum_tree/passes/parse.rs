//! Single-pass WHATWG HTML5 tokenizer callbacks and entry point for `html5gum_tree`.

use super::super::constants::RETAIN_SCRATCH_CAP;
use super::super::schemas;
use super::super::types::{
    ArenaNode, ArenaNodeKind, DoctypeIdent, DoctypeQuirkForce, HtmlArena, HtmlBytePos,
    HtmlByteSlice, HtmlNamespace, HtmlSlice, NodeFlags, NodeIdx, PrefixLen, StackDepth,
};
use super::arena_ops::{self, ABSENT_TEXT_REF, NONE_NODE};
use super::parse_state::{ActiveTagKind, ClosingEnd, DocPhase, HtmlTreeBuilder};
use super::parse_tree::NextLexerState;
use crate::domain::tokens::types::Token;
use html5gum::Error as GumError;
use ryo_language::walk::concepts::syntax_tree::schema::{
    MaskAvailability, TokenKindMasks, TokenSignificance,
};
use ryo_language::{ByteSpan, Flag, Offset};

impl HtmlTreeBuilder<'_> {
    /// Clear the remembered last start tag name buffer.
    pub(in super::super) fn clear_last_start_tag(&mut self) {
        self.last_start_tag.0.clear();
        if self.last_start_tag.0.capacity() > RETAIN_SCRATCH_CAP {
            self.last_start_tag.0.shrink_to(RETAIN_SCRATCH_CAP);
        }
    }

    /// Replace the remembered last start tag name with `bytes`.
    pub(in super::super) fn set_last_start_tag_bytes(&mut self, bytes: HtmlByteSlice<'_>) {
        self.clear_last_start_tag();
        self.last_start_tag.0.extend_from_slice(bytes.0);
    }

    /// Flush remaining text, close open elements, and finalize token masks at EOF.
    pub(in super::super) fn finish_eof(&mut self) {
        self.flush_text();
        self.pop_open_down_to(StackDepth(0_usize), ClosingEnd::Implicit);
        self.arena.token_masks = TokenKindMasks {
            availability: MaskAvailability::Supported,
            present: self.present_mask,
            adjacent: self.adjacent_mask,
        };
    }

    /// Record a recoverable HTML5 parse diagnostic at the current reader offset.
    pub(in super::super) fn record_parse_error(&mut self, error: GumError) {
        debug_assert!(
            !error.as_str().is_empty(),
            "html5gum error message must be non-empty"
        );
        let diag = schemas::offset_span(self.pos.0, self.pos.0, self.bom);
        self.arena.diagnostics.push(diag);
    }

    /// Mark the start of a character-data run when the text accumulator is empty.
    #[inline]
    pub(in super::super) fn begin_text_run(&mut self) {
        if self.cur_text.0.is_empty() {
            self.text_start = self.pos;
        }
    }

    /// Append character-data bytes to the current text run.
    #[inline]
    pub(in super::super) fn push_text_bytes(&mut self, bytes: HtmlByteSlice<'_>) {
        self.text_end = self.pos;
        self.cur_text.0.extend_from_slice(bytes.0);
    }

    /// Record the opening `<` byte offset of a tag, comment, or doctype.
    pub(in super::super) fn begin_taglike(&mut self) {
        self.taglike_start = HtmlBytePos(self.pos.0.saturating_sub(1_usize));
    }

    /// Reset tag staging buffers for a new start or end tag.
    pub(in super::super) fn begin_tag(&mut self, kind: ActiveTagKind) {
        self.flush_text();
        self.cur_tag_kind = kind;
        self.cur_tag_self_closing = Flag::Lowered;
        self.cur_tag_had_attrs = Flag::Lowered;
        self.cur_tag_name.0.clear();
        if self.cur_tag_name.0.capacity() > RETAIN_SCRATCH_CAP {
            self.cur_tag_name.0.shrink_to(RETAIN_SCRATCH_CAP);
        }
        self.pending_attrs.clear();
        if self.pending_attrs.capacity() > RETAIN_SCRATCH_CAP {
            self.pending_attrs.shrink_to(RETAIN_SCRATCH_CAP);
        }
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

    /// Flush text and clear the comment accumulator before a comment or processing instruction.
    pub(in super::super) fn begin_comment(&mut self) {
        self.flush_text();
        self.cur_comment.0.clear();
        if self.cur_comment.0.capacity() > RETAIN_SCRATCH_CAP {
            self.cur_comment.0.shrink_to(RETAIN_SCRATCH_CAP);
        }
    }

    /// Flush text and reset doctype staging buffers.
    pub(in super::super) fn begin_doctype(&mut self) {
        self.flush_text();
        self.doctype_name.0.clear();
        if self.doctype_name.0.capacity() > RETAIN_SCRATCH_CAP {
            self.doctype_name.0.shrink_to(RETAIN_SCRATCH_CAP);
        }
        self.doctype_has_public = Flag::Lowered;
        self.doctype_public.0.clear();
        if self.doctype_public.0.capacity() > RETAIN_SCRATCH_CAP {
            self.doctype_public.0.shrink_to(RETAIN_SCRATCH_CAP);
        }
        self.doctype_has_system = Flag::Lowered;
        self.doctype_system.0.clear();
        if self.doctype_system.0.capacity() > RETAIN_SCRATCH_CAP {
            self.doctype_system.0.shrink_to(RETAIN_SCRATCH_CAP);
        }
        self.doctype_force_quirks = Flag::Lowered;
    }

    /// Finalize the active start or end tag and return any requested lexer state transition.
    pub(in super::super) fn complete_current_tag(&mut self) -> NextLexerState {
        let next = match self.cur_tag_kind {
            ActiveTagKind::Start => self.finish_start_tag(),
            ActiveTagKind::End => {
                self.finish_end_tag();
                NextLexerState::Keep
            }
            ActiveTagKind::None => NextLexerState::Keep,
        };
        self.cur_tag_kind = ActiveTagKind::None;
        if let NextLexerState::Switch(_) = next {
            self.begin_text_run();
        }
        next
    }

    /// Finalize the active comment or processing instruction into `arena`.
    pub(in super::super) fn complete_current_comment(&mut self) {
        let span = schemas::offset_span(self.taglike_start.0, self.pos.0, self.bom);
        self.record_token(Token::Comment, span, TokenSignificance::Trivia);

        let decoded_cow = String::from_utf8_lossy(&self.cur_comment.0);
        let raw_body_start = self.taglike_start.0.saturating_add(4_usize);
        let raw_body_end = self.pos.0.saturating_sub(3_usize).max(raw_body_start);
        let val_ref = arena_ops::store_text(
            self.arena,
            self.source,
            HtmlBytePos(raw_body_start),
            HtmlBytePos(raw_body_end),
            HtmlSlice(&decoded_cow),
        );
        let parent = self.current_parent();
        if let Ok(idx) = arena_ops::push_node(
            self.arena,
            ArenaNode {
                kind: ArenaNodeKind::Comment,
                ns: HtmlNamespace::Html,
                flags: NodeFlags(0_u8),
                prefix_len: PrefixLen(0_u8),
                span,
                name: ABSENT_TEXT_REF,
                value: val_ref,
                first_child: NONE_NODE,
                last_child: NONE_NODE,
                next_sibling: NONE_NODE,
            },
        ) {
            arena_ops::append_child(self.arena, parent, idx);
        }
        self.cur_comment.0.clear();
        if self.cur_comment.0.capacity() > RETAIN_SCRATCH_CAP {
            self.cur_comment.0.shrink_to(RETAIN_SCRATCH_CAP);
        }
    }

    /// Finalize the active DOCTYPE declaration into `arena` and update document quirks kind.
    pub(in super::super) fn complete_current_doctype(&mut self) {
        let span = schemas::offset_span(self.taglike_start.0, self.pos.0, self.bom);
        self.record_token(Token::Doctype, span, TokenSignificance::Significant);

        let name_cow = String::from_utf8_lossy(&self.doctype_name.0);
        let pub_cow = (self.doctype_has_public == Flag::Raised)
            .then(|| String::from_utf8_lossy(&self.doctype_public.0));
        let sys_cow = (self.doctype_has_system == Flag::Raised)
            .then(|| String::from_utf8_lossy(&self.doctype_system.0));
        let pub_ident = match pub_cow.as_deref() {
            Some(text) => DoctypeIdent::Present(HtmlSlice(text)),
            None => DoctypeIdent::Absent,
        };
        let sys_ident = match sys_cow.as_deref() {
            Some(text) => DoctypeIdent::Present(HtmlSlice(text)),
            None => DoctypeIdent::Absent,
        };
        let quirk_force = if self.doctype_force_quirks == Flag::Raised {
            DoctypeQuirkForce::Forced
        } else {
            DoctypeQuirkForce::Normal
        };
        if self.phase == DocPhase::BeforeHtml {
            self.arena.mode = schemas::resolve_doctype_quirks(
                HtmlSlice(&name_cow),
                pub_ident,
                sys_ident,
                quirk_force,
            );
        }
        let name_ref = if name_cow.is_empty() {
            ABSENT_TEXT_REF
        } else {
            arena_ops::intern_slab(self.arena, HtmlSlice(&name_cow))
        };
        let pub_ref = match pub_ident {
            DoctypeIdent::Present(text) => arena_ops::intern_slab(self.arena, text),
            DoctypeIdent::Absent => ABSENT_TEXT_REF,
        };
        if let Ok(idx) = arena_ops::push_node(
            self.arena,
            ArenaNode {
                kind: ArenaNodeKind::DocumentType,
                ns: HtmlNamespace::Html,
                flags: NodeFlags(0_u8),
                prefix_len: PrefixLen(0_u8),
                span,
                name: name_ref,
                value: pub_ref,
                first_child: NONE_NODE,
                last_child: NONE_NODE,
                next_sibling: NONE_NODE,
            },
        ) {
            arena_ops::append_child(self.arena, NodeIdx(0_u32), idx);
        }
    }

    /// Mark the active tag self-closing, or record a diagnostic on a self-closing end tag.
    pub(in super::super) fn mark_self_closing(&mut self) {
        if self.cur_tag_kind == ActiveTagKind::End {
            let diag = schemas::offset_span(self.pos.0, self.pos.0, self.bom);
            self.arena.diagnostics.push(diag);
        } else {
            self.cur_tag_self_closing = Flag::Raised;
        }
    }

    /// Flush any preceding attribute and begin staging a new attribute on the current tag.
    pub(in super::super) fn begin_attribute(&mut self) {
        let parent_ns = self.current_child_ns();
        self.flush_current_attr(parent_ns);
        self.cur_tag_had_attrs = Flag::Raised;
        self.attr_name_start = HtmlBytePos(self.pos.0.saturating_sub(1_usize));
        self.attr_name_end = self.pos;
        self.attr_has_value = Flag::Lowered;
        self.cur_attr_name.0.clear();
        if self.cur_attr_name.0.capacity() > RETAIN_SCRATCH_CAP {
            self.cur_attr_name.0.shrink_to(RETAIN_SCRATCH_CAP);
        }
        self.cur_attr_val.0.clear();
        if self.cur_attr_val.0.capacity() > RETAIN_SCRATCH_CAP {
            self.cur_attr_val.0.shrink_to(RETAIN_SCRATCH_CAP);
        }
    }

    /// Replace the doctype public identifier buffer with `value`.
    pub(in super::super) fn set_doctype_public(&mut self, value: HtmlByteSlice<'_>) {
        self.doctype_has_public = Flag::Raised;
        self.doctype_public.0.clear();
        if self.doctype_public.0.capacity() > RETAIN_SCRATCH_CAP {
            self.doctype_public.0.shrink_to(RETAIN_SCRATCH_CAP);
        }
        self.doctype_public.0.extend_from_slice(value.0);
    }

    /// Replace the doctype system identifier buffer with `value`.
    pub(in super::super) fn set_doctype_system(&mut self, value: HtmlByteSlice<'_>) {
        self.doctype_has_system = Flag::Raised;
        self.doctype_system.0.clear();
        if self.doctype_system.0.capacity() > RETAIN_SCRATCH_CAP {
            self.doctype_system.0.shrink_to(RETAIN_SCRATCH_CAP);
        }
        self.doctype_system.0.extend_from_slice(value.0);
    }

    /// Whether the active end tag matches the most recently emitted start tag name.
    pub(in super::super) fn is_appropriate_end_tag(&self) -> Flag {
        let matched = self.cur_tag_kind == ActiveTagKind::End
            && !self.last_start_tag.0.is_empty()
            && self.last_start_tag.0 == self.cur_tag_name.0;
        if matched { Flag::Raised } else { Flag::Lowered }
    }

    /// Whether the current open element is in a foreign (SVG or `MathML`) namespace.
    pub(in super::super) fn is_in_foreign_namespace(&self) -> Flag {
        if self.current_child_ns() != HtmlNamespace::Html {
            Flag::Raised
        } else {
            Flag::Lowered
        }
    }
}

/// Reset `arena` and insert the `Document` root node at slot `0` before tokenizing.
pub(in super::super) fn prepare_document_root(source_len: Offset, arena: &mut HtmlArena) {
    arena_ops::clear_and_trim_arena(arena);
    let root_span = ByteSpan {
        start: Offset::from(0_u32),
        end: source_len,
    };
    let root_ok = arena_ops::push_node(
        arena,
        ArenaNode {
            kind: ArenaNodeKind::Document,
            ns: HtmlNamespace::Html,
            flags: NodeFlags(0_u8),
            prefix_len: PrefixLen(0_u8),
            span: root_span,
            name: ABSENT_TEXT_REF,
            value: ABSENT_TEXT_REF,
            first_child: NONE_NODE,
            last_child: NONE_NODE,
            next_sibling: NONE_NODE,
        },
    );
    debug_assert_eq!(
        root_ok,
        Ok(NodeIdx(0_u32)),
        "document root must occupy slot 0"
    );
}
