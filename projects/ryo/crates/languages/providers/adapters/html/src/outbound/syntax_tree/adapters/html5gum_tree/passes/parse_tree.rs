//! Tree-construction implicit closing and start/end tag handlers for `HtmlTreeBuilder`.

use super::super::constants::{
    EMPTY_TEXT, RAWTEXT_TAGS, RETAIN_SCRATCH_CAP, TAG_BODY, TAG_FRAMESET, TAG_HEAD, TAG_HTML,
    TAG_MATH, TAG_PLAINTEXT, TAG_SCRIPT, TAG_SVG, TAG_TABLE, TAG_TBODY, TAG_TD, TAG_TEMPLATE,
    TAG_TEXTAREA, TAG_TH, TAG_TITLE, TAG_TR,
};
use super::super::schemas;
use super::super::types::{
    ArenaNode, ArenaNodeKind, CloseTagMatch, HtmlBytePos, HtmlNamespace, HtmlSlice,
    ImplicitCloseRule, NodeFlags, NodeIdx, PrefixLen, SecondaryCloseRule, StackDepth, SvgTagName,
    TextRef,
};
use super::arena_ops::{self, ABSENT_TEXT_REF, NONE_NODE};
use super::parse_state::{ClosingEnd, DocPhase, HtmlTreeBuilder, OpenElement};
use crate::domain::tokens::types::Token;
use html5gum::State;
use ryo_language::walk::concepts::syntax_tree::schema::TokenSignificance;
use ryo_language::{ByteSpan, Flag, Offset};

/// Optional lexer state transition requested after completing a start tag.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in super::super) enum NextLexerState {
    /// Continue in default Data state.
    Keep,
    /// Transition `html5gum` into the requested raw/script/rcdata state.
    Switch(State),
}

impl HtmlTreeBuilder<'_> {
    /// Close the nearest matching open HTML element for `rule` before hitting a scope barrier.
    fn close_rule_in_scope(&mut self, rule: ImplicitCloseRule) {
        let mut found = None;
        for (idx, open) in self.open_stack.iter().enumerate().rev() {
            if open.ns != HtmlNamespace::Html {
                continue;
            }
            let name = match arena_ops::resolve_text(open.tag_name, self.source, &self.arena.slab) {
                Ok(slice) => slice,
                Err(_) => HtmlSlice(EMPTY_TEXT),
            };
            match schemas::classify_close_tag(rule, name) {
                CloseTagMatch::Target => {
                    found = Some(idx);
                    break;
                }
                CloseTagMatch::Stop => break,
                CloseTagMatch::Continue => {}
            }
        }
        if let Some(pos) = found {
            self.pop_open_down_to(StackDepth(pos), ClosingEnd::Implicit);
        }
    }

    /// Update document insertion phase and implied wrappers before opening `tag_name`.
    fn prepare_start_tag_context(&mut self, elem_ns: HtmlNamespace, tag_name: HtmlSlice<'_>) {
        if elem_ns != HtmlNamespace::Html {
            if self.phase != DocPhase::InBody {
                self.ensure_body();
            }
            return;
        }
        if tag_name.0 == TAG_HTML {
            if self.phase == DocPhase::BeforeHtml {
                self.phase = DocPhase::BeforeHead;
            }
        } else if tag_name.0 == TAG_HEAD {
            self.ensure_html();
            if self.phase == DocPhase::BeforeHead {
                self.phase = DocPhase::InHead;
            }
        } else if tag_name.0 == TAG_BODY || tag_name.0 == TAG_FRAMESET {
            self.ensure_html();
            if self.phase == DocPhase::BeforeHead {
                self.head_idx = self.push_implied_element(HtmlSlice(TAG_HEAD));
                if let Some(closed) = self.open_stack.pop() {
                    debug_assert_eq!(closed.implied, Flag::Raised, "popped head must be implied");
                }
            } else if self.phase == DocPhase::InHead {
                self.close_head_if_open(ClosingEnd::Implicit);
            } else {
                // Already `AfterHead` or `InBody`.
            }
            self.phase = DocPhase::InBody;
        } else if matches!(self.phase, DocPhase::BeforeHtml | DocPhase::BeforeHead)
            && schemas::is_head_element(tag_name.0) == Flag::Raised
        {
            self.ensure_html();
            self.head_idx = self.push_implied_element(HtmlSlice(TAG_HEAD));
            self.phase = DocPhase::InHead;
        } else if (self.phase != DocPhase::InHead && self.phase != DocPhase::InBody)
            || (self.phase == DocPhase::InHead
                && schemas::is_head_element(tag_name.0) == Flag::Lowered)
        {
            self.ensure_body();
        } else {
            // Element fits current `InHead` or `InBody` phase.
        }
        if schemas::closes_open_p(tag_name.0) == Flag::Raised {
            self.close_rule_in_scope(ImplicitCloseRule::Paragraph);
        }
        if let SecondaryCloseRule::Rule(rule) = schemas::secondary_close_rule(tag_name) {
            self.close_rule_in_scope(rule);
        }
        if (tag_name.0 == TAG_TR || tag_name.0 == TAG_TD || tag_name.0 == TAG_TH)
            && self.open_stack.last().is_some_and(|top| {
                top.ns == HtmlNamespace::Html
                    && arena_ops::resolve_text(top.tag_name, self.source, &self.arena.slab)
                        .is_ok_and(|name| name.0 == TAG_TABLE)
            })
        {
            let tbody = self.push_implied_element(HtmlSlice(TAG_TBODY));
            debug_assert_ne!(tbody, NONE_NODE, "implied tbody must be inserted");
        }
    }

    /// Push an open element frame (and `<template>` fragment container when applicable).
    fn push_open_element_if_needed(
        &mut self,
        elem_idx: NodeIdx,
        elem_ns: HtmlNamespace,
        tag_name: HtmlSlice<'_>,
        name_ref: TextRef,
    ) {
        let is_void =
            elem_ns == HtmlNamespace::Html && schemas::is_void_element(tag_name.0) == Flag::Raised;
        let is_foreign_self_closing =
            elem_ns != HtmlNamespace::Html && self.cur_tag_self_closing == Flag::Raised;
        if is_void || is_foreign_self_closing {
            return;
        }
        let container_idx = if elem_ns == HtmlNamespace::Html && tag_name.0 == TAG_TEMPLATE {
            let zero = ByteSpan {
                start: Offset::from(0_u32),
                end: Offset::from(0_u32),
            };
            if let Ok(frag_idx) = arena_ops::push_node(
                self.arena,
                ArenaNode {
                    kind: ArenaNodeKind::DocumentFragment,
                    ns: HtmlNamespace::Html,
                    flags: NodeFlags(0_u8),
                    prefix_len: PrefixLen(0_u8),
                    span: zero,
                    name: ABSENT_TEXT_REF,
                    value: ABSENT_TEXT_REF,
                    first_child: NONE_NODE,
                    last_child: NONE_NODE,
                    next_sibling: NONE_NODE,
                },
            ) {
                arena_ops::append_child(self.arena, elem_idx, frag_idx);
                frag_idx
            } else {
                elem_idx
            }
        } else {
            elem_idx
        };
        self.open_stack.push(OpenElement {
            elem_idx,
            container_idx,
            ns: elem_ns,
            implied: Flag::Lowered,
            tag_name: name_ref,
        });
    }

    /// Drain staged attributes and attach them as children of `elem_idx`.
    fn append_pending_attrs(&mut self, elem_idx: NodeIdx) {
        for attr in self.pending_attrs.drain(..) {
            if let Ok(attr_idx) = arena_ops::push_node(
                self.arena,
                ArenaNode {
                    kind: ArenaNodeKind::Attribute,
                    ns: attr.ns,
                    flags: attr.flags,
                    prefix_len: attr.prefix_len,
                    span: attr.span,
                    name: attr.name,
                    value: attr.value,
                    first_child: NONE_NODE,
                    last_child: NONE_NODE,
                    next_sibling: NONE_NODE,
                },
            ) {
                arena_ops::append_child(self.arena, elem_idx, attr_idx);
            }
        }
    }

    /// Resolve any HTML5 lexer state transition required immediately after opening `tag_name`.
    #[inline]
    fn resolve_next_lexer_state(
        &self,
        elem_ns: HtmlNamespace,
        tag_name: HtmlSlice<'_>,
    ) -> NextLexerState {
        if elem_ns != HtmlNamespace::Html || self.cur_tag_self_closing == Flag::Raised {
            return NextLexerState::Keep;
        }
        if tag_name.0 == TAG_TITLE || tag_name.0 == TAG_TEXTAREA {
            NextLexerState::Switch(State::RcData)
        } else if RAWTEXT_TAGS.contains(&tag_name.0) {
            NextLexerState::Switch(State::RawText)
        } else if tag_name.0 == TAG_SCRIPT {
            NextLexerState::Switch(State::ScriptData)
        } else if tag_name.0 == TAG_PLAINTEXT {
            NextLexerState::Switch(State::PlainText)
        } else {
            NextLexerState::Keep
        }
    }

    /// Process a completed start tag, inserting its DOM node and returning any lexer state switch.
    pub(super) fn finish_start_tag(&mut self) -> NextLexerState {
        let parent_ns = self.current_child_ns();
        self.flush_current_attr(parent_ns);

        let tag_span = schemas::offset_span(self.taglike_start.0, self.pos.0, self.bom);
        self.record_token(Token::StartTag, tag_span, TokenSignificance::Significant);

        self.last_start_tag.0.clear();
        if self.last_start_tag.0.capacity() > RETAIN_SCRATCH_CAP {
            self.last_start_tag.0.shrink_to(RETAIN_SCRATCH_CAP);
        }
        self.last_start_tag
            .0
            .extend_from_slice(&self.cur_tag_name.0);

        let tag_buf = core::mem::take(&mut self.cur_tag_name.0);
        let raw_tag_cow = String::from_utf8_lossy(&tag_buf);
        let raw_tag = raw_tag_cow.as_ref();

        let elem_ns = if parent_ns == HtmlNamespace::Html {
            if raw_tag == TAG_SVG {
                HtmlNamespace::Svg
            } else if raw_tag == TAG_MATH {
                HtmlNamespace::MathMl
            } else {
                HtmlNamespace::Html
            }
        } else {
            parent_ns
        };

        let tag_name_str: &str = if elem_ns == HtmlNamespace::Svg {
            match schemas::adjust_svg_tag_name(raw_tag) {
                SvgTagName::Adjusted(canonical) => canonical.0,
                SvgTagName::Unchanged => raw_tag,
            }
        } else {
            raw_tag
        };

        self.prepare_start_tag_context(elem_ns, HtmlSlice(tag_name_str));

        let tag_name_start = self.taglike_start.0.saturating_add(1_usize);
        let tag_name_end = tag_name_start.saturating_add(tag_name_str.len());
        let name_ref = arena_ops::store_text(
            self.arena,
            self.source,
            HtmlBytePos(tag_name_start),
            HtmlBytePos(tag_name_end),
            HtmlSlice(tag_name_str),
        );
        let parent = self.current_parent();
        let Ok(elem_idx) = arena_ops::push_node(
            self.arena,
            ArenaNode {
                kind: ArenaNodeKind::Element,
                ns: elem_ns,
                flags: NodeFlags(0_u8),
                prefix_len: PrefixLen(0_u8),
                span: tag_span,
                name: name_ref,
                value: ABSENT_TEXT_REF,
                first_child: NONE_NODE,
                last_child: NONE_NODE,
                next_sibling: NONE_NODE,
            },
        ) else {
            self.pending_attrs.clear();
            self.pending_attrs.shrink_to(RETAIN_SCRATCH_CAP);
            self.cur_tag_name.0 = tag_buf;
            return NextLexerState::Keep;
        };
        arena_ops::append_child(self.arena, parent, elem_idx);

        if elem_ns == HtmlNamespace::Html {
            if tag_name_str == TAG_HTML && self.html_idx == NONE_NODE {
                self.html_idx = elem_idx;
            } else if tag_name_str == TAG_HEAD && self.head_idx == NONE_NODE {
                self.head_idx = elem_idx;
            } else if tag_name_str == TAG_BODY && self.body_idx == NONE_NODE {
                self.body_idx = elem_idx;
            } else {
                // Non-structural element.
            }
        }

        self.append_pending_attrs(elem_idx);
        self.push_open_element_if_needed(elem_idx, elem_ns, HtmlSlice(tag_name_str), name_ref);

        let next_state = self.resolve_next_lexer_state(elem_ns, HtmlSlice(tag_name_str));
        drop(raw_tag_cow);
        self.cur_tag_name.0 = tag_buf;
        next_state
    }

    /// Process a completed end tag, closing the matching open element if in scope.
    pub(super) fn finish_end_tag(&mut self) {
        if self.cur_tag_had_attrs == Flag::Raised {
            let diag = schemas::offset_span(self.taglike_start.0, self.pos.0, self.bom);
            self.arena.diagnostics.push(diag);
        }
        self.pending_attrs.clear();
        if self.pending_attrs.capacity() > RETAIN_SCRATCH_CAP {
            self.pending_attrs.shrink_to(RETAIN_SCRATCH_CAP);
        }
        self.last_start_tag.0.clear();
        if self.last_start_tag.0.capacity() > RETAIN_SCRATCH_CAP {
            self.last_start_tag.0.shrink_to(RETAIN_SCRATCH_CAP);
        }

        let tag_span = schemas::offset_span(self.taglike_start.0, self.pos.0, self.bom);
        self.record_token(Token::EndTag, tag_span, TokenSignificance::Significant);

        let end_buf = core::mem::take(&mut self.cur_tag_name.0);
        let end_cow = String::from_utf8_lossy(&end_buf);
        let end_name = end_cow.as_ref();
        let mut found = None;
        for (idx, open) in self.open_stack.iter().enumerate().rev() {
            let open_name =
                match arena_ops::resolve_text(open.tag_name, self.source, &self.arena.slab) {
                    Ok(slice) => slice.0,
                    Err(_) => EMPTY_TEXT,
                };
            if open_name.eq_ignore_ascii_case(end_name) {
                found = Some(idx);
                break;
            }
            if open.ns == HtmlNamespace::Html && open_name == TAG_TEMPLATE {
                break;
            }
        }
        let is_head = end_name == TAG_HEAD;
        drop(end_cow);
        self.cur_tag_name.0 = end_buf;
        if let Some(pos) = found {
            self.pop_open_down_to(StackDepth(pos), ClosingEnd::At(tag_span.end));
            if is_head && self.phase == DocPhase::InHead {
                self.phase = DocPhase::AfterHead;
            }
        }
    }
}
