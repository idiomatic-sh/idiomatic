//! Strictly iterative Pratt prefix/primary expression parsing for Elixir.

use crate::constants::{
    ELIXIR_ERR_EXPR, ELIXIR_ERR_SIGIL_NAME, ELIXIR_ERR_SIGIL_OPEN, TOK_FLAG_PRECEDED_BY_NEWLINE,
    TOK_FLAG_PRECEDED_BY_SPACE,
};
use crate::frames::{
    ElixirBlockKind, ElixirCommaPolicy, ElixirDoBlockPolicy, ElixirListCursor, ElixirListKind,
    ElixirParseFrame, ElixirQuotedLitKind, ElixirSepState,
};
use crate::operators::{self, BP_DOT, Operator};
use crate::parser_state::ElixirParserState;
use crate::schema::{BindingPower, ExDraftNodeId, ExSyntaxMsg, ExTokPos, LexFlags};
use crate::syntax::{Field, LexFlag, NodeKind};
use crate::tokens::{LexKind, LexToken};
use ryo_parser::tree::errors::ParseError;

/// Prefix `&` capture binding power (below `=` and `|>`, above `|` and `::`).
const BP_CAPTURE: BindingPower = BindingPower(26_u8);
/// Prefix unary `+`/`-`/`!`/`^`/`not`/`~~~` binding power (above `*`/`/`/`+`/`-`/`..`, below `**`/`.`).
const BP_UNARY: BindingPower = BindingPower(72_u8);

/// Closed result of testing whether a token is a single-token leaf primary.
enum ElixirLeafPrimary {
    /// Simple leaf primary with this `NodeKind`.
    Node(NodeKind),
    /// Requires compound or unary dispatch.
    None,
}

/// Map a simple leaf primary token to its `NodeKind`, if applicable.
const fn leaf_primary_node(kind: LexKind) -> ElixirLeafPrimary {
    if matches!(kind, LexKind::Ident | LexKind::Ellipsis) {
        return ElixirLeafPrimary::Node(NodeKind::Identifier);
    }
    if matches!(kind, LexKind::Alias) {
        return ElixirLeafPrimary::Node(NodeKind::Alias);
    }
    if matches!(kind, LexKind::Atom) {
        return ElixirLeafPrimary::Node(NodeKind::Atom);
    }
    if matches!(kind, LexKind::Integer) {
        return ElixirLeafPrimary::Node(NodeKind::Integer);
    }
    if matches!(kind, LexKind::Float) {
        return ElixirLeafPrimary::Node(NodeKind::Float);
    }
    if matches!(kind, LexKind::Char) {
        return ElixirLeafPrimary::Node(NodeKind::Char);
    }
    if matches!(kind, LexKind::KwTrue | LexKind::KwFalse) {
        return ElixirLeafPrimary::Node(NodeKind::Boolean);
    }
    if matches!(kind, LexKind::KwNil) {
        return ElixirLeafPrimary::Node(NodeKind::Nil);
    }
    if matches!(kind, LexKind::OpRange) {
        return ElixirLeafPrimary::Node(NodeKind::OperatorIdentifier);
    }
    ElixirLeafPrimary::None
}

/// Parse a primary/prefix expression and transition to `ElixirParseFrame::ExprLoop`.
pub(crate) fn step_expr_start(
    state: &mut ElixirParserState<'_>,
    min_bp: BindingPower,
    do_policy: ElixirDoBlockPolicy,
    comma_policy: ElixirCommaPolicy,
) -> Result<(), ParseError> {
    let tok = state.cur();
    let next = state.peek(ExTokPos(1_usize));
    if let ElixirLeafPrimary::Node(node_kind) = leaf_primary_node(tok.kind) {
        state.advance();
        let node = state.alloc_node(node_kind, tok.start, tok.end, Operator::None)?;
        state.values.push(node);
        state.frames.push(ElixirParseFrame::ExprLoop {
            min_bp,
            do_policy,
            comma_policy,
        });
        return Ok(());
    }
    if tok.kind == LexKind::OpAt {
        return start_at_unary(state, min_bp, do_policy, comma_policy);
    }
    if tok.kind == LexKind::OpAmp {
        return start_capture_unary(state, min_bp, do_policy, comma_policy);
    }
    if matches!(
        tok.kind,
        LexKind::OpPlus
            | LexKind::OpMinus
            | LexKind::OpBang
            | LexKind::OpKwNot
            | LexKind::OpCaret
            | LexKind::OpBitNot
    ) {
        return start_prefix_unary(state, tok, next, min_bp, do_policy, comma_policy);
    }
    if tok.kind == LexKind::SigilTilde {
        return start_sigil(state, min_bp, do_policy, comma_policy);
    }
    if matches!(
        tok.kind,
        LexKind::StringStart | LexKind::CharlistStart | LexKind::QuotedAtomColon
    ) {
        return start_quoted_primary(state, tok, min_bp, do_policy, comma_policy);
    }
    if tok.kind == LexKind::Percent {
        return start_map_or_struct(state, min_bp, do_policy, comma_policy);
    }
    if matches!(
        tok.kind,
        LexKind::LParen | LexKind::LBracket | LexKind::LBrace | LexKind::LBitstring | LexKind::KwFn
    ) {
        return start_delimited_primary(state, tok, min_bp, do_policy, comma_policy);
    }
    if operators::is_operator_ident_kind(tok.kind) == LexFlag::Yes && next.kind == LexKind::OpSlash
    {
        state.advance();
        let node = state.alloc_node(
            NodeKind::OperatorIdentifier,
            tok.start,
            tok.end,
            Operator::None,
        )?;
        state.values.push(node);
        state.frames.push(ElixirParseFrame::ExprLoop {
            min_bp,
            do_policy,
            comma_policy,
        });
        return Ok(());
    }
    Err(state.err_here(ExSyntaxMsg(ELIXIR_ERR_EXPR)))
}

/// Start prefix unary operator (`+`, `-`, `!`, `not`, `^`, `~~~`) or operator-ident `&+/2`.
pub(super) fn start_prefix_unary(
    state: &mut ElixirParserState<'_>,
    tok: LexToken,
    next: LexToken,
    min_bp: BindingPower,
    do_policy: ElixirDoBlockPolicy,
    comma_policy: ElixirCommaPolicy,
) -> Result<(), ParseError> {
    if next.kind == LexKind::OpSlash
        && next.flags.has_any(LexFlags(TOK_FLAG_PRECEDED_BY_SPACE)) == LexFlag::No
    {
        state.advance();
        let node = state.alloc_node(
            NodeKind::OperatorIdentifier,
            tok.start,
            tok.end,
            Operator::None,
        )?;
        state.values.push(node);
        state.frames.push(ElixirParseFrame::ExprLoop {
            min_bp,
            do_policy,
            comma_policy,
        });
        return Ok(());
    }
    state.advance();
    let op = operators::op_of_lex_kind(tok.kind);
    let node = state.alloc_node(NodeKind::UnaryOperator, tok.start, tok.end, op)?;
    state.frames.push(ElixirParseFrame::ExprLoop {
        min_bp,
        do_policy,
        comma_policy,
    });
    state.frames.push(ElixirParseFrame::UnaryFinish { node });
    state.frames.push(ElixirParseFrame::ExprStart {
        min_bp: BP_UNARY,
        do_policy,
        comma_policy,
    });
    Ok(())
}

/// Start a quoted primary (`String`, `Charlist`, `QuotedAtom`).
pub(super) fn start_quoted_primary(
    state: &mut ElixirParserState<'_>,
    tok: LexToken,
    min_bp: BindingPower,
    do_policy: ElixirDoBlockPolicy,
    comma_policy: ElixirCommaPolicy,
) -> Result<(), ParseError> {
    state.frames.push(ElixirParseFrame::ExprLoop {
        min_bp,
        do_policy,
        comma_policy,
    });
    if tok.kind == LexKind::QuotedAtomColon {
        state.advance();
        let open = state.bump();
        let node = state.alloc_node(NodeKind::QuotedAtom, tok.start, open.end, Operator::None)?;
        state.frames.push(ElixirParseFrame::QuotedLit {
            node,
            last_child: ExDraftNodeId::NONE,
            kind: ElixirQuotedLitKind::QuotedAtom,
        });
        return Ok(());
    }
    state.advance();
    let (node_kind, lit_kind) = if tok.kind == LexKind::StringStart {
        (NodeKind::String, ElixirQuotedLitKind::String)
    } else {
        (NodeKind::Charlist, ElixirQuotedLitKind::Charlist)
    };
    let node = state.alloc_node(node_kind, tok.start, tok.end, Operator::None)?;
    state.frames.push(ElixirParseFrame::QuotedLit {
        node,
        last_child: ExDraftNodeId::NONE,
        kind: lit_kind,
    });
    Ok(())
}

/// Start a delimited primary (`(...)`, `[...]`, `{...}`, `<<...>>`, `fn ... end`).
pub(super) fn start_delimited_primary(
    state: &mut ElixirParserState<'_>,
    tok: LexToken,
    min_bp: BindingPower,
    do_policy: ElixirDoBlockPolicy,
    comma_policy: ElixirCommaPolicy,
) -> Result<(), ParseError> {
    state.advance();
    state.frames.push(ElixirParseFrame::ExprLoop {
        min_bp,
        do_policy,
        comma_policy,
    });
    if tok.kind == LexKind::LParen {
        let node = state.alloc_node(NodeKind::Block, tok.start, tok.end, Operator::None)?;
        state.frames.push(ElixirParseFrame::BlockSeq {
            container: node,
            last_child: ExDraftNodeId::NONE,
            kind: ElixirBlockKind::ParenBlock,
            sep: ElixirSepState::Start,
        });
        return Ok(());
    }
    if tok.kind == LexKind::KwFn {
        let node = state.alloc_node(
            NodeKind::AnonymousFunction,
            tok.start,
            tok.end,
            Operator::None,
        )?;
        state.frames.push(ElixirParseFrame::BlockSeq {
            container: node,
            last_child: ExDraftNodeId::NONE,
            kind: ElixirBlockKind::AnonFn,
            sep: ElixirSepState::Start,
        });
        return Ok(());
    }
    let (node_kind, list_kind) = if tok.kind == LexKind::LBracket {
        (NodeKind::List, ElixirListKind::List)
    } else if tok.kind == LexKind::LBrace {
        (NodeKind::Tuple, ElixirListKind::Tuple)
    } else {
        (NodeKind::Bitstring, ElixirListKind::Bitstring)
    };
    let node = state.alloc_node(node_kind, tok.start, tok.end, Operator::None)?;
    state.frames.push(ElixirParseFrame::ItemList {
        cursor: ElixirListCursor {
            container: node,
            last_child: ExDraftNodeId::NONE,
            kw_node: ExDraftNodeId::NONE,
            kw_last: ExDraftNodeId::NONE,
            kind: list_kind,
        },
    });
    Ok(())
}

/// Parse `@attr` or `@attr arg1, arg2` module attribute unary operator.
pub(super) fn start_at_unary(
    state: &mut ElixirParserState<'_>,
    min_bp: BindingPower,
    do_policy: ElixirDoBlockPolicy,
    comma_policy: ElixirCommaPolicy,
) -> Result<(), ParseError> {
    let tok = state.bump();
    let node = state.alloc_node(NodeKind::UnaryOperator, tok.start, tok.end, Operator::At)?;
    let next = state.cur();
    let after = state.peek(ExTokPos(1_usize));
    let after2 = state.peek(ExTokPos(2_usize));
    let is_attr_call = next.kind == LexKind::Ident
        && ((after.kind == LexKind::LParen
            && after.flags.has_any(LexFlags(
                TOK_FLAG_PRECEDED_BY_SPACE | TOK_FLAG_PRECEDED_BY_NEWLINE,
            )) == LexFlag::No)
            || operators::can_start_parenless_arg(after, after2) == LexFlag::Yes
            || after.kind == LexKind::KwDo);
    state.frames.push(ElixirParseFrame::ExprLoop {
        min_bp,
        do_policy,
        comma_policy,
    });
    state.frames.push(ElixirParseFrame::UnaryFinish { node });
    if is_attr_call {
        state.frames.push(ElixirParseFrame::ExprStart {
            min_bp: BP_DOT,
            do_policy,
            comma_policy,
        });
    } else {
        state.frames.push(ElixirParseFrame::ExprStart {
            min_bp: BindingPower(BP_DOT.0.saturating_add(1_u8)),
            do_policy: ElixirDoBlockPolicy::DeferToOuter,
            comma_policy: ElixirCommaPolicy::SingleArgOnly,
        });
    }
    Ok(())
}

/// Parse `&1` (tight capture argument) or `&expr` (capture operator).
pub(super) fn start_capture_unary(
    state: &mut ElixirParserState<'_>,
    min_bp: BindingPower,
    do_policy: ElixirDoBlockPolicy,
    comma_policy: ElixirCommaPolicy,
) -> Result<(), ParseError> {
    let tok = state.bump();
    let next = state.cur();
    if next.kind == LexKind::Integer
        && next.flags.has_any(LexFlags(TOK_FLAG_PRECEDED_BY_SPACE)) == LexFlag::No
    {
        let num = state.bump();
        let int_node = state.alloc_node(NodeKind::Integer, num.start, num.end, Operator::None)?;
        state.set_field(int_node, Field::Operand)?;
        let node = state.alloc_node(NodeKind::UnaryOperator, tok.start, num.end, Operator::Amp)?;
        state.link_first_child(node, int_node)?;
        state.values.push(node);
        state.frames.push(ElixirParseFrame::ExprLoop {
            min_bp,
            do_policy,
            comma_policy,
        });
        return Ok(());
    }
    let node = state.alloc_node(NodeKind::UnaryOperator, tok.start, tok.end, Operator::Amp)?;
    state.frames.push(ElixirParseFrame::ExprLoop {
        min_bp,
        do_policy,
        comma_policy,
    });
    state.frames.push(ElixirParseFrame::UnaryFinish { node });
    state.frames.push(ElixirParseFrame::ExprStart {
        min_bp: BP_CAPTURE,
        do_policy,
        comma_policy: ElixirCommaPolicy::SingleArgOnly,
    });
    Ok(())
}

/// Start parsing an `NodeKind::Sigil` after seeing `LexKind::SigilTilde`.
pub(super) fn start_sigil(
    state: &mut ElixirParserState<'_>,
    min_bp: BindingPower,
    do_policy: ElixirDoBlockPolicy,
    comma_policy: ElixirCommaPolicy,
) -> Result<(), ParseError> {
    let tilde = state.bump();
    let name_tok = state.expect(LexKind::SigilName, ExSyntaxMsg(ELIXIR_ERR_SIGIL_NAME))?;
    let open_tok = state.expect(LexKind::SigilOpen, ExSyntaxMsg(ELIXIR_ERR_SIGIL_OPEN))?;
    let node = state.alloc_node(NodeKind::Sigil, tilde.start, open_tok.end, Operator::None)?;
    let name_node = state.alloc_node(
        NodeKind::SigilName,
        name_tok.start,
        name_tok.end,
        Operator::None,
    )?;
    let last = state.append_child(node, ExDraftNodeId::NONE, name_node)?;
    state.frames.push(ElixirParseFrame::ExprLoop {
        min_bp,
        do_policy,
        comma_policy,
    });
    state.frames.push(ElixirParseFrame::QuotedLit {
        node,
        last_child: last,
        kind: ElixirQuotedLitKind::Sigil,
    });
    Ok(())
}

/// Start parsing `%{...}` or `%StructMod{...}`.
pub(super) fn start_map_or_struct(
    state: &mut ElixirParserState<'_>,
    min_bp: BindingPower,
    do_policy: ElixirDoBlockPolicy,
    comma_policy: ElixirCommaPolicy,
) -> Result<(), ParseError> {
    let pct = state.bump();
    let map = state.alloc_node(NodeKind::Map, pct.start, pct.end, Operator::None)?;
    state.frames.push(ElixirParseFrame::ExprLoop {
        min_bp,
        do_policy,
        comma_policy,
    });
    if state.cur().kind == LexKind::LBrace {
        let lbrace = state.bump();
        let content =
            state.alloc_node(NodeKind::MapContent, lbrace.end, lbrace.end, Operator::None)?;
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
        return Ok(());
    }
    let struct_start = state.cur().start;
    let struct_node =
        state.alloc_node(NodeKind::Struct, struct_start, struct_start, Operator::None)?;
    state
        .frames
        .push(ElixirParseFrame::StructAfterMod { map, struct_node });
    state.frames.push(ElixirParseFrame::ExprStart {
        min_bp: BP_DOT,
        do_policy: ElixirDoBlockPolicy::DeferToOuter,
        comma_policy: ElixirCommaPolicy::NoParenless,
    });
    Ok(())
}
