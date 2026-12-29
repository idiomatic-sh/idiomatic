//! `html5gum::Emitter` implementation for [`FlatHtmlEmitter`].

use super::super::super::schemas;
use super::super::super::types::{ArenaNode, ArenaNodeKind, HtmlNamespace, NodeIdx, TextRef};
use super::{ActiveTagKind, DocPhase, FlatHtmlEmitter};
use crate::domain::tokens::types::Token;
use core::convert::Infallible;
use html5gum::{Emitter, Error as GumError, State};
use ryo_language::Flag;
use ryo_language::walk::concepts::syntax_tree::schema::{
    MaskAvailability, TokenKindMasks, TokenSignificance,
};

impl Emitter for FlatHtmlEmitter<'_> {
    type Token = Infallible;

    #[inline]
    fn move_position(&mut self, offset: isize) {
        self.pos = self.pos.saturating_add_signed(offset);
    }

    fn set_last_start_tag(&mut self, last_start_tag: Option<&[u8]>) {
        self.last_start_tag.clear();
        if let Some(bytes) = last_start_tag {
            self.last_start_tag.extend_from_slice(bytes);
        }
    }

    fn emit_eof(&mut self) {
        self.flush_text();
        self.pop_open_down_to(0_usize, None);
        self.arena.token_masks = TokenKindMasks {
            availability: MaskAvailability::Supported,
            present: self.present_mask,
            adjacent: self.adjacent_mask,
        };
    }

    fn emit_error(&mut self, error: GumError) {
        debug_assert!(
            !error.as_str().is_empty(),
            "html5gum error message must be non-empty"
        );
        let diag = schemas::offset_span(self.pos, self.pos, self.bom);
        self.arena.diagnostics.push(diag);
    }

    #[inline]
    fn pop_token(&mut self) -> Option<Self::Token> {
        None
    }

    #[inline]
    fn init_string(&mut self) {
        if self.cur_text.is_empty() {
            self.text_start = self.pos;
        }
    }

    #[inline]
    fn emit_string(&mut self, c: &[u8]) {
        self.text_end = self.pos;
        self.cur_text.extend_from_slice(c);
    }

    fn start_open_tag(&mut self) {
        self.taglike_start = self.pos.saturating_sub(1_usize);
    }

    fn init_start_tag(&mut self) {
        self.flush_text();
        self.cur_tag_kind = ActiveTagKind::Start;
        self.cur_tag_self_closing = Flag::Lowered;
        self.cur_tag_had_attrs = Flag::Lowered;
        self.cur_tag_name.clear();
        self.pending_attrs.clear();
        self.cur_attr_name.clear();
        self.cur_attr_val.clear();
        self.attr_has_value = Flag::Lowered;
    }

    fn init_end_tag(&mut self) {
        self.flush_text();
        self.cur_tag_kind = ActiveTagKind::End;
        self.cur_tag_self_closing = Flag::Lowered;
        self.cur_tag_had_attrs = Flag::Lowered;
        self.cur_tag_name.clear();
        self.pending_attrs.clear();
        self.cur_attr_name.clear();
        self.cur_attr_val.clear();
        self.attr_has_value = Flag::Lowered;
    }

    fn init_comment(&mut self) {
        self.flush_text();
        self.cur_comment.clear();
    }

    fn init_doctype(&mut self) {
        self.flush_text();
        self.doctype_name.clear();
        self.doctype_has_public = Flag::Lowered;
        self.doctype_public.clear();
        self.doctype_has_system = Flag::Lowered;
        self.doctype_system.clear();
        self.doctype_force_quirks = Flag::Lowered;
    }

    fn init_processing_instruction(&mut self) {
        self.flush_text();
        self.cur_comment.clear();
    }

    fn emit_current_tag(&mut self) -> Option<State> {
        let next = match self.cur_tag_kind {
            ActiveTagKind::Start => self.finish_start_tag(),
            ActiveTagKind::End => {
                self.finish_end_tag();
                None
            }
            ActiveTagKind::None => None,
        };
        self.cur_tag_kind = ActiveTagKind::None;
        if next.is_some() {
            self.init_string();
        }
        next
    }

    fn emit_current_comment(&mut self) {
        let span = schemas::offset_span(self.taglike_start, self.pos, self.bom);
        self.record_token(Token::Comment, span, TokenSignificance::Trivia);

        let decoded_cow = String::from_utf8_lossy(&self.cur_comment);
        let raw_body_start = self.taglike_start.saturating_add(4_usize);
        let raw_body_end = self.pos.saturating_sub(3_usize).max(raw_body_start);
        let val_ref =
            self.arena
                .store_text(self.source, raw_body_start, raw_body_end, &decoded_cow);
        let parent = self.current_parent();
        if let Ok(idx) = self.arena.push_node(ArenaNode {
            kind: ArenaNodeKind::Comment,
            ns: HtmlNamespace::Html,
            flags: 0_u8,
            prefix_len: 0_u8,
            span,
            name: TextRef::ABSENT,
            value: val_ref,
            first_child: NodeIdx::NONE,
            last_child: NodeIdx::NONE,
            next_sibling: NodeIdx::NONE,
        }) {
            self.arena.append_child(parent, idx);
        }
        self.cur_comment.clear();
    }

    fn emit_current_doctype(&mut self) {
        let span = schemas::offset_span(self.taglike_start, self.pos, self.bom);
        self.record_token(Token::Doctype, span, TokenSignificance::Significant);

        let name_cow = String::from_utf8_lossy(&self.doctype_name);
        let pub_cow = (self.doctype_has_public == Flag::Raised)
            .then(|| String::from_utf8_lossy(&self.doctype_public));
        let sys_cow = (self.doctype_has_system == Flag::Raised)
            .then(|| String::from_utf8_lossy(&self.doctype_system));
        if self.phase == DocPhase::BeforeHtml {
            self.arena.mode = schemas::resolve_doctype_mode(
                &name_cow,
                pub_cow.as_deref(),
                sys_cow.as_deref(),
                self.doctype_force_quirks,
            );
        }
        let name_ref = if name_cow.is_empty() {
            TextRef::ABSENT
        } else {
            self.arena.intern_slab(&name_cow)
        };
        let pub_ref = pub_cow
            .as_deref()
            .map_or(TextRef::ABSENT, |text| self.arena.intern_slab(text));
        if let Ok(idx) = self.arena.push_node(ArenaNode {
            kind: ArenaNodeKind::DocumentType,
            ns: HtmlNamespace::Html,
            flags: 0_u8,
            prefix_len: 0_u8,
            span,
            name: name_ref,
            value: pub_ref,
            first_child: NodeIdx::NONE,
            last_child: NodeIdx::NONE,
            next_sibling: NodeIdx::NONE,
        }) {
            self.arena.append_child(NodeIdx(0_u32), idx);
        }
    }

    fn emit_current_processing_instruction(&mut self) {
        self.emit_current_comment();
    }

    fn set_self_closing(&mut self) {
        if self.cur_tag_kind == ActiveTagKind::End {
            let diag = schemas::offset_span(self.pos, self.pos, self.bom);
            self.arena.diagnostics.push(diag);
        } else {
            self.cur_tag_self_closing = Flag::Raised;
        }
    }

    fn set_force_quirks(&mut self) {
        self.doctype_force_quirks = Flag::Raised;
    }

    fn push_tag_name(&mut self, s: &[u8]) {
        self.cur_tag_name.extend_from_slice(s);
    }

    fn push_comment(&mut self, s: &[u8]) {
        self.cur_comment.extend_from_slice(s);
    }

    fn push_doctype_name(&mut self, s: &[u8]) {
        self.doctype_name.extend_from_slice(s);
    }

    fn init_attribute(&mut self) {
        let parent_ns = self.current_child_ns();
        self.flush_current_attr(parent_ns);
        self.cur_tag_had_attrs = Flag::Raised;
        self.attr_name_start = self.pos.saturating_sub(1_usize);
        self.attr_name_end = self.pos;
        self.attr_has_value = Flag::Lowered;
        self.cur_attr_name.clear();
        self.cur_attr_val.clear();
    }

    fn push_attribute_name(&mut self, s: &[u8]) {
        self.cur_attr_name.extend_from_slice(s);
        self.attr_name_end = self.pos;
    }

    fn init_attribute_value(&mut self) {
        self.attr_has_value = Flag::Raised;
        self.attr_val_end = self.pos;
    }

    fn push_attribute_value(&mut self, s: &[u8]) {
        self.cur_attr_val.extend_from_slice(s);
        self.attr_val_end = self.pos;
    }

    fn set_doctype_public_identifier(&mut self, value: &[u8]) {
        self.doctype_has_public = Flag::Raised;
        self.doctype_public.clear();
        self.doctype_public.extend_from_slice(value);
    }

    fn set_doctype_system_identifier(&mut self, value: &[u8]) {
        self.doctype_has_system = Flag::Raised;
        self.doctype_system.clear();
        self.doctype_system.extend_from_slice(value);
    }

    fn push_doctype_public_identifier(&mut self, s: &[u8]) {
        self.doctype_public.extend_from_slice(s);
    }

    fn push_doctype_system_identifier(&mut self, s: &[u8]) {
        self.doctype_system.extend_from_slice(s);
    }

    fn push_processing_instruction_target(&mut self, value: &[u8]) {
        self.cur_comment.extend_from_slice(value);
    }

    fn push_processing_instruction_data(&mut self, value: &[u8]) {
        self.cur_comment.extend_from_slice(value);
    }

    fn current_is_appropriate_end_tag_token(&mut self) -> bool {
        self.cur_tag_kind == ActiveTagKind::End
            && !self.last_start_tag.is_empty()
            && self.last_start_tag == self.cur_tag_name
    }

    fn adjusted_current_node_present_but_not_in_html_namespace(&mut self) -> bool {
        self.current_child_ns() != HtmlNamespace::Html
    }
}
