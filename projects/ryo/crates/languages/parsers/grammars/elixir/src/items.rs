//! Strictly iterative Elixir collection item lists, maps/structs, keyword pairs, and quoted literals.

use crate::constants::{
    ELIXIR_ERR_ARGS_RPAREN, ELIXIR_ERR_BITSTRING_CLOSE, ELIXIR_ERR_LIST_RBRACKET,
    ELIXIR_ERR_MAP_RBRACE, ELIXIR_ERR_POS_AFTER_KW, ELIXIR_ERR_QUOTED_LIT,
    ELIXIR_ERR_STRUCT_LBRACE, ELIXIR_ERR_TUPLE_RBRACE, TOK_FLAG_KEYWORD_SUFFIX,
};
use crate::frames::{
    ElixirBlockKind, ElixirCommaPolicy, ElixirDoBlockPolicy, ElixirListCursor, ElixirListKind,
    ElixirParseFrame, ElixirQuotedLitKind, ElixirSepState,
};
use crate::operators::ElixirOperator;
use crate::parser_state::ElixirParserState;
use crate::schema::{BindingPower, ElixirLexFlags, ExDraftNodeId, ExSyntaxMsg};
use crate::syntax::{ElixirField, ElixirFlag, ElixirNodeKind};
use crate::tokens::ElixirLexKind;
use ryo_parser::{LeafClass, NodeIndex, ParseError, SiblingLink, SourceOffset};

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

/// Finish `Struct` expression after `%Mod` and expect `{ ... }`.
pub(crate) fn step_struct_after_mod(
    state: &mut ElixirParserState<'_>,
    map: ExDraftNodeId,
    struct_node: ExDraftNodeId,
) -> Result<(), ParseError> {
    let mod_expr = state.pop_value()?;
    state.link_first_child(struct_node, mod_expr)?;
    state.expand_span_to_child(struct_node, mod_expr)?;
    state.link_first_child(map, struct_node)?;
    state.expand_span_to_child(map, struct_node)?;
    let lbrace = state.expect(ElixirLexKind::LBrace, ExSyntaxMsg(ELIXIR_ERR_STRUCT_LBRACE))?;
    let content = state.alloc_node(
        ElixirNodeKind::MapContent,
        lbrace.end,
        lbrace.end,
        ElixirOperator::None,
    )?;
    state.frames.push(ElixirParseFrame::MapFinish { map });
    state.frames.push(ElixirParseFrame::ItemList {
        cursor: ElixirListCursor {
            container: content,
            last_child: ExDraftNodeId::NONE,
            kw_node: ExDraftNodeId::NONE,
            kw_last: ExDraftNodeId::NONE,
            kind: ElixirListKind::MapContent,
        },
    });
    Ok(())
}

/// Finish `Map` after its `MapContent` completes.
pub(crate) fn step_map_finish(
    state: &mut ElixirParserState<'_>,
    map: ExDraftNodeId,
) -> Result<(), ParseError> {
    let content = state.pop_value()?;
    let rbrace = state.expect(ElixirLexKind::RBrace, ExSyntaxMsg(ELIXIR_ERR_MAP_RBRACE))?;
    let has_children = state.draft_slot(content)?.leaf_class() == LeafClass::Branch;
    if has_children {
        state.push_tail_child(map, content)?;
    }
    state.set_end(map, rbrace.end)?;
    state.values.push(map);
    Ok(())
}

/// Finish an `ElixirNodeKind::Pair` after its value expression completes.
pub(crate) fn step_pair_finish(
    state: &mut ElixirParserState<'_>,
    pair: ExDraftNodeId,
) -> Result<(), ParseError> {
    let value = state.pop_value()?;
    state.set_field(value, ElixirField::Value)?;
    state.push_tail_child(pair, value)?;
    state.expand_span_to_child(pair, value)?;
    state.values.push(pair);
    Ok(())
}

/// Finish `BinaryOperator(|, left, keywords)` or `BinaryOperator(when, left, keywords)`.
pub(crate) fn step_bar_keywords_finish(
    state: &mut ElixirParserState<'_>,
    bar: ExDraftNodeId,
) -> Result<(), ParseError> {
    let kw_container = state.pop_value()?;
    let right = match state
        .draft
        .detach_first_child(NodeIndex::try_from(kw_container.0)?)?
    {
        SiblingLink::Node(inner) => ExDraftNodeId(u32::from(inner)),
        SiblingLink::None => kw_container,
    };
    state.set_field(right, ElixirField::Right)?;
    state.push_tail_child(bar, right)?;
    state.expand_span_to_child(bar, right)?;
    state.values.push(bar);
    Ok(())
}

/// Resume an item list after one item expression completed on `values`.
pub(crate) fn step_item_list_after(
    state: &mut ElixirParserState<'_>,
    cursor: ElixirListCursor,
) -> Result<(), ParseError> {
    let item = state.pop_value()?;
    let info = state.draft_info(item)?;
    if info.kind == ElixirNodeKind::QuotedKeyword
        && list_allows_keywords(cursor.kind) == ElixirFlag::Yes
    {
        let pair = state.alloc_node(
            ElixirNodeKind::Pair,
            info.start,
            info.end,
            ElixirOperator::None,
        )?;
        state.set_field(item, ElixirField::Key)?;
        state.link_first_child(pair, item)?;
        push_pair_value_frames(state, cursor, pair);
        return Ok(());
    }
    let next_cursor = link_list_item(state, cursor, item, info.start, info.end, info.kind)?;
    if next_cursor.kind == ElixirListKind::ParenlessSingleArg {
        return finish_item_list(state, next_cursor.container, next_cursor.kind);
    }
    if state.cur().kind == ElixirLexKind::Comma {
        let comma = state.bump();
        debug_assert_eq!(comma.kind, ElixirLexKind::Comma, "expected comma");
        return step_item_list(state, next_cursor);
    }
    finish_item_list(state, next_cursor.container, next_cursor.kind)
}

/// Iteratively parse the next item of a comma-separated list.
pub(crate) fn step_item_list(
    state: &mut ElixirParserState<'_>,
    cursor: ElixirListCursor,
) -> Result<(), ParseError> {
    let cur = state.cur();
    if is_list_end(cur.kind, cursor.kind) == ElixirFlag::Yes {
        return finish_item_list(state, cursor.container, cursor.kind);
    }
    if cur.kind == ElixirLexKind::Keyword && list_allows_keywords(cursor.kind) == ElixirFlag::Yes {
        let kw_tok = state.bump();
        let key = state.alloc_node(
            ElixirNodeKind::Keyword,
            kw_tok.start,
            kw_tok.end,
            ElixirOperator::None,
        )?;
        state.set_field(key, ElixirField::Key)?;
        let pair = state.alloc_node(
            ElixirNodeKind::Pair,
            kw_tok.start,
            kw_tok.end,
            ElixirOperator::None,
        )?;
        state.link_first_child(pair, key)?;
        push_pair_value_frames(state, cursor, pair);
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
    state
        .frames
        .push(ElixirParseFrame::ItemListAfter { cursor });
    state.frames.push(ElixirParseFrame::ExprStart {
        min_bp: BindingPower::ZERO,
        do_policy: item_do,
        comma_policy: ElixirCommaPolicy::SingleArgOnly,
    });
    Ok(())
}

/// Resume a quoted literal after an `ElixirNodeKind::Interpolation` completed on `values`.
pub(crate) fn step_quoted_lit_after_interp(
    state: &mut ElixirParserState<'_>,
    node: ExDraftNodeId,
    last_child: ExDraftNodeId,
    kind: ElixirQuotedLitKind,
) -> Result<(), ParseError> {
    let interp = state.pop_value()?;
    let next_last = state.append_child(node, last_child, interp)?;
    state.expand_span_to_child(node, interp)?;
    step_quoted_lit(state, node, next_last, kind)
}

/// Iteratively parse the body of a `String`, `Charlist`, `QuotedAtom`, or `Sigil`.
pub(crate) fn step_quoted_lit(
    state: &mut ElixirParserState<'_>,
    node: ExDraftNodeId,
    mut last_child: ExDraftNodeId,
    kind: ElixirQuotedLitKind,
) -> Result<(), ParseError> {
    loop {
        let tok = state.cur();
        if tok.kind == ElixirLexKind::QuotedContent {
            state.advance();
            let chunk = state.alloc_node(
                ElixirNodeKind::QuotedContent,
                tok.start,
                tok.end,
                ElixirOperator::None,
            )?;
            last_child = state.append_child(node, last_child, chunk)?;
            continue;
        }
        if tok.kind == ElixirLexKind::EscapeSequence {
            state.advance();
            let esc = state.alloc_node(
                ElixirNodeKind::EscapeSequence,
                tok.start,
                tok.end,
                ElixirOperator::None,
            )?;
            last_child = state.append_child(node, last_child, esc)?;
            continue;
        }
        if tok.kind == ElixirLexKind::InterpStart {
            state.advance();
            let interp = state.alloc_node(
                ElixirNodeKind::Interpolation,
                tok.start,
                tok.end,
                ElixirOperator::None,
            )?;
            state.frames.push(ElixirParseFrame::QuotedLitAfterInterp {
                node,
                last_child,
                kind,
            });
            state.frames.push(ElixirParseFrame::BlockSeq {
                container: interp,
                last_child: ExDraftNodeId::NONE,
                kind: ElixirBlockKind::Interpolation,
                sep: ElixirSepState::Start,
            });
            return Ok(());
        }
        if tok.kind == ElixirLexKind::QuotedEnd {
            state.advance();
            let is_kw = matches!(
                kind,
                ElixirQuotedLitKind::String | ElixirQuotedLitKind::Charlist
            ) && tok.flags.has_any(ElixirLexFlags(TOK_FLAG_KEYWORD_SUFFIX))
                == ElixirFlag::Yes;
            if is_kw {
                let slot = state.draft_slot_mut(node)?;
                slot.set_kind(ElixirNodeKind::QuotedKeyword);
                slot.set_end(SourceOffset::from(u32::from(tok.end).saturating_add(1_u32)));
            } else {
                state.set_end(node, tok.end)?;
            }
            if kind == ElixirQuotedLitKind::Sigil
                && state.cur().kind == ElixirLexKind::SigilModifiers
            {
                let mods = state.bump();
                let mod_node = state.alloc_node(
                    ElixirNodeKind::SigilModifiers,
                    mods.start,
                    mods.end,
                    ElixirOperator::None,
                )?;
                let tail = state.append_child(node, last_child, mod_node)?;
                debug_assert_eq!(tail, mod_node, "sigil modifiers appended at tail");
                state.set_end(node, mods.end)?;
            }
            state.values.push(node);
            return Ok(());
        }
        return Err(state.err_here(ExSyntaxMsg(ELIXIR_ERR_QUOTED_LIT)));
    }
}

/// Push `ItemListAfter` + `PairFinish` + `ExprStart` to parse a keyword pair's value expression.
pub(super) fn push_pair_value_frames(
    state: &mut ElixirParserState<'_>,
    cursor: ElixirListCursor,
    pair: ExDraftNodeId,
) {
    let do_policy = if matches!(
        cursor.kind,
        ElixirListKind::ParenlessArgs | ElixirListKind::ParenlessSingleArg
    ) {
        ElixirDoBlockPolicy::DeferToOuter
    } else {
        ElixirDoBlockPolicy::Allow
    };
    state
        .frames
        .push(ElixirParseFrame::ItemListAfter { cursor });
    state.frames.push(ElixirParseFrame::PairFinish { pair });
    state.frames.push(ElixirParseFrame::ExprStart {
        min_bp: BindingPower::ZERO,
        do_policy,
        comma_policy: ElixirCommaPolicy::SingleArgOnly,
    });
}

/// Link one finished item (or `Pair` grouped into `Keywords`) onto `cursor.container`.
pub(super) fn link_list_item(
    state: &mut ElixirParserState<'_>,
    mut cursor: ElixirListCursor,
    item: ExDraftNodeId,
    item_start: SourceOffset,
    item_end: SourceOffset,
    item_kind: ElixirNodeKind,
) -> Result<ElixirListCursor, ParseError> {
    if item_kind == ElixirNodeKind::Pair && list_allows_keywords(cursor.kind) == ElixirFlag::Yes {
        if cursor.kw_node == ExDraftNodeId::NONE {
            cursor.kw_node = state.alloc_node(
                ElixirNodeKind::Keywords,
                item_start,
                item_end,
                ElixirOperator::None,
            )?;
            cursor.last_child =
                state.append_child(cursor.container, cursor.last_child, cursor.kw_node)?;
            if cursor.kind == ElixirListKind::MapContent {
                let slot = state.draft_slot_mut(cursor.container)?;
                if u32::from(slot.first_child()) == cursor.kw_node.0 {
                    slot.set_start(item_start);
                }
            }
        }
        cursor.kw_last = state.append_child(cursor.kw_node, cursor.kw_last, item)?;
        state.expand_span_to_child(cursor.kw_node, item)?;
        state.expand_span_to_child(cursor.container, cursor.kw_node)?;
        return Ok(cursor);
    }
    if cursor.kw_node != ExDraftNodeId::NONE {
        return Err(ParseError::Syntax {
            start: u32::from(item_start),
            end: u32::from(item_end),
            message: ELIXIR_ERR_POS_AFTER_KW,
        });
    }
    cursor.last_child = state.append_child(cursor.container, cursor.last_child, item)?;
    if cursor.kind == ElixirListKind::MapContent {
        let slot = state.draft_slot_mut(cursor.container)?;
        if u32::from(slot.first_child()) == item.0 {
            slot.set_start(item_start);
        }
    }
    state.expand_span_to_child(cursor.container, item)?;
    Ok(cursor)
}

/// Consume the closing delimiter (if any) of an `ItemList` and push `container` onto `values`.
pub(super) fn finish_item_list(
    state: &mut ElixirParserState<'_>,
    container: ExDraftNodeId,
    kind: ElixirListKind,
) -> Result<(), ParseError> {
    match kind {
        ElixirListKind::List => {
            let close = state.expect(
                ElixirLexKind::RBracket,
                ExSyntaxMsg(ELIXIR_ERR_LIST_RBRACKET),
            )?;
            state.set_end(container, close.end)?;
        }
        ElixirListKind::Tuple => {
            let close =
                state.expect(ElixirLexKind::RBrace, ExSyntaxMsg(ELIXIR_ERR_TUPLE_RBRACE))?;
            state.set_end(container, close.end)?;
        }
        ElixirListKind::Bitstring => {
            let close = state.expect(
                ElixirLexKind::RBitstring,
                ExSyntaxMsg(ELIXIR_ERR_BITSTRING_CLOSE),
            )?;
            state.set_end(container, close.end)?;
        }
        ElixirListKind::ParenArgs | ElixirListKind::StabParenArgs => {
            let close = state.expect(ElixirLexKind::RParen, ExSyntaxMsg(ELIXIR_ERR_ARGS_RPAREN))?;
            state.set_end(container, close.end)?;
        }
        ElixirListKind::MapContent
        | ElixirListKind::ParenlessArgs
        | ElixirListKind::ParenlessSingleArg
        | ElixirListKind::BarKeywords
        | ElixirListKind::StabArgs => {}
    }
    state.values.push(container);
    Ok(())
}
