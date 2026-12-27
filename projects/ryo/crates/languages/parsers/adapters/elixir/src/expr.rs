//! Strictly iterative Pratt prefix/primary expression parsing for Elixir.

use crate::constants::{TOK_FLAG_PRECEDED_BY_NEWLINE, TOK_FLAG_PRECEDED_BY_SPACE};
use crate::frames::{
    ElixirBlockKind, ElixirCommaPolicy, ElixirDoBlockPolicy, ElixirListCursor, ElixirListKind,
    ElixirParseFrame, ElixirQuotedLitKind, ElixirSepState,
};
use crate::operators::{
    ElixirOperator, can_start_parenless_arg, is_operator_ident_kind, op_of_lex_kind,
};
use crate::parser_state::ElixirParserState;
use crate::syntax::{ElixirField, ElixirFlag, ElixirNodeKind};
use crate::tokens::{ElixirLexKind, ElixirLexToken};
use ryo_parser::{NO_NODE, ParseError};

/// Prefix `&` capture binding power (below `=` and `|>`, above `|` and `::`).
const BP_CAPTURE: u8 = 26_u8;
/// Prefix unary `+`/`-`/`!`/`^`/`not`/`~~~` binding power (above `*`/`/`/`+`/`-`/`..`, below `**`/`.`).
const BP_UNARY: u8 = 72_u8;
/// Postfix `.` / `(...)` / `[...]` / `@` tight operand binding power.
pub(crate) const BP_DOT: u8 = 80_u8;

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

/// Internal iterative prefix/primary expression step on [`ElixirParserState`].
pub(crate) trait ElixirExprStep {
    /// Parse a primary/prefix expression and transition to `ElixirParseFrame::ExprLoop`.
    fn step_expr_start(
        &mut self,
        min_bp: u8,
        do_policy: ElixirDoBlockPolicy,
        comma_policy: ElixirCommaPolicy,
    ) -> Result<(), ParseError>;
}

/// Private helper operations for [`ElixirExprStep`].
trait ElixirExprHelper {
    /// Start prefix unary operator (`+`, `-`, `!`, `not`, `^`, `~~~`) or operator-ident `&+/2`.
    fn start_prefix_unary(
        &mut self,
        tok: ElixirLexToken,
        next: ElixirLexToken,
        min_bp: u8,
        do_policy: ElixirDoBlockPolicy,
        comma_policy: ElixirCommaPolicy,
    ) -> Result<(), ParseError>;
    /// Start string, charlist, or quoted-atom primary.
    fn start_quoted_primary(
        &mut self,
        tok: ElixirLexToken,
        min_bp: u8,
        do_policy: ElixirDoBlockPolicy,
        comma_policy: ElixirCommaPolicy,
    ) -> Result<(), ParseError>;
    /// Start `(`, `[`, `{`, `<<`, or `fn` delimited primary.
    fn start_delimited_primary(
        &mut self,
        tok: ElixirLexToken,
        min_bp: u8,
        do_policy: ElixirDoBlockPolicy,
        comma_policy: ElixirCommaPolicy,
    ) -> Result<(), ParseError>;
    /// Start `@attr` unary operator primary.
    fn start_at_unary(
        &mut self,
        min_bp: u8,
        do_policy: ElixirDoBlockPolicy,
        comma_policy: ElixirCommaPolicy,
    ) -> Result<(), ParseError>;
    /// Start `&expr` / `&1` capture unary operator primary.
    fn start_capture_unary(
        &mut self,
        min_bp: u8,
        do_policy: ElixirDoBlockPolicy,
        comma_policy: ElixirCommaPolicy,
    ) -> Result<(), ParseError>;
    /// Start `~x...` sigil literal primary.
    fn start_sigil(
        &mut self,
        min_bp: u8,
        do_policy: ElixirDoBlockPolicy,
        comma_policy: ElixirCommaPolicy,
    ) -> Result<(), ParseError>;
    /// Start `%{}`, `%Mod{}`, or `%{...}` map/struct primary.
    fn start_map_or_struct(
        &mut self,
        min_bp: u8,
        do_policy: ElixirDoBlockPolicy,
        comma_policy: ElixirCommaPolicy,
    ) -> Result<(), ParseError>;
}

impl ElixirExprStep for ElixirParserState<'_> {
    fn step_expr_start(
        &mut self,
        min_bp: u8,
        do_policy: ElixirDoBlockPolicy,
        comma_policy: ElixirCommaPolicy,
    ) -> Result<(), ParseError> {
        let tok = self.cur();
        let next = self.peek(1_usize);
        if let ElixirLeafPrimary::Node(node_kind) = leaf_primary_node(tok.kind) {
            self.advance();
            let node = self.alloc_node(node_kind, tok.start, tok.end, ElixirOperator::None)?;
            self.values.push(node);
            self.frames.push(ElixirParseFrame::ExprLoop {
                min_bp,
                do_policy,
                comma_policy,
            });
            return Ok(());
        }
        if tok.kind == ElixirLexKind::OpAt {
            return self.start_at_unary(min_bp, do_policy, comma_policy);
        }
        if tok.kind == ElixirLexKind::OpAmp {
            return self.start_capture_unary(min_bp, do_policy, comma_policy);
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
            return self.start_prefix_unary(tok, next, min_bp, do_policy, comma_policy);
        }
        if tok.kind == ElixirLexKind::SigilTilde {
            return self.start_sigil(min_bp, do_policy, comma_policy);
        }
        if matches!(
            tok.kind,
            ElixirLexKind::StringStart
                | ElixirLexKind::CharlistStart
                | ElixirLexKind::QuotedAtomColon
        ) {
            return self.start_quoted_primary(tok, min_bp, do_policy, comma_policy);
        }
        if tok.kind == ElixirLexKind::Percent {
            return self.start_map_or_struct(min_bp, do_policy, comma_policy);
        }
        if matches!(
            tok.kind,
            ElixirLexKind::LParen
                | ElixirLexKind::LBracket
                | ElixirLexKind::LBrace
                | ElixirLexKind::LBitstring
                | ElixirLexKind::KwFn
        ) {
            return self.start_delimited_primary(tok, min_bp, do_policy, comma_policy);
        }
        if is_operator_ident_kind(tok.kind) == ElixirFlag::Yes
            && next.kind == ElixirLexKind::OpSlash
        {
            self.advance();
            let node = self.alloc_node(
                ElixirNodeKind::OperatorIdentifier,
                tok.start,
                tok.end,
                ElixirOperator::None,
            )?;
            self.values.push(node);
            self.frames.push(ElixirParseFrame::ExprLoop {
                min_bp,
                do_policy,
                comma_policy,
            });
            return Ok(());
        }
        Err(self.err_here("expected expression"))
    }
}

impl ElixirExprHelper for ElixirParserState<'_> {
    fn start_prefix_unary(
        &mut self,
        tok: ElixirLexToken,
        next: ElixirLexToken,
        min_bp: u8,
        do_policy: ElixirDoBlockPolicy,
        comma_policy: ElixirCommaPolicy,
    ) -> Result<(), ParseError> {
        if next.kind == ElixirLexKind::OpSlash && (next.flags & TOK_FLAG_PRECEDED_BY_SPACE) == 0_u8
        {
            self.advance();
            let node = self.alloc_node(
                ElixirNodeKind::OperatorIdentifier,
                tok.start,
                tok.end,
                ElixirOperator::None,
            )?;
            self.values.push(node);
            self.frames.push(ElixirParseFrame::ExprLoop {
                min_bp,
                do_policy,
                comma_policy,
            });
            return Ok(());
        }
        self.advance();
        let op = op_of_lex_kind(tok.kind);
        let node = self.alloc_node(ElixirNodeKind::UnaryOperator, tok.start, tok.end, op)?;
        self.frames.push(ElixirParseFrame::ExprLoop {
            min_bp,
            do_policy,
            comma_policy,
        });
        self.frames.push(ElixirParseFrame::UnaryFinish { node });
        self.frames.push(ElixirParseFrame::ExprStart {
            min_bp: BP_UNARY,
            do_policy,
            comma_policy,
        });
        Ok(())
    }

    /// Start a quoted primary (`String`, `Charlist`, `QuotedAtom`).
    fn start_quoted_primary(
        &mut self,
        tok: ElixirLexToken,
        min_bp: u8,
        do_policy: ElixirDoBlockPolicy,
        comma_policy: ElixirCommaPolicy,
    ) -> Result<(), ParseError> {
        self.frames.push(ElixirParseFrame::ExprLoop {
            min_bp,
            do_policy,
            comma_policy,
        });
        if tok.kind == ElixirLexKind::QuotedAtomColon {
            self.advance();
            let open = self.bump();
            let node = self.alloc_node(
                ElixirNodeKind::QuotedAtom,
                tok.start,
                open.end,
                ElixirOperator::None,
            )?;
            self.frames.push(ElixirParseFrame::QuotedLit {
                node,
                last_child: NO_NODE,
                kind: ElixirQuotedLitKind::QuotedAtom,
            });
            return Ok(());
        }
        self.advance();
        let (node_kind, lit_kind) = if tok.kind == ElixirLexKind::StringStart {
            (ElixirNodeKind::String, ElixirQuotedLitKind::String)
        } else {
            (ElixirNodeKind::Charlist, ElixirQuotedLitKind::Charlist)
        };
        let node = self.alloc_node(node_kind, tok.start, tok.end, ElixirOperator::None)?;
        self.frames.push(ElixirParseFrame::QuotedLit {
            node,
            last_child: NO_NODE,
            kind: lit_kind,
        });
        Ok(())
    }

    /// Start a delimited primary (`(...)`, `[...]`, `{...}`, `<<...>>`, `fn ... end`).
    fn start_delimited_primary(
        &mut self,
        tok: ElixirLexToken,
        min_bp: u8,
        do_policy: ElixirDoBlockPolicy,
        comma_policy: ElixirCommaPolicy,
    ) -> Result<(), ParseError> {
        self.advance();
        self.frames.push(ElixirParseFrame::ExprLoop {
            min_bp,
            do_policy,
            comma_policy,
        });
        if tok.kind == ElixirLexKind::LParen {
            let node = self.alloc_node(
                ElixirNodeKind::Block,
                tok.start,
                tok.end,
                ElixirOperator::None,
            )?;
            self.frames.push(ElixirParseFrame::BlockSeq {
                container: node,
                last_child: NO_NODE,
                kind: ElixirBlockKind::ParenBlock,
                sep: ElixirSepState::Start,
            });
            return Ok(());
        }
        if tok.kind == ElixirLexKind::KwFn {
            let node = self.alloc_node(
                ElixirNodeKind::AnonymousFunction,
                tok.start,
                tok.end,
                ElixirOperator::None,
            )?;
            self.frames.push(ElixirParseFrame::BlockSeq {
                container: node,
                last_child: NO_NODE,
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
        let node = self.alloc_node(node_kind, tok.start, tok.end, ElixirOperator::None)?;
        self.frames.push(ElixirParseFrame::ItemList {
            cursor: ElixirListCursor {
                container: node,
                last_child: NO_NODE,
                kw_node: NO_NODE,
                kw_last: NO_NODE,
                kind: list_kind,
            },
        });
        Ok(())
    }

    /// Parse `@attr` or `@attr arg1, arg2` module attribute unary operator.
    fn start_at_unary(
        &mut self,
        min_bp: u8,
        do_policy: ElixirDoBlockPolicy,
        comma_policy: ElixirCommaPolicy,
    ) -> Result<(), ParseError> {
        let tok = self.bump();
        let node = self.alloc_node(
            ElixirNodeKind::UnaryOperator,
            tok.start,
            tok.end,
            ElixirOperator::At,
        )?;
        let next = self.cur();
        let after = self.peek(1_usize);
        let after2 = self.peek(2_usize);
        let is_attr_call = next.kind == ElixirLexKind::Ident
            && ((after.kind == ElixirLexKind::LParen
                && (after.flags & (TOK_FLAG_PRECEDED_BY_SPACE | TOK_FLAG_PRECEDED_BY_NEWLINE))
                    == 0_u8)
                || can_start_parenless_arg(after, after2) == ElixirFlag::Yes
                || after.kind == ElixirLexKind::KwDo);
        self.frames.push(ElixirParseFrame::ExprLoop {
            min_bp,
            do_policy,
            comma_policy,
        });
        self.frames.push(ElixirParseFrame::UnaryFinish { node });
        if is_attr_call {
            self.frames.push(ElixirParseFrame::ExprStart {
                min_bp: BP_DOT,
                do_policy,
                comma_policy,
            });
        } else {
            self.frames.push(ElixirParseFrame::ExprStart {
                min_bp: BP_DOT.saturating_add(1_u8),
                do_policy: ElixirDoBlockPolicy::DeferToOuter,
                comma_policy: ElixirCommaPolicy::SingleArgOnly,
            });
        }
        Ok(())
    }

    /// Parse `&1` (tight capture argument) or `&expr` (capture operator).
    fn start_capture_unary(
        &mut self,
        min_bp: u8,
        do_policy: ElixirDoBlockPolicy,
        comma_policy: ElixirCommaPolicy,
    ) -> Result<(), ParseError> {
        let tok = self.bump();
        let next = self.cur();
        if next.kind == ElixirLexKind::Integer && (next.flags & TOK_FLAG_PRECEDED_BY_SPACE) == 0_u8
        {
            let num = self.bump();
            let int_node = self.alloc_node(
                ElixirNodeKind::Integer,
                num.start,
                num.end,
                ElixirOperator::None,
            )?;
            self.set_field(int_node, ElixirField::Operand)?;
            let node = self.alloc_node(
                ElixirNodeKind::UnaryOperator,
                tok.start,
                num.end,
                ElixirOperator::Amp,
            )?;
            self.link_first_child(node, int_node)?;
            self.values.push(node);
            self.frames.push(ElixirParseFrame::ExprLoop {
                min_bp,
                do_policy,
                comma_policy,
            });
            return Ok(());
        }
        let node = self.alloc_node(
            ElixirNodeKind::UnaryOperator,
            tok.start,
            tok.end,
            ElixirOperator::Amp,
        )?;
        self.frames.push(ElixirParseFrame::ExprLoop {
            min_bp,
            do_policy,
            comma_policy,
        });
        self.frames.push(ElixirParseFrame::UnaryFinish { node });
        self.frames.push(ElixirParseFrame::ExprStart {
            min_bp: BP_CAPTURE,
            do_policy,
            comma_policy: ElixirCommaPolicy::SingleArgOnly,
        });
        Ok(())
    }

    /// Start parsing an `ElixirNodeKind::Sigil` after seeing `ElixirLexKind::SigilTilde`.
    fn start_sigil(
        &mut self,
        min_bp: u8,
        do_policy: ElixirDoBlockPolicy,
        comma_policy: ElixirCommaPolicy,
    ) -> Result<(), ParseError> {
        let tilde = self.bump();
        let name_tok = self.expect(ElixirLexKind::SigilName, "expected sigil name after `~`")?;
        let open_tok = self.expect(ElixirLexKind::SigilOpen, "expected sigil opening delimiter")?;
        let node = self.alloc_node(
            ElixirNodeKind::Sigil,
            tilde.start,
            open_tok.end,
            ElixirOperator::None,
        )?;
        let name_node = self.alloc_node(
            ElixirNodeKind::SigilName,
            name_tok.start,
            name_tok.end,
            ElixirOperator::None,
        )?;
        let last = self.append_child(node, NO_NODE, name_node)?;
        self.frames.push(ElixirParseFrame::ExprLoop {
            min_bp,
            do_policy,
            comma_policy,
        });
        self.frames.push(ElixirParseFrame::QuotedLit {
            node,
            last_child: last,
            kind: ElixirQuotedLitKind::Sigil,
        });
        Ok(())
    }

    /// Start parsing `%{...}` or `%StructMod{...}`.
    fn start_map_or_struct(
        &mut self,
        min_bp: u8,
        do_policy: ElixirDoBlockPolicy,
        comma_policy: ElixirCommaPolicy,
    ) -> Result<(), ParseError> {
        let pct = self.bump();
        let map = self.alloc_node(
            ElixirNodeKind::Map,
            pct.start,
            pct.end,
            ElixirOperator::None,
        )?;
        self.frames.push(ElixirParseFrame::ExprLoop {
            min_bp,
            do_policy,
            comma_policy,
        });
        if self.cur().kind == ElixirLexKind::LBrace {
            let lbrace = self.bump();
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
            return Ok(());
        }
        let struct_start = self.cur().start;
        let struct_node = self.alloc_node(
            ElixirNodeKind::Struct,
            struct_start,
            struct_start,
            ElixirOperator::None,
        )?;
        self.frames
            .push(ElixirParseFrame::StructAfterMod { map, struct_node });
        self.frames.push(ElixirParseFrame::ExprStart {
            min_bp: BP_DOT,
            do_policy: ElixirDoBlockPolicy::DeferToOuter,
            comma_policy: ElixirCommaPolicy::NoParenless,
        });
        Ok(())
    }
}
