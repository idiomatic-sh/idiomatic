//! Strictly iterative Pratt prefix/primary expression parsing for Elixir.

use crate::constants::{
    ELIXIR_ERR_EXPR, ELIXIR_ERR_SIGIL_NAME, ELIXIR_ERR_SIGIL_OPEN, TOK_FLAG_PRECEDED_BY_NEWLINE,
    TOK_FLAG_PRECEDED_BY_SPACE,
};
use crate::frames::{
    ElixirBlockKind, ElixirCommaPolicy, ElixirDoBlockPolicy, ElixirListCursor, ElixirListKind,
    ElixirParseFrame, ElixirQuotedLitKind, ElixirSepState,
};
use crate::operators::{self, BP_DOT, ElixirOperator};
use crate::parser_state::ElixirParserState;
use crate::schema::{BindingPower, ElixirLexFlags, ExDraftNodeId, ExSyntaxMsg, ExTokPos};
use crate::syntax::{ElixirField, ElixirFlag, ElixirNodeKind};
use crate::tokens::{ElixirLexKind, ElixirLexToken};
use ryo_parser::ParseError;

/// Prefix `&` capture binding power (below `=` and `|>`, above `|` and `::`).
const BP_CAPTURE: BindingPower = BindingPower(26_u8);
/// Prefix unary `+`/`-`/`!`/`^`/`not`/`~~~` binding power (above `*`/`/`/`+`/`-`/`..`, below `**`/`.`).
const BP_UNARY: BindingPower = BindingPower(72_u8);

/// Closed result of testing whether a token is a single-token leaf primary.
enum ElixirLeafPrimary {
    /// Simple leaf primary with this `ElixirNodeKind`.
    Node(ElixirNodeKind),
    /// Requires compound or unary dispatch.
    None,
}

/// Map a simple leaf primary token to its `ElixirNodeKind`, if applicable.
const fn leaf_primary_node(kind: ElixirLexKind) -> ElixirLeafPrimary {
    if matches!(kind, ElixirLexKind::Ident | ElixirLexKind::Ellipsis) {
        return ElixirLeafPrimary::Node(ElixirNodeKind::Identifier);
    }
    if matches!(kind, ElixirLexKind::Alias) {
        return ElixirLeafPrimary::Node(ElixirNodeKind::Alias);
    }
    if matches!(kind, ElixirLexKind::Atom) {
        return ElixirLeafPrimary::Node(ElixirNodeKind::Atom);
    }
    if matches!(kind, ElixirLexKind::Integer) {
        return ElixirLeafPrimary::Node(ElixirNodeKind::Integer);
    }
    if matches!(kind, ElixirLexKind::Float) {
        return ElixirLeafPrimary::Node(ElixirNodeKind::Float);
    }
    if matches!(kind, ElixirLexKind::Char) {
        return ElixirLeafPrimary::Node(ElixirNodeKind::Char);
    }
    if matches!(kind, ElixirLexKind::KwTrue | ElixirLexKind::KwFalse) {
        return ElixirLeafPrimary::Node(ElixirNodeKind::Boolean);
    }
    if matches!(kind, ElixirLexKind::KwNil) {
        return ElixirLeafPrimary::Node(ElixirNodeKind::Nil);
    }
    if matches!(kind, ElixirLexKind::OpRange) {
        return ElixirLeafPrimary::Node(ElixirNodeKind::OperatorIdentifier);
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
        let node = state.alloc_node(node_kind, tok.start, tok.end, ElixirOperator::None)?;
        state.values.push(node);
        state.frames.push(ElixirParseFrame::ExprLoop {
            min_bp,
            do_policy,
            comma_policy,
        });
        return Ok(());
    }
    if tok.kind == ElixirLexKind::OpAt {
        return start_at_unary(state, min_bp, do_policy, comma_policy);
    }
    if tok.kind == ElixirLexKind::OpAmp {
        return start_capture_unary(state, min_bp, do_policy, comma_policy);
    }
    if matches!(
        tok.kind,
        ElixirLexKind::OpPlus
            | ElixirLexKind::OpMinus
            | ElixirLexKind::OpBang
            | ElixirLexKind::OpKwNot
            | ElixirLexKind::OpCaret
            | ElixirLexKind::OpBitNot
    ) {
        return start_prefix_unary(state, tok, next, min_bp, do_policy, comma_policy);
    }
    if tok.kind == ElixirLexKind::SigilTilde {
        return start_sigil(state, min_bp, do_policy, comma_policy);
    }
    if matches!(
        tok.kind,
        ElixirLexKind::StringStart | ElixirLexKind::CharlistStart | ElixirLexKind::QuotedAtomColon
    ) {
        return start_quoted_primary(state, tok, min_bp, do_policy, comma_policy);
    }
    if tok.kind == ElixirLexKind::Percent {
        return start_map_or_struct(state, min_bp, do_policy, comma_policy);
    }
    if matches!(
        tok.kind,
        ElixirLexKind::LParen
            | ElixirLexKind::LBracket
            | ElixirLexKind::LBrace
            | ElixirLexKind::LBitstring
            | ElixirLexKind::KwFn
    ) {
        return start_delimited_primary(state, tok, min_bp, do_policy, comma_policy);
    }
    if operators::is_operator_ident_kind(tok.kind) == ElixirFlag::Yes
        && next.kind == ElixirLexKind::OpSlash
    {
        state.advance();
        let node = state.alloc_node(
            ElixirNodeKind::OperatorIdentifier,
            tok.start,
            tok.end,
            ElixirOperator::None,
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
    tok: ElixirLexToken,
    next: ElixirLexToken,
    min_bp: BindingPower,
    do_policy: ElixirDoBlockPolicy,
    comma_policy: ElixirCommaPolicy,
) -> Result<(), ParseError> {
    if next.kind == ElixirLexKind::OpSlash
        && next
            .flags
            .has_any(ElixirLexFlags(TOK_FLAG_PRECEDED_BY_SPACE))
            == ElixirFlag::No
    {
        state.advance();
        let node = state.alloc_node(
            ElixirNodeKind::OperatorIdentifier,
            tok.start,
            tok.end,
            ElixirOperator::None,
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
    let node = state.alloc_node(ElixirNodeKind::UnaryOperator, tok.start, tok.end, op)?;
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
    tok: ElixirLexToken,
    min_bp: BindingPower,
    do_policy: ElixirDoBlockPolicy,
    comma_policy: ElixirCommaPolicy,
) -> Result<(), ParseError> {
    state.frames.push(ElixirParseFrame::ExprLoop {
        min_bp,
        do_policy,
        comma_policy,
    });
    if tok.kind == ElixirLexKind::QuotedAtomColon {
        state.advance();
        let open = state.bump();
        let node = state.alloc_node(
            ElixirNodeKind::QuotedAtom,
            tok.start,
            open.end,
            ElixirOperator::None,
        )?;
        state.frames.push(ElixirParseFrame::QuotedLit {
            node,
            last_child: ExDraftNodeId::NONE,
            kind: ElixirQuotedLitKind::QuotedAtom,
        });
        return Ok(());
    }
    state.advance();
    let (node_kind, lit_kind) = if tok.kind == ElixirLexKind::StringStart {
        (ElixirNodeKind::String, ElixirQuotedLitKind::String)
    } else {
        (ElixirNodeKind::Charlist, ElixirQuotedLitKind::Charlist)
    };
    let node = state.alloc_node(node_kind, tok.start, tok.end, ElixirOperator::None)?;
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
    tok: ElixirLexToken,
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
    if tok.kind == ElixirLexKind::LParen {
        let node = state.alloc_node(
            ElixirNodeKind::Block,
            tok.start,
            tok.end,
            ElixirOperator::None,
        )?;
        state.frames.push(ElixirParseFrame::BlockSeq {
            container: node,
            last_child: ExDraftNodeId::NONE,
            kind: ElixirBlockKind::ParenBlock,
            sep: ElixirSepState::Start,
        });
        return Ok(());
    }
    if tok.kind == ElixirLexKind::KwFn {
        let node = state.alloc_node(
            ElixirNodeKind::AnonymousFunction,
            tok.start,
            tok.end,
            ElixirOperator::None,
        )?;
        state.frames.push(ElixirParseFrame::BlockSeq {
            container: node,
            last_child: ExDraftNodeId::NONE,
            kind: ElixirBlockKind::AnonFn,
            sep: ElixirSepState::Start,
        });
        return Ok(());
    }
    let (node_kind, list_kind) = if tok.kind == ElixirLexKind::LBracket {
        (ElixirNodeKind::List, ElixirListKind::List)
    } else if tok.kind == ElixirLexKind::LBrace {
        (ElixirNodeKind::Tuple, ElixirListKind::Tuple)
    } else {
        (ElixirNodeKind::Bitstring, ElixirListKind::Bitstring)
    };
    let node = state.alloc_node(node_kind, tok.start, tok.end, ElixirOperator::None)?;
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
    let node = state.alloc_node(
        ElixirNodeKind::UnaryOperator,
        tok.start,
        tok.end,
        ElixirOperator::At,
    )?;
    let next = state.cur();
    let after = state.peek(ExTokPos(1_usize));
    let after2 = state.peek(ExTokPos(2_usize));
    let is_attr_call = next.kind == ElixirLexKind::Ident
        && ((after.kind == ElixirLexKind::LParen
            && after.flags.has_any(ElixirLexFlags(
                TOK_FLAG_PRECEDED_BY_SPACE | TOK_FLAG_PRECEDED_BY_NEWLINE,
            )) == ElixirFlag::No)
            || operators::can_start_parenless_arg(after, after2) == ElixirFlag::Yes
            || after.kind == ElixirLexKind::KwDo);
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
    if next.kind == ElixirLexKind::Integer
        && next
            .flags
            .has_any(ElixirLexFlags(TOK_FLAG_PRECEDED_BY_SPACE))
            == ElixirFlag::No
    {
        let num = state.bump();
        let int_node = state.alloc_node(
            ElixirNodeKind::Integer,
            num.start,
            num.end,
            ElixirOperator::None,
        )?;
        state.set_field(int_node, ElixirField::Operand)?;
        let node = state.alloc_node(
            ElixirNodeKind::UnaryOperator,
            tok.start,
            num.end,
            ElixirOperator::Amp,
        )?;
        state.link_first_child(node, int_node)?;
        state.values.push(node);
        state.frames.push(ElixirParseFrame::ExprLoop {
            min_bp,
            do_policy,
            comma_policy,
        });
        return Ok(());
    }
    let node = state.alloc_node(
        ElixirNodeKind::UnaryOperator,
        tok.start,
        tok.end,
        ElixirOperator::Amp,
    )?;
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

/// Start parsing an `ElixirNodeKind::Sigil` after seeing `ElixirLexKind::SigilTilde`.
pub(super) fn start_sigil(
    state: &mut ElixirParserState<'_>,
    min_bp: BindingPower,
    do_policy: ElixirDoBlockPolicy,
    comma_policy: ElixirCommaPolicy,
) -> Result<(), ParseError> {
    let tilde = state.bump();
    let name_tok = state.expect(ElixirLexKind::SigilName, ExSyntaxMsg(ELIXIR_ERR_SIGIL_NAME))?;
    let open_tok = state.expect(ElixirLexKind::SigilOpen, ExSyntaxMsg(ELIXIR_ERR_SIGIL_OPEN))?;
    let node = state.alloc_node(
        ElixirNodeKind::Sigil,
        tilde.start,
        open_tok.end,
        ElixirOperator::None,
    )?;
    let name_node = state.alloc_node(
        ElixirNodeKind::SigilName,
        name_tok.start,
        name_tok.end,
        ElixirOperator::None,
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
    let map = state.alloc_node(
        ElixirNodeKind::Map,
        pct.start,
        pct.end,
        ElixirOperator::None,
    )?;
    state.frames.push(ElixirParseFrame::ExprLoop {
        min_bp,
        do_policy,
        comma_policy,
    });
    if state.cur().kind == ElixirLexKind::LBrace {
        let lbrace = state.bump();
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
        return Ok(());
    }
    let struct_start = state.cur().start;
    let struct_node = state.alloc_node(
        ElixirNodeKind::Struct,
        struct_start,
        struct_start,
        ElixirOperator::None,
    )?;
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
