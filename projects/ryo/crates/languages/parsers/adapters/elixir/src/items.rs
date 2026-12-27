//! Strictly iterative Elixir collection item lists, maps/structs, keyword pairs, and quoted literals.

use crate::constants::TOK_FLAG_KEYWORD_SUFFIX;
use crate::frames::{
    ElixirBlockKind, ElixirCommaPolicy, ElixirDoBlockPolicy, ElixirListCursor, ElixirListKind,
    ElixirParseFrame, ElixirQuotedLitKind, ElixirSepState,
};
use crate::operators::ElixirOperator;
use crate::parser_state::ElixirParserState;
use crate::syntax::{ElixirField, ElixirFlag, ElixirNodeKind};
use crate::tokens::ElixirLexKind;
use ryo_parser::{LeafClass, NO_NODE, NodeIndex, ParseError, SiblingLink, SourceOffset};

/// Check whether `cur` terminates an `ItemList` of kind `list_kind`.
fn is_list_end(kind: ElixirLexKind, list_kind: ElixirListKind) -> ElixirFlag {
    let done = match list_kind {
        ElixirListKind::List => matches!(kind, ElixirLexKind::RBracket | ElixirLexKind::Eof),
        ElixirListKind::Tuple | ElixirListKind::MapContent => {
            matches!(kind, ElixirLexKind::RBrace | ElixirLexKind::Eof)
        }
        ElixirListKind::Bitstring => {
            matches!(kind, ElixirLexKind::RBitstring | ElixirLexKind::Eof)
        }
        ElixirListKind::ParenArgs | ElixirListKind::StabParenArgs => {
            matches!(kind, ElixirLexKind::RParen | ElixirLexKind::Eof)
        }
        ElixirListKind::StabArgs => matches!(
            kind,
            ElixirLexKind::OpArrow
                | ElixirLexKind::KwEnd
                | ElixirLexKind::RParen
                | ElixirLexKind::Eof
        ),
        ElixirListKind::ParenlessArgs | ElixirListKind::ParenlessSingleArg => matches!(
            kind,
            ElixirLexKind::Eof
                | ElixirLexKind::Semicolon
                | ElixirLexKind::KwDo
                | ElixirLexKind::KwEnd
                | ElixirLexKind::KwElse
                | ElixirLexKind::KwRescue
                | ElixirLexKind::KwCatch
                | ElixirLexKind::KwAfter
                | ElixirLexKind::RParen
                | ElixirLexKind::RBracket
                | ElixirLexKind::RBrace
                | ElixirLexKind::RBitstring
                | ElixirLexKind::InterpEnd
                | ElixirLexKind::OpArrow
        ),
        ElixirListKind::BarKeywords => matches!(
            kind,
            ElixirLexKind::RBrace
                | ElixirLexKind::RBracket
                | ElixirLexKind::RParen
                | ElixirLexKind::Eof
        ),
    };
    if done {
        ElixirFlag::Yes
    } else {
        ElixirFlag::No
    }
}

/// Check whether `list_kind` allows trailing keyword pairs grouped into `ElixirNodeKind::Keywords`.
const fn list_allows_keywords(list_kind: ElixirListKind) -> ElixirFlag {
    if matches!(
        list_kind,
        ElixirListKind::List
            | ElixirListKind::Tuple
            | ElixirListKind::MapContent
            | ElixirListKind::ParenArgs
            | ElixirListKind::ParenlessArgs
            | ElixirListKind::ParenlessSingleArg
            | ElixirListKind::BarKeywords
    ) {
        ElixirFlag::Yes
    } else {
        ElixirFlag::No
    }
}

/// Internal iterative item-list, map/struct, keyword, and quoted-literal steps on [`ElixirParserState`].
pub(crate) trait ElixirItemStep {
    /// Finish `Struct` expression after `%Mod` and expect `{ ... }`.
    fn step_struct_after_mod(&mut self, map: u32, struct_node: u32) -> Result<(), ParseError>;
    /// Finish `Map` after its `MapContent` completes.
    fn step_map_finish(&mut self, map: u32) -> Result<(), ParseError>;
    /// Finish an `ElixirNodeKind::Pair` after its value expression completes.
    fn step_pair_finish(&mut self, pair: u32) -> Result<(), ParseError>;
    /// Finish `BinaryOperator(|, left, keywords)` or `BinaryOperator(when, left, keywords)`.
    fn step_bar_keywords_finish(&mut self, bar: u32) -> Result<(), ParseError>;
    /// Resume an item list after one item expression completed on `values`.
    fn step_item_list_after(&mut self, cursor: ElixirListCursor) -> Result<(), ParseError>;
    /// Iteratively parse the next item of a comma-separated list.
    fn step_item_list(&mut self, cursor: ElixirListCursor) -> Result<(), ParseError>;
    /// Resume a quoted literal after an `ElixirNodeKind::Interpolation` completed on `values`.
    fn step_quoted_lit_after_interp(
        &mut self,
        node: u32,
        last_child: u32,
        kind: ElixirQuotedLitKind,
    ) -> Result<(), ParseError>;
    /// Iteratively parse the body of a `String`, `Charlist`, `QuotedAtom`, or `Sigil`.
    fn step_quoted_lit(
        &mut self,
        node: u32,
        last_child: u32,
        kind: ElixirQuotedLitKind,
    ) -> Result<(), ParseError>;
}

/// Private helper operations for [`ElixirItemStep`].
trait ElixirItemHelper {
    /// Push `ItemListAfter` + `PairFinish` + `ExprStart` to parse a keyword pair's value expression.
    fn push_pair_value_frames(&mut self, cursor: ElixirListCursor, pair: u32);
    /// Link one finished item (or `Pair` grouped into `Keywords`) onto `cursor.container`.
    fn link_list_item(
        &mut self,
        cursor: ElixirListCursor,
        item: u32,
        item_start: SourceOffset,
        item_end: SourceOffset,
        item_kind: ElixirNodeKind,
    ) -> Result<ElixirListCursor, ParseError>;
    /// Consume the closing delimiter (if any) of an `ItemList` and push `container` onto `values`.
    fn finish_item_list(&mut self, container: u32, kind: ElixirListKind) -> Result<(), ParseError>;
}

impl ElixirItemStep for ElixirParserState<'_> {
    fn step_struct_after_mod(&mut self, map: u32, struct_node: u32) -> Result<(), ParseError> {
        let mod_expr = self.pop_value()?;
        self.link_first_child(struct_node, mod_expr)?;
        self.expand_span_to_child(struct_node, mod_expr)?;
        self.link_first_child(map, struct_node)?;
        self.expand_span_to_child(map, struct_node)?;
        let lbrace = self.expect(ElixirLexKind::LBrace, "expected `{` after struct module")?;
        let content = self.alloc_node(
            ElixirNodeKind::MapContent,
            lbrace.end,
            lbrace.end,
            ElixirOperator::None,
        )?;
        self.frames.push(ElixirParseFrame::MapFinish { map });
        self.frames.push(ElixirParseFrame::ItemList {
            cursor: ElixirListCursor {
                container: content,
                last_child: NO_NODE,
                kw_node: NO_NODE,
                kw_last: NO_NODE,
                kind: ElixirListKind::MapContent,
            },
        });
        Ok(())
    }

    fn step_map_finish(&mut self, map: u32) -> Result<(), ParseError> {
        let content = self.pop_value()?;
        let rbrace = self.expect(ElixirLexKind::RBrace, "expected `}` to close map")?;
        let has_children = self.draft_slot(content)?.leaf_class() == LeafClass::Branch;
        if has_children {
            self.push_tail_child(map, content)?;
        }
        self.set_end(map, rbrace.end)?;
        self.values.push(map);
        Ok(())
    }

    fn step_pair_finish(&mut self, pair: u32) -> Result<(), ParseError> {
        let value = self.pop_value()?;
        self.set_field(value, ElixirField::Value)?;
        self.push_tail_child(pair, value)?;
        self.expand_span_to_child(pair, value)?;
        self.values.push(pair);
        Ok(())
    }

    fn step_bar_keywords_finish(&mut self, bar: u32) -> Result<(), ParseError> {
        let kw_container = self.pop_value()?;
        let right = match self
            .draft
            .detach_first_child(NodeIndex::try_from(kw_container)?)?
        {
            SiblingLink::Node(inner) => u32::from(inner),
            SiblingLink::None => kw_container,
        };
        self.set_field(right, ElixirField::Right)?;
        self.push_tail_child(bar, right)?;
        self.expand_span_to_child(bar, right)?;
        self.values.push(bar);
        Ok(())
    }

    fn step_item_list_after(&mut self, cursor: ElixirListCursor) -> Result<(), ParseError> {
        let item = self.pop_value()?;
        let (item_start, item_end, item_kind) = self.draft_info(item)?;
        if item_kind == ElixirNodeKind::QuotedKeyword
            && list_allows_keywords(cursor.kind) == ElixirFlag::Yes
        {
            let pair = self.alloc_node(
                ElixirNodeKind::Pair,
                item_start,
                item_end,
                ElixirOperator::None,
            )?;
            self.set_field(item, ElixirField::Key)?;
            self.link_first_child(pair, item)?;
            self.push_pair_value_frames(cursor, pair);
            return Ok(());
        }
        let next_cursor = self.link_list_item(cursor, item, item_start, item_end, item_kind)?;
        if next_cursor.kind == ElixirListKind::ParenlessSingleArg {
            return self.finish_item_list(next_cursor.container, next_cursor.kind);
        }
        if self.cur().kind == ElixirLexKind::Comma {
            let comma = self.bump();
            debug_assert_eq!(comma.kind, ElixirLexKind::Comma, "expected comma");
            return self.step_item_list(next_cursor);
        }
        self.finish_item_list(next_cursor.container, next_cursor.kind)
    }

    fn step_item_list(&mut self, cursor: ElixirListCursor) -> Result<(), ParseError> {
        let cur = self.cur();
        if is_list_end(cur.kind, cursor.kind) == ElixirFlag::Yes {
            return self.finish_item_list(cursor.container, cursor.kind);
        }
        if cur.kind == ElixirLexKind::Keyword
            && list_allows_keywords(cursor.kind) == ElixirFlag::Yes
        {
            let kw_tok = self.bump();
            let key = self.alloc_node(
                ElixirNodeKind::Keyword,
                kw_tok.start,
                kw_tok.end,
                ElixirOperator::None,
            )?;
            self.set_field(key, ElixirField::Key)?;
            let pair = self.alloc_node(
                ElixirNodeKind::Pair,
                kw_tok.start,
                kw_tok.end,
                ElixirOperator::None,
            )?;
            self.link_first_child(pair, key)?;
            self.push_pair_value_frames(cursor, pair);
            return Ok(());
        }

        let item_do = match cursor.kind {
            ElixirListKind::StabArgs
            | ElixirListKind::ParenlessArgs
            | ElixirListKind::ParenlessSingleArg
            | ElixirListKind::BarKeywords => ElixirDoBlockPolicy::DeferToOuter,
            ElixirListKind::StabParenArgs
            | ElixirListKind::List
            | ElixirListKind::Tuple
            | ElixirListKind::Bitstring
            | ElixirListKind::MapContent
            | ElixirListKind::ParenArgs => ElixirDoBlockPolicy::Allow,
        };
        self.frames.push(ElixirParseFrame::ItemListAfter { cursor });
        self.frames.push(ElixirParseFrame::ExprStart {
            min_bp: 0_u8,
            do_policy: item_do,
            comma_policy: ElixirCommaPolicy::SingleArgOnly,
        });
        Ok(())
    }

    fn step_quoted_lit_after_interp(
        &mut self,
        node: u32,
        last_child: u32,
        kind: ElixirQuotedLitKind,
    ) -> Result<(), ParseError> {
        let interp = self.pop_value()?;
        let next_last = self.append_child(node, last_child, interp)?;
        self.expand_span_to_child(node, interp)?;
        self.step_quoted_lit(node, next_last, kind)
    }

    fn step_quoted_lit(
        &mut self,
        node: u32,
        mut last_child: u32,
        kind: ElixirQuotedLitKind,
    ) -> Result<(), ParseError> {
        loop {
            let tok = self.cur();
            if tok.kind == ElixirLexKind::QuotedContent {
                self.advance();
                let chunk = self.alloc_node(
                    ElixirNodeKind::QuotedContent,
                    tok.start,
                    tok.end,
                    ElixirOperator::None,
                )?;
                last_child = self.append_child(node, last_child, chunk)?;
                continue;
            }
            if tok.kind == ElixirLexKind::EscapeSequence {
                self.advance();
                let esc = self.alloc_node(
                    ElixirNodeKind::EscapeSequence,
                    tok.start,
                    tok.end,
                    ElixirOperator::None,
                )?;
                last_child = self.append_child(node, last_child, esc)?;
                continue;
            }
            if tok.kind == ElixirLexKind::InterpStart {
                self.advance();
                let interp = self.alloc_node(
                    ElixirNodeKind::Interpolation,
                    tok.start,
                    tok.end,
                    ElixirOperator::None,
                )?;
                self.frames.push(ElixirParseFrame::QuotedLitAfterInterp {
                    node,
                    last_child,
                    kind,
                });
                self.frames.push(ElixirParseFrame::BlockSeq {
                    container: interp,
                    last_child: NO_NODE,
                    kind: ElixirBlockKind::Interpolation,
                    sep: ElixirSepState::Start,
                });
                return Ok(());
            }
            if tok.kind == ElixirLexKind::QuotedEnd {
                self.advance();
                let is_kw = matches!(
                    kind,
                    ElixirQuotedLitKind::String | ElixirQuotedLitKind::Charlist
                ) && (tok.flags & TOK_FLAG_KEYWORD_SUFFIX) != 0_u8;
                if is_kw {
                    let slot = self.draft_slot_mut(node)?;
                    slot.set_kind(ElixirNodeKind::QuotedKeyword);
                    slot.set_end(SourceOffset::from(u32::from(tok.end).saturating_add(1_u32)));
                } else {
                    self.set_end(node, tok.end)?;
                }
                if kind == ElixirQuotedLitKind::Sigil
                    && self.cur().kind == ElixirLexKind::SigilModifiers
                {
                    let mods = self.bump();
                    let mod_node = self.alloc_node(
                        ElixirNodeKind::SigilModifiers,
                        mods.start,
                        mods.end,
                        ElixirOperator::None,
                    )?;
                    let tail = self.append_child(node, last_child, mod_node)?;
                    debug_assert_eq!(tail, mod_node, "sigil modifiers appended at tail");
                    self.set_end(node, mods.end)?;
                }
                self.values.push(node);
                return Ok(());
            }
            return Err(self.err_here("unterminated quoted literal"));
        }
    }
}

impl ElixirItemHelper for ElixirParserState<'_> {
    fn push_pair_value_frames(&mut self, cursor: ElixirListCursor, pair: u32) {
        let do_policy = if matches!(
            cursor.kind,
            ElixirListKind::ParenlessArgs | ElixirListKind::ParenlessSingleArg
        ) {
            ElixirDoBlockPolicy::DeferToOuter
        } else {
            ElixirDoBlockPolicy::Allow
        };
        self.frames.push(ElixirParseFrame::ItemListAfter { cursor });
        self.frames.push(ElixirParseFrame::PairFinish { pair });
        self.frames.push(ElixirParseFrame::ExprStart {
            min_bp: 0_u8,
            do_policy,
            comma_policy: ElixirCommaPolicy::SingleArgOnly,
        });
    }

    /// Link one finished item (or `Pair` grouped into `Keywords`) onto `cursor.container`.
    fn link_list_item(
        &mut self,
        mut cursor: ElixirListCursor,
        item: u32,
        item_start: SourceOffset,
        item_end: SourceOffset,
        item_kind: ElixirNodeKind,
    ) -> Result<ElixirListCursor, ParseError> {
        if item_kind == ElixirNodeKind::Pair && list_allows_keywords(cursor.kind) == ElixirFlag::Yes
        {
            if cursor.kw_node == NO_NODE {
                cursor.kw_node = self.alloc_node(
                    ElixirNodeKind::Keywords,
                    item_start,
                    item_end,
                    ElixirOperator::None,
                )?;
                cursor.last_child =
                    self.append_child(cursor.container, cursor.last_child, cursor.kw_node)?;
                if cursor.kind == ElixirListKind::MapContent {
                    let slot = self.draft_slot_mut(cursor.container)?;
                    if u32::from(slot.first_child()) == cursor.kw_node {
                        slot.set_start(item_start);
                    }
                }
            }
            cursor.kw_last = self.append_child(cursor.kw_node, cursor.kw_last, item)?;
            self.expand_span_to_child(cursor.kw_node, item)?;
            self.expand_span_to_child(cursor.container, cursor.kw_node)?;
            return Ok(cursor);
        }
        if cursor.kw_node != NO_NODE {
            return Err(ParseError::Syntax {
                start: u32::from(item_start),
                end: u32::from(item_end),
                message: "unexpected positional expression after keyword list",
            });
        }
        cursor.last_child = self.append_child(cursor.container, cursor.last_child, item)?;
        if cursor.kind == ElixirListKind::MapContent {
            let slot = self.draft_slot_mut(cursor.container)?;
            if u32::from(slot.first_child()) == item {
                slot.set_start(item_start);
            }
        }
        self.expand_span_to_child(cursor.container, item)?;
        Ok(cursor)
    }

    /// Consume the closing delimiter (if any) of an `ItemList` and push `container` onto `values`.
    fn finish_item_list(&mut self, container: u32, kind: ElixirListKind) -> Result<(), ParseError> {
        match kind {
            ElixirListKind::List => {
                let close = self.expect(ElixirLexKind::RBracket, "expected `]` to close list")?;
                self.set_end(container, close.end)?;
            }
            ElixirListKind::Tuple => {
                let close = self.expect(ElixirLexKind::RBrace, "expected `}` to close tuple")?;
                self.set_end(container, close.end)?;
            }
            ElixirListKind::Bitstring => {
                let close = self.expect(
                    ElixirLexKind::RBitstring,
                    "expected `>>` to close bitstring",
                )?;
                self.set_end(container, close.end)?;
            }
            ElixirListKind::ParenArgs | ElixirListKind::StabParenArgs => {
                let close =
                    self.expect(ElixirLexKind::RParen, "expected `)` to close argument list")?;
                self.set_end(container, close.end)?;
            }
            ElixirListKind::MapContent
            | ElixirListKind::ParenlessArgs
            | ElixirListKind::ParenlessSingleArg
            | ElixirListKind::BarKeywords
            | ElixirListKind::StabArgs => {}
        }
        self.values.push(container);
        Ok(())
    }
}
