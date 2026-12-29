//! Tree-construction stack, implicit end-tag closing, and start/end tag builders for [`FlatHtmlEmitter`].

use super::super::super::schemas;
use super::super::super::types::{ArenaNode, ArenaNodeKind, HtmlNamespace, NodeIdx, TextRef};
use super::{DocPhase, FlatHtmlEmitter, OpenElement};
use crate::domain::tokens::types::Token;
use html5gum::State;
use ryo_language::walk::concepts::syntax_tree::schema::TokenSignificance;
use ryo_language::{ByteSpan, Flag, Offset};

impl FlatHtmlEmitter<'_> {
    /// Pop open elements from `open_stack` down to `target_pos` (inclusive), updating end spans.
    pub(super) fn pop_open_down_to(&mut self, target_pos: usize, closing_end: Option<Offset>) {
        while self.open_stack.len() > target_pos {
            let Some(open) = self.open_stack.pop() else {
                break;
            };
            let is_target = self.open_stack.len() == target_pos;
            if open.implied == Flag::Lowered
                && let Ok(e_idx) = open.elem_idx.index()
            {
                let deep_end = self.last_descendant_end(open.container_idx);
                if let Some(node) = self.arena.nodes.get_mut(e_idx) {
                    if is_target
                        && let Some(end_off) = closing_end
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
        let Ok(f_idx) = frag_idx.index() else {
            return;
        };
        let Some((first_c, last_c)) = self
            .arena
            .nodes
            .get(f_idx)
            .map(|node| (node.first_child, node.last_child))
        else {
            return;
        };
        if let (Ok(fi), Ok(li)) = (first_c.index(), last_c.index())
            && let (Some(first_node), Some(last_node)) =
                (self.arena.nodes.get(fi), self.arena.nodes.get(li))
        {
            let start = first_node.span.start;
            let end = last_node.span.end.max(start);
            if let Some(frag) = self.arena.nodes.get_mut(f_idx) {
                frag.span = ByteSpan { start, end };
            }
        }
    }

    /// Compute the furthest non-zero end offset among direct children of `container_idx`.
    fn last_descendant_end(&self, container_idx: NodeIdx) -> Offset {
        let Ok(c_idx) = container_idx.index() else {
            return Offset::from(0_u32);
        };
        let Some(last_child) = self.arena.nodes.get(c_idx).map(|node| node.last_child) else {
            return Offset::from(0_u32);
        };
        let Ok(l_idx) = last_child.index() else {
            return Offset::from(0_u32);
        };
        self.arena
            .nodes
            .get(l_idx)
            .map_or(Offset::from(0_u32), |node| node.span.end)
    }

    /// Apply standard HTML5 implicit optional end-tag closing before opening `tag`.
    fn apply_implicit_closes(&mut self, tag: &str) {
        if schemas::closes_open_p(tag) == Flag::Raised {
            self.close_in_scope(
                "p",
                &[
                    "applet", "button", "caption", "html", "marquee", "object", "table", "td",
                    "template", "th",
                ],
            );
        }
        match tag {
            "li" => self.close_in_scope("li", &["ol", "ul", "menu", "template"]),
            "dd" | "dt" => {
                self.close_any_in_scope(&["dd", "dt"], &["dl", "template"]);
            }
            "option" => self.close_in_scope("option", &["select", "optgroup", "template"]),
            "optgroup" => self.close_any_in_scope(&["option", "optgroup"], &["select", "template"]),
            "rp" | "rt" => self.close_any_in_scope(&["rp", "rt"], &["ruby", "template"]),
            "td" | "th" => self.close_any_in_scope(&["td", "th"], &["tr", "table", "template"]),
            "tr" => self.close_any_in_scope(
                &["td", "th", "tr"],
                &["tbody", "thead", "tfoot", "table", "template"],
            ),
            "tbody" | "thead" | "tfoot" => {
                self.close_any_in_scope(
                    &["td", "th", "tr", "tbody", "thead", "tfoot"],
                    &["table", "template"],
                );
            }
            "colgroup" => self.close_in_scope("colgroup", &["table", "template"]),
            "caption" => self.close_any_in_scope(
                &[
                    "td", "th", "tr", "tbody", "thead", "tfoot", "colgroup", "caption",
                ],
                &["table", "template"],
            ),
            _ => {}
        }
    }

    /// Close the nearest open HTML element matching `target` before hitting any `stop_tags`.
    fn close_in_scope(&mut self, target: &str, stop_tags: &[&str]) {
        self.close_any_in_scope(&[target], stop_tags);
    }

    /// Close the nearest open HTML element matching any of `targets` before hitting any `stop_tags`.
    fn close_any_in_scope(&mut self, targets: &[&str], stop_tags: &[&str]) {
        let mut found = None;
        for (idx, open) in self.open_stack.iter().enumerate().rev() {
            if open.ns != HtmlNamespace::Html {
                continue;
            }
            let name = open
                .tag_name
                .resolve(self.source, &self.arena.slab)
                .unwrap_or_default();
            if targets.contains(&name) {
                found = Some(idx);
                break;
            }
            if stop_tags.contains(&name) {
                break;
            }
        }
        if let Some(pos) = found {
            self.pop_open_down_to(pos, None);
        }
    }

    /// Update document insertion phase and implied wrappers before opening `tag_name_str`.
    fn prepare_start_tag_context(&mut self, elem_ns: HtmlNamespace, tag_name_str: &str) {
        if elem_ns != HtmlNamespace::Html {
            if self.phase != DocPhase::InBody {
                self.ensure_body();
            }
            return;
        }
        if tag_name_str == "html" {
            if self.phase == DocPhase::BeforeHtml {
                self.phase = DocPhase::BeforeHead;
            }
        } else if tag_name_str == "head" {
            self.ensure_html();
            if self.phase == DocPhase::BeforeHead {
                self.phase = DocPhase::InHead;
            }
        } else if tag_name_str == "body" || tag_name_str == "frameset" {
            self.ensure_html();
            if self.phase == DocPhase::BeforeHead {
                self.head_idx = self.push_implied_element("head");
                if let Some(closed) = self.open_stack.pop() {
                    debug_assert_eq!(closed.implied, Flag::Raised, "popped head must be implied");
                }
            } else if self.phase == DocPhase::InHead {
                self.close_head_if_open(None);
            } else {
                // Already `AfterHead` or `InBody`.
            }
            self.phase = DocPhase::InBody;
        } else if matches!(self.phase, DocPhase::BeforeHtml | DocPhase::BeforeHead)
            && schemas::is_head_element(tag_name_str) == Flag::Raised
        {
            self.ensure_html();
            self.head_idx = self.push_implied_element("head");
            self.phase = DocPhase::InHead;
        } else if (self.phase != DocPhase::InHead && self.phase != DocPhase::InBody)
            || (self.phase == DocPhase::InHead
                && schemas::is_head_element(tag_name_str) == Flag::Lowered)
        {
            self.ensure_body();
        } else {
            // Element fits current `InHead` or `InBody` phase.
        }
        self.apply_implicit_closes(tag_name_str);
        if matches!(tag_name_str, "tr" | "td" | "th")
            && self.open_stack.last().is_some_and(|top| {
                top.ns == HtmlNamespace::Html
                    && top
                        .tag_name
                        .resolve(self.source, &self.arena.slab)
                        .is_ok_and(|name| name == "table")
            })
        {
            let tbody = self.push_implied_element("tbody");
            debug_assert_ne!(tbody, NodeIdx::NONE, "implied tbody must be inserted");
        }
    }

    /// Push an open element frame (and `<template>` fragment container when applicable).
    fn push_open_element_if_needed(
        &mut self,
        elem_idx: NodeIdx,
        elem_ns: HtmlNamespace,
        tag_name_str: &str,
        name_ref: TextRef,
    ) {
        let is_void = elem_ns == HtmlNamespace::Html
            && schemas::is_void_element(tag_name_str) == Flag::Raised;
        let is_foreign_self_closing =
            elem_ns != HtmlNamespace::Html && self.cur_tag_self_closing == Flag::Raised;
        if is_void || is_foreign_self_closing {
            return;
        }
        let container_idx = if elem_ns == HtmlNamespace::Html && tag_name_str == "template" {
            let zero = ByteSpan {
                start: Offset::from(0_u32),
                end: Offset::from(0_u32),
            };
            if let Ok(frag_idx) = self.arena.push_node(ArenaNode {
                kind: ArenaNodeKind::DocumentFragment,
                ns: HtmlNamespace::Html,
                flags: 0_u8,
                prefix_len: 0_u8,
                span: zero,
                name: TextRef::ABSENT,
                value: TextRef::ABSENT,
                first_child: NodeIdx::NONE,
                last_child: NodeIdx::NONE,
                next_sibling: NodeIdx::NONE,
            }) {
                self.arena.append_child(elem_idx, frag_idx);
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

    /// Process a completed start tag, inserting its DOM node and returning any lexer state switch.
    pub(super) fn finish_start_tag(&mut self) -> Option<State> {
        let parent_ns = self.current_child_ns();
        self.flush_current_attr(parent_ns);

        let tag_span = schemas::offset_span(self.taglike_start, self.pos, self.bom);
        self.record_token(Token::StartTag, tag_span, TokenSignificance::Significant);

        self.last_start_tag.clear();
        self.last_start_tag.extend_from_slice(&self.cur_tag_name);

        let tag_buf = core::mem::take(&mut self.cur_tag_name);
        let raw_tag_cow = String::from_utf8_lossy(&tag_buf);
        let raw_tag = raw_tag_cow.as_ref();

        let elem_ns = if parent_ns == HtmlNamespace::Html {
            if raw_tag == "svg" {
                HtmlNamespace::Svg
            } else if raw_tag == "math" {
                HtmlNamespace::MathMl
            } else {
                HtmlNamespace::Html
            }
        } else {
            parent_ns
        };

        let tag_name_str: &str = if elem_ns == HtmlNamespace::Svg {
            schemas::adjust_svg_tag_name(raw_tag).unwrap_or(raw_tag)
        } else {
            raw_tag
        };

        self.prepare_start_tag_context(elem_ns, tag_name_str);

        let tag_name_start = self.taglike_start.saturating_add(1_usize);
        let tag_name_end = tag_name_start.saturating_add(tag_name_str.len());
        let name_ref =
            self.arena
                .store_text(self.source, tag_name_start, tag_name_end, tag_name_str);
        let parent = self.current_parent();
        let Ok(elem_idx) = self.arena.push_node(ArenaNode {
            kind: ArenaNodeKind::Element,
            ns: elem_ns,
            flags: 0_u8,
            prefix_len: 0_u8,
            span: tag_span,
            name: name_ref,
            value: TextRef::ABSENT,
            first_child: NodeIdx::NONE,
            last_child: NodeIdx::NONE,
            next_sibling: NodeIdx::NONE,
        }) else {
            self.pending_attrs.clear();
            self.cur_tag_name = tag_buf;
            return None;
        };
        self.arena.append_child(parent, elem_idx);

        if elem_ns == HtmlNamespace::Html {
            if tag_name_str == "html" && self.html_idx == NodeIdx::NONE {
                self.html_idx = elem_idx;
            } else if tag_name_str == "head" && self.head_idx == NodeIdx::NONE {
                self.head_idx = elem_idx;
            } else if tag_name_str == "body" && self.body_idx == NodeIdx::NONE {
                self.body_idx = elem_idx;
            } else {
                // Non-structural element.
            }
        }

        for attr in self.pending_attrs.drain(..) {
            if let Ok(attr_idx) = self.arena.push_node(ArenaNode {
                kind: ArenaNodeKind::Attribute,
                ns: attr.ns,
                flags: attr.flags,
                prefix_len: attr.prefix_len,
                span: attr.span,
                name: attr.name,
                value: attr.value,
                first_child: NodeIdx::NONE,
                last_child: NodeIdx::NONE,
                next_sibling: NodeIdx::NONE,
            }) {
                self.arena.append_child(elem_idx, attr_idx);
            }
        }

        self.push_open_element_if_needed(elem_idx, elem_ns, tag_name_str, name_ref);

        let next_state =
            if elem_ns == HtmlNamespace::Html && self.cur_tag_self_closing == Flag::Lowered {
                match tag_name_str {
                    "title" | "textarea" => Some(State::RcData),
                    "style" | "xmp" | "iframe" | "noembed" | "noframes" | "noscript" => {
                        Some(State::RawText)
                    }
                    "script" => Some(State::ScriptData),
                    "plaintext" => Some(State::PlainText),
                    _ => None,
                }
            } else {
                None
            };
        drop(raw_tag_cow);
        self.cur_tag_name = tag_buf;
        next_state
    }

    /// Process a completed end tag, closing the matching open element if in scope.
    pub(super) fn finish_end_tag(&mut self) {
        if self.cur_tag_had_attrs == Flag::Raised {
            let diag = schemas::offset_span(self.taglike_start, self.pos, self.bom);
            self.arena.diagnostics.push(diag);
        }
        self.pending_attrs.clear();
        self.last_start_tag.clear();

        let tag_span = schemas::offset_span(self.taglike_start, self.pos, self.bom);
        self.record_token(Token::EndTag, tag_span, TokenSignificance::Significant);

        let end_buf = core::mem::take(&mut self.cur_tag_name);
        let end_cow = String::from_utf8_lossy(&end_buf);
        let end_name = end_cow.as_ref();
        let mut found = None;
        for (idx, open) in self.open_stack.iter().enumerate().rev() {
            let open_name = open
                .tag_name
                .resolve(self.source, &self.arena.slab)
                .unwrap_or_default();
            if open_name.eq_ignore_ascii_case(end_name) {
                found = Some(idx);
                break;
            }
            if open.ns == HtmlNamespace::Html && open_name == "template" {
                break;
            }
        }
        let is_head = end_name == "head";
        drop(end_cow);
        self.cur_tag_name = end_buf;
        if let Some(pos) = found {
            self.pop_open_down_to(pos, Some(tag_span.end));
            if is_head && self.phase == DocPhase::InHead {
                self.phase = DocPhase::AfterHead;
            }
        }
    }
}
