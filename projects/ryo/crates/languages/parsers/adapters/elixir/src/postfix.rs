//! Strictly iterative postfix (`.`, `(...)`, `[...]`, parenless calls, `do..end`) and infix operator parser.

use crate::constants::{TOK_FLAG_PRECEDED_BY_NEWLINE, TOK_FLAG_PRECEDED_BY_SPACE};
use crate::expr::BP_DOT;
use crate::frames::{
    ElixirBlockKind, ElixirCommaPolicy, ElixirDoBlockPolicy, ElixirInfixLookup, ElixirInfixOp,
    ElixirListCursor, ElixirListKind, ElixirParseFrame, ElixirQuotedLitKind, ElixirSepState,
};
use crate::operators::{
    ElixirOperator, can_start_parenless_arg, classify_infix, is_operator_ident_kind,
};
use crate::parser_state::{
    DRAFT_FLAG_HAS_ARGS, DRAFT_FLAG_HAS_DO, DRAFT_FLAG_IS_RANGE, ElixirParserState,
};
use crate::syntax::{ElixirField, ElixirFlag, ElixirNodeKind};
use crate::tokens::ElixirLexKind;
use ryo_parser::{NO_NODE, ParseError, SourceOffset};

/// Outcome of handling a postfix `.` operator on `lhs`.
enum ElixirDotOutcome {
    /// Postfix `.` finished inline with updated `lhs` node index.
    Inline(u32),
    /// Postfix `.` pushed continuation frames onto `self.frames`.
    Deferred,
}

/// Active Pratt expression loop policy context.
#[derive(Clone, Copy)]
struct ElixirExprCtx {
    /// Active expression minimum binding power.
    min_bp: u8,
    /// Active `do..end` attachment policy.
    do_policy: ElixirDoBlockPolicy,
    /// Active parenless comma policy.
    comma_policy: ElixirCommaPolicy,
}

/// Bundled context for `.{...}`, `.()`, and `."quoted"` deferred dot suffixes.
#[derive(Clone, Copy)]
struct ElixirDeferredDotCtx {
    /// Draft index of left operand.
    lhs: u32,
    /// Full-source start byte offset of `lhs`.
    lhs_start: SourceOffset,
    /// Full-source end byte offset of the `.` token.
    dot_end: SourceOffset,
    /// Enclosing expression loop context.
    expr: ElixirExprCtx,
}

/// Whether `kind` is a keyword that is valid as a field/function name after `.`.
const fn is_dot_keyword_ident(kind: ElixirLexKind) -> ElixirFlag {
    if matches!(
        kind,
        ElixirLexKind::Ident
            | ElixirLexKind::KwDo
            | ElixirLexKind::KwEnd
            | ElixirLexKind::KwFn
            | ElixirLexKind::KwAfter
            | ElixirLexKind::KwCatch
            | ElixirLexKind::KwElse
            | ElixirLexKind::KwRescue
            | ElixirLexKind::KwTrue
            | ElixirLexKind::KwFalse
            | ElixirLexKind::KwNil
            | ElixirLexKind::OpKwAnd
            | ElixirLexKind::OpKwOr
            | ElixirLexKind::OpKwNot
            | ElixirLexKind::OpIn
            | ElixirLexKind::OpWhen
    ) {
        ElixirFlag::Yes
    } else {
        ElixirFlag::No
    }
}

/// Internal iterative postfix and infix expression steps on [`ElixirParserState`].
pub(crate) trait ElixirPostfixStep {
    /// Finish `UnaryOperator` after its operand expression completes.
    fn step_unary_finish(&mut self, node: u32) -> Result<(), ParseError>;
    /// Finish `BinaryOperator` after its right operand expression completes.
    fn step_binary_finish(&mut self, node: u32) -> Result<(), ParseError>;
    /// Finish `AccessCall` after its subscript key expression completes and consume `]`.
    fn step_access_finish(&mut self, node: u32) -> Result<(), ParseError>;
    /// Finish `Dot` with tuple RHS (`A.B.{C, D}`).
    fn step_dot_tuple_finish(&mut self, dot: u32) -> Result<(), ParseError>;
    /// Finish `Dot` with quoted method name (`a."foo"`), wrapped in `Call`.
    fn step_dot_quoted_finish(&mut self, dot: u32, call: u32) -> Result<(), ParseError>;
    /// Attach completed `Arguments` to `Call`.
    fn step_call_args_finish(&mut self, call: u32) -> Result<(), ParseError>;
    /// Attach completed `DoBlock` to `Call`.
    fn step_do_block_finish(&mut self, call: u32) -> Result<(), ParseError>;
    /// Iteratively process postfix (`.`, `(...)`, `[...]`, parenless args, `do..end`) and binary ops.
    fn step_expr_loop(
        &mut self,
        min_bp: u8,
        do_policy: ElixirDoBlockPolicy,
        comma_policy: ElixirCommaPolicy,
    ) -> Result<(), ParseError>;
}

/// Private helper operations for [`ElixirPostfixStep`].
trait ElixirPostfixHelper {
    /// Push frames for a parenthesized call `f(...)` or chained call.
    fn push_paren_call(&mut self, lhs: u32, ctx: ElixirExprCtx) -> Result<(), ParseError>;
    /// Push frames for an access subscript `lhs[key]`.
    fn push_access_call(&mut self, lhs: u32, ctx: ElixirExprCtx) -> Result<(), ParseError>;
    /// Push frames for a parenless call `lhs arg1, arg2`.
    fn push_parenless_call(
        &mut self,
        lhs: u32,
        arg_start: SourceOffset,
        ctx: ElixirExprCtx,
    ) -> Result<(), ParseError>;
    /// Push frames for a `do..end` block attached to `lhs`.
    fn push_do_block(&mut self, lhs: u32, ctx: ElixirExprCtx) -> Result<(), ParseError>;
    /// Push frames for a binary infix operator.
    fn push_binary_infix(
        &mut self,
        lhs: u32,
        infix: ElixirInfixOp,
        ctx: ElixirExprCtx,
    ) -> Result<(), ParseError>;
    /// Parse a postfix `.` member access, alias chain, or deferred dot suffix.
    fn handle_postfix_dot(
        &mut self,
        lhs: u32,
        ctx: ElixirExprCtx,
    ) -> Result<ElixirDotOutcome, ParseError>;
    /// Push frames for `.{...}` tuple projection.
    fn push_dot_tuple(&mut self, ctx: ElixirDeferredDotCtx) -> Result<(), ParseError>;
    /// Push frames for `.()` anonymous function invocation.
    fn push_dot_anon_call(&mut self, ctx: ElixirDeferredDotCtx) -> Result<(), ParseError>;
    /// Push frames for `."quoted"` method call.
    fn push_dot_quoted(&mut self, ctx: ElixirDeferredDotCtx) -> Result<(), ParseError>;
    /// Wrap `lhs.right` into `Call { target: Dot { left: lhs, right } }`.
    fn wrap_dot_call(
        &mut self,
        lhs: u32,
        lhs_start: SourceOffset,
        right: u32,
        end: SourceOffset,
    ) -> Result<u32, ParseError>;
    /// Check whether `lhs` is a `..` range expression (unwrapping single-child parens).
    fn is_range_expr(&self, lhs: u32) -> Result<ElixirFlag, ParseError>;
    /// Check whether `lhs` can accept parenthesized `(...)` call arguments in O(1).
    fn can_take_paren_args(&self, lhs: u32) -> Result<ElixirFlag, ParseError>;
    /// Check whether `lhs` can accept parenless call arguments in O(1).
    fn can_take_parenless_args(&self, lhs: u32) -> Result<ElixirFlag, ParseError>;
    /// Ensure `lhs` is wrapped in an `ElixirNodeKind::Call`.
    fn ensure_call_wrapper(&mut self, lhs: u32) -> Result<u32, ParseError>;
}

impl ElixirPostfixStep for ElixirParserState<'_> {
    fn step_unary_finish(&mut self, node: u32) -> Result<(), ParseError> {
        let operand = self.pop_value()?;
        self.set_field(operand, ElixirField::Operand)?;
        self.link_first_child(node, operand)?;
        self.expand_span_to_child(node, operand)?;
        self.values.push(node);
        Ok(())
    }

    fn step_binary_finish(&mut self, node: u32) -> Result<(), ParseError> {
        let rhs = self.pop_value()?;
        self.set_field(rhs, ElixirField::Right)?;
        self.push_tail_child(node, rhs)?;
        self.expand_span_to_child(node, rhs)?;
        self.values.push(node);
        Ok(())
    }

    fn step_access_finish(&mut self, node: u32) -> Result<(), ParseError> {
        let key = self.pop_value()?;
        let rbrack = self.expect(
            ElixirLexKind::RBracket,
            "expected `]` to close access subscript",
        )?;
        self.set_field(key, ElixirField::Key)?;
        self.push_tail_child(node, key)?;
        self.set_end(node, rbrack.end)?;
        self.values.push(node);
        Ok(())
    }

    fn step_dot_tuple_finish(&mut self, dot: u32) -> Result<(), ParseError> {
        let tuple = self.pop_value()?;
        self.set_field(tuple, ElixirField::Right)?;
        self.push_tail_child(dot, tuple)?;
        self.expand_span_to_child(dot, tuple)?;
        self.values.push(dot);
        Ok(())
    }

    fn step_dot_quoted_finish(&mut self, dot: u32, call: u32) -> Result<(), ParseError> {
        let right = self.pop_value()?;
        self.set_field(right, ElixirField::Right)?;
        self.push_tail_child(dot, right)?;
        self.expand_span_to_child(dot, right)?;
        self.expand_span_to_child(call, dot)?;
        self.values.push(call);
        Ok(())
    }

    fn step_call_args_finish(&mut self, call: u32) -> Result<(), ParseError> {
        let args = self.pop_value()?;
        self.push_tail_child(call, args)?;
        self.mark_call_flag(call, DRAFT_FLAG_HAS_ARGS)?;
        self.expand_span_to_child(call, args)?;
        self.values.push(call);
        Ok(())
    }

    fn step_do_block_finish(&mut self, call: u32) -> Result<(), ParseError> {
        let do_block = self.pop_value()?;
        self.push_tail_child(call, do_block)?;
        self.mark_call_flag(call, DRAFT_FLAG_HAS_DO)?;
        self.expand_span_to_child(call, do_block)?;
        self.values.push(call);
        Ok(())
    }

    fn step_expr_loop(
        &mut self,
        min_bp: u8,
        do_policy: ElixirDoBlockPolicy,
        comma_policy: ElixirCommaPolicy,
    ) -> Result<(), ParseError> {
        let ctx = ElixirExprCtx {
            min_bp,
            do_policy,
            comma_policy,
        };
        let mut lhs = self.pop_value()?;
        loop {
            let cur = self.cur();
            if cur.kind == ElixirLexKind::OpDot && BP_DOT >= ctx.min_bp {
                match self.handle_postfix_dot(lhs, ctx)? {
                    ElixirDotOutcome::Inline(updated) => {
                        lhs = updated;
                        continue;
                    }
                    ElixirDotOutcome::Deferred => return Ok(()),
                }
            }
            if cur.kind == ElixirLexKind::LParen
                && (cur.flags & (TOK_FLAG_PRECEDED_BY_SPACE | TOK_FLAG_PRECEDED_BY_NEWLINE)) == 0_u8
                && BP_DOT >= ctx.min_bp
                && self.can_take_paren_args(lhs)? == ElixirFlag::Yes
            {
                return self.push_paren_call(lhs, ctx);
            }
            if cur.kind == ElixirLexKind::LBracket
                && (cur.flags & (TOK_FLAG_PRECEDED_BY_SPACE | TOK_FLAG_PRECEDED_BY_NEWLINE)) == 0_u8
                && BP_DOT >= ctx.min_bp
            {
                return self.push_access_call(lhs, ctx);
            }
            if ctx.comma_policy != ElixirCommaPolicy::NoParenless
                && self.can_take_parenless_args(lhs)? == ElixirFlag::Yes
                && can_start_parenless_arg(cur, self.peek(1_usize)) == ElixirFlag::Yes
            {
                return self.push_parenless_call(lhs, cur.start, ctx);
            }
            if self.can_attach_do_block(lhs, ctx.do_policy)? == ElixirFlag::Yes {
                return self.push_do_block(lhs, ctx);
            }
            let ElixirInfixLookup::Op(infix) = classify_infix(cur, self.peek(1_usize)) else {
                break;
            };
            if infix.left_bp < ctx.min_bp {
                break;
            }
            return self.push_binary_infix(lhs, infix, ctx);
        }
        self.values.push(lhs);
        Ok(())
    }
}

impl ElixirPostfixHelper for ElixirParserState<'_> {
    fn push_paren_call(&mut self, lhs: u32, ctx: ElixirExprCtx) -> Result<(), ParseError> {
        let dnode = *self.draft_slot(lhs)?;
        let reuse_call = dnode.kind() == ElixirNodeKind::Call
            && (dnode.meta().call_flags & (DRAFT_FLAG_HAS_ARGS | DRAFT_FLAG_HAS_DO)) == 0_u8;
        let call = if reuse_call {
            lhs
        } else {
            self.set_field(lhs, ElixirField::Target)?;
            let wrapped = self.alloc_node(
                ElixirNodeKind::Call,
                dnode.start(),
                dnode.end(),
                ElixirOperator::None,
            )?;
            self.link_first_child(wrapped, lhs)?;
            wrapped
        };
        let lparen = self.bump();
        let args = self.alloc_node(
            ElixirNodeKind::Arguments,
            lparen.start,
            lparen.end,
            ElixirOperator::None,
        )?;
        self.frames.push(ElixirParseFrame::ExprLoop {
            min_bp: ctx.min_bp,
            do_policy: ctx.do_policy,
            comma_policy: ctx.comma_policy,
        });
        self.frames.push(ElixirParseFrame::CallArgsFinish { call });
        self.frames.push(ElixirParseFrame::ItemList {
            cursor: ElixirListCursor {
                container: args,
                last_child: NO_NODE,
                kw_node: NO_NODE,
                kw_last: NO_NODE,
                kind: ElixirListKind::ParenArgs,
            },
        });
        Ok(())
    }

    fn push_access_call(&mut self, lhs: u32, ctx: ElixirExprCtx) -> Result<(), ParseError> {
        let (lhs_start, _, _) = self.draft_info(lhs)?;
        let lbrack = self.bump();
        let access = self.alloc_node(
            ElixirNodeKind::AccessCall,
            lhs_start,
            lbrack.end,
            ElixirOperator::None,
        )?;
        self.set_field(lhs, ElixirField::Target)?;
        self.link_first_child(access, lhs)?;
        self.frames.push(ElixirParseFrame::ExprLoop {
            min_bp: ctx.min_bp,
            do_policy: ctx.do_policy,
            comma_policy: ctx.comma_policy,
        });
        self.frames
            .push(ElixirParseFrame::AccessFinish { node: access });
        self.frames.push(ElixirParseFrame::ExprStart {
            min_bp: 0_u8,
            do_policy: ElixirDoBlockPolicy::Allow,
            comma_policy: ElixirCommaPolicy::SingleArgOnly,
        });
        Ok(())
    }

    fn push_parenless_call(
        &mut self,
        lhs: u32,
        arg_start: SourceOffset,
        ctx: ElixirExprCtx,
    ) -> Result<(), ParseError> {
        let call = self.ensure_call_wrapper(lhs)?;
        let args = self.alloc_node(
            ElixirNodeKind::Arguments,
            arg_start,
            arg_start,
            ElixirOperator::None,
        )?;
        let list_kind = match ctx.comma_policy {
            ElixirCommaPolicy::AllowCommas => ElixirListKind::ParenlessArgs,
            ElixirCommaPolicy::SingleArgOnly => {
                if ctx.do_policy == ElixirDoBlockPolicy::Allow
                    && self.has_do_before_delim() == ElixirFlag::Yes
                {
                    ElixirListKind::ParenlessArgs
                } else {
                    ElixirListKind::ParenlessSingleArg
                }
            }
            ElixirCommaPolicy::NoParenless => ElixirListKind::ParenlessSingleArg,
        };
        self.frames.push(ElixirParseFrame::ExprLoop {
            min_bp: ctx.min_bp,
            do_policy: ctx.do_policy,
            comma_policy: ctx.comma_policy,
        });
        self.frames.push(ElixirParseFrame::CallArgsFinish { call });
        self.frames.push(ElixirParseFrame::ItemList {
            cursor: ElixirListCursor {
                container: args,
                last_child: NO_NODE,
                kw_node: NO_NODE,
                kw_last: NO_NODE,
                kind: list_kind,
            },
        });
        Ok(())
    }

    fn push_do_block(&mut self, lhs: u32, ctx: ElixirExprCtx) -> Result<(), ParseError> {
        let call = self.ensure_call_wrapper(lhs)?;
        let do_tok = self.bump();
        let do_block = self.alloc_node(
            ElixirNodeKind::DoBlock,
            do_tok.start,
            do_tok.end,
            ElixirOperator::None,
        )?;
        self.frames.push(ElixirParseFrame::ExprLoop {
            min_bp: ctx.min_bp,
            do_policy: ctx.do_policy,
            comma_policy: ctx.comma_policy,
        });
        self.frames.push(ElixirParseFrame::DoBlockFinish { call });
        self.frames.push(ElixirParseFrame::BlockSeq {
            container: do_block,
            last_child: NO_NODE,
            kind: ElixirBlockKind::DoBlock,
            sep: ElixirSepState::Start,
        });
        Ok(())
    }

    fn push_binary_infix(
        &mut self,
        lhs: u32,
        infix: ElixirInfixOp,
        ctx: ElixirExprCtx,
    ) -> Result<(), ParseError> {
        if infix.op == ElixirOperator::Step && self.is_range_expr(lhs)? == ElixirFlag::No {
            return Err(
                self.err_here("the range step operator `//` must immediately follow a range `..`")
            );
        }
        let (lhs_start, _, _) = self.draft_info(lhs)?;
        let op_end = if infix.tok_count == 2_u8 {
            let first_tok = self.bump();
            debug_assert_eq!(
                first_tok.kind,
                ElixirLexKind::OpKwNot,
                "2-token op starts with not"
            );
            self.bump().end
        } else {
            self.bump().end
        };
        let bin = self.alloc_node(ElixirNodeKind::BinaryOperator, lhs_start, op_end, infix.op)?;
        if infix.op == ElixirOperator::Range {
            self.mark_call_flag(bin, DRAFT_FLAG_IS_RANGE)?;
        }
        self.set_field(lhs, ElixirField::Left)?;
        self.link_first_child(bin, lhs)?;

        if matches!(infix.op, ElixirOperator::Bar | ElixirOperator::When)
            && self.cur().kind == ElixirLexKind::Keyword
        {
            let kw_start = self.cur().start;
            let kw = self.alloc_node(
                ElixirNodeKind::Keywords,
                kw_start,
                kw_start,
                ElixirOperator::None,
            )?;
            let kw_list_kind = if infix.op == ElixirOperator::Bar {
                ElixirListKind::BarKeywords
            } else {
                ElixirListKind::ParenlessArgs
            };
            self.frames.push(ElixirParseFrame::ExprLoop {
                min_bp: ctx.min_bp,
                do_policy: ctx.do_policy,
                comma_policy: ctx.comma_policy,
            });
            self.frames
                .push(ElixirParseFrame::BarKeywordsFinish { bar: bin });
            self.frames.push(ElixirParseFrame::ItemList {
                cursor: ElixirListCursor {
                    container: kw,
                    last_child: NO_NODE,
                    kw_node: NO_NODE,
                    kw_last: NO_NODE,
                    kind: kw_list_kind,
                },
            });
            return Ok(());
        }

        self.frames.push(ElixirParseFrame::ExprLoop {
            min_bp: ctx.min_bp,
            do_policy: ctx.do_policy,
            comma_policy: ctx.comma_policy,
        });
        self.frames
            .push(ElixirParseFrame::BinaryFinish { node: bin });
        self.frames.push(ElixirParseFrame::ExprStart {
            min_bp: infix.right_bp,
            do_policy: ctx.do_policy,
            comma_policy: ctx.comma_policy,
        });
        Ok(())
    }

    fn handle_postfix_dot(
        &mut self,
        lhs: u32,
        ctx: ElixirExprCtx,
    ) -> Result<ElixirDotOutcome, ParseError> {
        let (lhs_start, _, lhs_kind) = self.draft_info(lhs)?;
        let dot_tok = self.bump();
        let next = self.cur();

        if next.kind == ElixirLexKind::Alias {
            let alias_tok = self.bump();
            if lhs_kind == ElixirNodeKind::Alias {
                self.set_end(lhs, alias_tok.end)?;
                return Ok(ElixirDotOutcome::Inline(lhs));
            }
            let right = self.alloc_node(
                ElixirNodeKind::Alias,
                alias_tok.start,
                alias_tok.end,
                ElixirOperator::None,
            )?;
            self.set_field(right, ElixirField::Right)?;
            let dot = self.alloc_node(
                ElixirNodeKind::Dot,
                lhs_start,
                alias_tok.end,
                ElixirOperator::Dot,
            )?;
            self.set_field(lhs, ElixirField::Left)?;
            self.link_two_children(dot, lhs, right)?;
            return Ok(ElixirDotOutcome::Inline(dot));
        }

        if is_dot_keyword_ident(next.kind) == ElixirFlag::Yes {
            let id_tok = self.bump();
            let right = self.alloc_node(
                ElixirNodeKind::Identifier,
                id_tok.start,
                id_tok.end,
                ElixirOperator::None,
            )?;
            return Ok(ElixirDotOutcome::Inline(
                self.wrap_dot_call(lhs, lhs_start, right, id_tok.end)?,
            ));
        }

        if is_operator_ident_kind(next.kind) == ElixirFlag::Yes {
            let op_tok = self.bump();
            let right = self.alloc_node(
                ElixirNodeKind::OperatorIdentifier,
                op_tok.start,
                op_tok.end,
                ElixirOperator::None,
            )?;
            return Ok(ElixirDotOutcome::Inline(
                self.wrap_dot_call(lhs, lhs_start, right, op_tok.end)?,
            ));
        }

        let dot_ctx = ElixirDeferredDotCtx {
            lhs,
            lhs_start,
            dot_end: dot_tok.end,
            expr: ctx,
        };
        if next.kind == ElixirLexKind::LBrace {
            self.push_dot_tuple(dot_ctx)?;
            return Ok(ElixirDotOutcome::Deferred);
        }
        if next.kind == ElixirLexKind::LParen {
            self.push_dot_anon_call(dot_ctx)?;
            return Ok(ElixirDotOutcome::Deferred);
        }
        if matches!(
            next.kind,
            ElixirLexKind::StringStart | ElixirLexKind::CharlistStart
        ) {
            self.push_dot_quoted(dot_ctx)?;
            return Ok(ElixirDotOutcome::Deferred);
        }
        Err(self.err_here("expected member name or call after `.`"))
    }

    /// Push frames for a `.{...}` alias tuple suffix.
    fn push_dot_tuple(&mut self, ctx: ElixirDeferredDotCtx) -> Result<(), ParseError> {
        let lbrace = self.bump();
        let dot = self.alloc_node(
            ElixirNodeKind::Dot,
            ctx.lhs_start,
            lbrace.end,
            ElixirOperator::Dot,
        )?;
        self.set_field(ctx.lhs, ElixirField::Left)?;
        self.link_first_child(dot, ctx.lhs)?;
        let tuple = self.alloc_node(
            ElixirNodeKind::Tuple,
            lbrace.start,
            lbrace.end,
            ElixirOperator::None,
        )?;
        self.frames.push(ElixirParseFrame::ExprLoop {
            min_bp: ctx.expr.min_bp,
            do_policy: ctx.expr.do_policy,
            comma_policy: ctx.expr.comma_policy,
        });
        self.frames.push(ElixirParseFrame::DotTupleFinish { dot });
        self.frames.push(ElixirParseFrame::ItemList {
            cursor: ElixirListCursor {
                container: tuple,
                last_child: NO_NODE,
                kw_node: NO_NODE,
                kw_last: NO_NODE,
                kind: ElixirListKind::Tuple,
            },
        });
        Ok(())
    }

    /// Push frames for an anonymous function call `.()` suffix.
    fn push_dot_anon_call(&mut self, ctx: ElixirDeferredDotCtx) -> Result<(), ParseError> {
        let lparen = self.bump();
        let dot = self.alloc_node(
            ElixirNodeKind::Dot,
            ctx.lhs_start,
            ctx.dot_end,
            ElixirOperator::Dot,
        )?;
        self.set_field(ctx.lhs, ElixirField::Left)?;
        self.link_first_child(dot, ctx.lhs)?;
        self.set_field(dot, ElixirField::Target)?;
        let call = self.alloc_node(
            ElixirNodeKind::Call,
            ctx.lhs_start,
            lparen.end,
            ElixirOperator::None,
        )?;
        self.link_first_child(call, dot)?;
        let args = self.alloc_node(
            ElixirNodeKind::Arguments,
            lparen.start,
            lparen.end,
            ElixirOperator::None,
        )?;
        self.frames.push(ElixirParseFrame::ExprLoop {
            min_bp: ctx.expr.min_bp,
            do_policy: ctx.expr.do_policy,
            comma_policy: ctx.expr.comma_policy,
        });
        self.frames.push(ElixirParseFrame::CallArgsFinish { call });
        self.frames.push(ElixirParseFrame::ItemList {
            cursor: ElixirListCursor {
                container: args,
                last_child: NO_NODE,
                kw_node: NO_NODE,
                kw_last: NO_NODE,
                kind: ElixirListKind::ParenArgs,
            },
        });
        Ok(())
    }

    /// Push frames for a quoted remote call `."foo"` or `.'foo'` suffix.
    fn push_dot_quoted(&mut self, ctx: ElixirDeferredDotCtx) -> Result<(), ParseError> {
        let open = self.bump();
        let dot = self.alloc_node(
            ElixirNodeKind::Dot,
            ctx.lhs_start,
            ctx.dot_end,
            ElixirOperator::Dot,
        )?;
        self.set_field(ctx.lhs, ElixirField::Left)?;
        self.link_first_child(dot, ctx.lhs)?;
        self.set_field(dot, ElixirField::Target)?;
        let call = self.alloc_node(
            ElixirNodeKind::Call,
            ctx.lhs_start,
            ctx.dot_end,
            ElixirOperator::None,
        )?;
        self.link_first_child(call, dot)?;
        let (q_node_kind, q_kind) = if open.kind == ElixirLexKind::StringStart {
            (ElixirNodeKind::String, ElixirQuotedLitKind::String)
        } else {
            (ElixirNodeKind::Charlist, ElixirQuotedLitKind::Charlist)
        };
        let qnode = self.alloc_node(q_node_kind, open.start, open.end, ElixirOperator::None)?;
        self.frames.push(ElixirParseFrame::ExprLoop {
            min_bp: ctx.expr.min_bp,
            do_policy: ctx.expr.do_policy,
            comma_policy: ctx.expr.comma_policy,
        });
        self.frames
            .push(ElixirParseFrame::DotQuotedFinish { dot, call });
        self.frames.push(ElixirParseFrame::QuotedLit {
            node: qnode,
            last_child: NO_NODE,
            kind: q_kind,
        });
        Ok(())
    }

    /// Wrap `lhs.right` into `Call { target: Dot { left: lhs, right } }`.
    fn wrap_dot_call(
        &mut self,
        lhs: u32,
        lhs_start: SourceOffset,
        right: u32,
        end: SourceOffset,
    ) -> Result<u32, ParseError> {
        self.set_field(right, ElixirField::Right)?;
        let dot = self.alloc_node(ElixirNodeKind::Dot, lhs_start, end, ElixirOperator::Dot)?;
        self.set_field(lhs, ElixirField::Left)?;
        self.link_two_children(dot, lhs, right)?;
        self.set_field(dot, ElixirField::Target)?;
        let call = self.alloc_node(ElixirNodeKind::Call, lhs_start, end, ElixirOperator::None)?;
        self.link_first_child(call, dot)?;
        Ok(call)
    }

    /// Check whether `lhs` is a `..` range expression (or parenthesized wrapper) in O(1).
    fn is_range_expr(&self, lhs: u32) -> Result<ElixirFlag, ParseError> {
        if (self.draft_slot(lhs)?.meta().call_flags & DRAFT_FLAG_IS_RANGE) != 0_u8 {
            Ok(ElixirFlag::Yes)
        } else {
            Ok(ElixirFlag::No)
        }
    }

    /// Check whether `lhs` can accept parenthesized `(...)` call arguments in O(1).
    fn can_take_paren_args(&self, lhs: u32) -> Result<ElixirFlag, ParseError> {
        let dnode = *self.draft_slot(lhs)?;
        Ok(
            if matches!(
                dnode.kind(),
                ElixirNodeKind::Identifier
                    | ElixirNodeKind::OperatorIdentifier
                    | ElixirNodeKind::Call
            ) {
                ElixirFlag::Yes
            } else {
                ElixirFlag::No
            },
        )
    }

    /// Check whether `lhs` can accept parenless call arguments (`foo a, b` or `Mod.foo a`) in O(1).
    fn can_take_parenless_args(&self, lhs: u32) -> Result<ElixirFlag, ParseError> {
        let dnode = *self.draft_slot(lhs)?;
        if dnode.kind() == ElixirNodeKind::Identifier {
            return Ok(ElixirFlag::Yes);
        }
        if dnode.kind() == ElixirNodeKind::Call
            && (dnode.meta().call_flags & (DRAFT_FLAG_HAS_ARGS | DRAFT_FLAG_HAS_DO)) == 0_u8
        {
            return Ok(ElixirFlag::Yes);
        }
        Ok(ElixirFlag::No)
    }

    /// Ensure `lhs` is wrapped in an `ElixirNodeKind::Call` (reusing `lhs` if already a `Call`).
    fn ensure_call_wrapper(&mut self, lhs: u32) -> Result<u32, ParseError> {
        let (start, end, kind) = self.draft_info(lhs)?;
        if kind == ElixirNodeKind::Call {
            return Ok(lhs);
        }
        self.set_field(lhs, ElixirField::Target)?;
        let call = self.alloc_node(ElixirNodeKind::Call, start, end, ElixirOperator::None)?;
        self.link_first_child(call, lhs)?;
        Ok(call)
    }
}
