//! Expression key and purity extraction directly over borrowed Rowan green nodes.

use super::super::constants::{F32_SUFFIX, F64_SUFFIX, I32_SUFFIX, U32_SUFFIX};
use super::super::schemas;
use super::super::types::{FactMiss, GreenView, NumberValue, NumericSuffix, ShapeBuffer};
use super::literals;
use crate::domain::syntax::types::LexemeText;
use ra_ap_syntax::ast::Expr;
use ra_ap_syntax::{AstNode as _, NodeOrToken, SyntaxKind};
use ryo_language::walk::concepts::syntax_stream::schema::{ExpressionKey, LiteralKey, SyntaxValue};
use ryo_language::{Count, Flag};

/// Active ancestor expression frame recorded while serializing `ExpressionKey`.
struct KeyFrame {
    /// Syntax kind of the entered node.
    kind: SyntaxKind,
    /// First literal index collected inside this frame.
    first_literal: Count,
    /// Non-literal operand count at frame entry.
    other_operands: Count,
}

/// Optional literal index pending `as i32`/`u32` cast normalization.
#[derive(Clone, Copy)]
enum CastOperand {
    /// No cast operand is pending normalization.
    Absent,
    /// Index of the literal preceding `as`.
    At(Count),
}

/// Step on the explicit work stack used by `expression_key`.
enum KeyStep<'ast> {
    /// Enter a Rowan green node.
    Enter(GreenView<'ast>),
    /// Leave the active Rowan green node.
    Exit,
    /// Visit one lexical token directly.
    Token(SyntaxKind, LexemeText<'ast>),
}

/// Mutable state carried while building an `ExpressionKey`.
struct KeyState {
    /// Serialized structural key.
    key: ShapeBuffer,
    /// Collected numeric literals in visit order.
    literals: Vec<LiteralKey>,
    /// Nesting depth inside macro `TOKEN_TREE`s.
    macro_depth: Count,
    /// Active ancestor expression frames.
    frames: Vec<KeyFrame>,
    /// Literal index pending `as i32`/`u32` cast normalization.
    cast_operand: CastOperand,
    /// Count of non-literal/non-arithmetic operands seen so far.
    other_operands: Count,
}

/// Evaluate `ExpressionPure` directly on `GreenView` without constructing a `SyntaxNode`.
pub(in super::super) fn expression_pure(root: GreenView<'_>) -> Result<SyntaxValue, FactMiss> {
    if !Expr::can_cast(schemas::raw_kind(root.0.kind().0))
        || schemas::has_syntax_error(root) == Flag::Raised
    {
        return Err(FactMiss::Syntax);
    }
    let mut stack = vec![root];
    while let Some(green) = stack.pop() {
        let kind = schemas::raw_kind(green.0.kind().0);
        if matches!(
            kind,
            SyntaxKind::CALL_EXPR
                | SyntaxKind::METHOD_CALL_EXPR
                | SyntaxKind::MACRO_EXPR
                | SyntaxKind::MACRO_CALL
                | SyntaxKind::CLOSURE_EXPR
                | SyntaxKind::TRY_EXPR
                | SyntaxKind::AWAIT_EXPR
                | SyntaxKind::RETURN_EXPR
                | SyntaxKind::BREAK_EXPR
                | SyntaxKind::CONTINUE_EXPR
                | SyntaxKind::BLOCK_EXPR
                | SyntaxKind::IF_EXPR
                | SyntaxKind::MATCH_EXPR
                | SyntaxKind::LOOP_EXPR
                | SyntaxKind::WHILE_EXPR
                | SyntaxKind::FOR_EXPR
                | SyntaxKind::YIELD_EXPR
                | SyntaxKind::YEET_EXPR
                | SyntaxKind::BECOME_EXPR
                | SyntaxKind::LET_EXPR
                | SyntaxKind::FORMAT_ARGS_EXPR
                | SyntaxKind::ASM_EXPR
                | SyntaxKind::UNDERSCORE_EXPR
        ) {
            return Ok(SyntaxValue::Number(0_i64.into()));
        }
        for child in green.0.children() {
            match child {
                NodeOrToken::Node(node) => stack.push(GreenView(node)),
                NodeOrToken::Token(tok)
                    if kind == SyntaxKind::BIN_EXPR
                        && matches!(
                            schemas::raw_kind(tok.kind().0),
                            SyntaxKind::EQ
                                | SyntaxKind::PLUSEQ
                                | SyntaxKind::MINUSEQ
                                | SyntaxKind::STAREQ
                                | SyntaxKind::SLASHEQ
                                | SyntaxKind::PERCENTEQ
                                | SyntaxKind::SHLEQ
                                | SyntaxKind::SHREQ
                                | SyntaxKind::CARETEQ
                                | SyntaxKind::PIPEEQ
                                | SyntaxKind::AMPEQ
                        ) =>
                {
                    return Ok(SyntaxValue::Number(0_i64.into()));
                }
                NodeOrToken::Token(_) => {}
            }
        }
    }
    Ok(SyntaxValue::Number(1_i64.into()))
}

/// Serialize `ExpressionKey` directly from `GreenView` without re-lexing or re-parsing.
pub(in super::super) fn expression_key(root: GreenView<'_>) -> Result<SyntaxValue, FactMiss> {
    if !Expr::can_cast(schemas::raw_kind(root.0.kind().0))
        || schemas::has_syntax_error(root) == Flag::Raised
    {
        return Err(FactMiss::Syntax);
    }

    let mut state = KeyState {
        key: ShapeBuffer(String::with_capacity(usize::from(root.0.text_len()))),
        literals: Vec::new(),
        macro_depth: Count::from(0_usize),
        frames: Vec::new(),
        cast_operand: CastOperand::Absent,
        other_operands: Count::from(0_usize),
    };
    let mut work = vec![KeyStep::Enter(root)];

    while let Some(step) = work.pop() {
        match step {
            KeyStep::Enter(green) => {
                let kind = schemas::raw_kind(green.0.kind().0);
                state.macro_depth = Count::from(
                    usize::from(state.macro_depth) + usize::from(kind == SyntaxKind::TOKEN_TREE),
                );
                if !matches!(
                    kind,
                    SyntaxKind::LITERAL
                        | SyntaxKind::PAREN_EXPR
                        | SyntaxKind::PREFIX_EXPR
                        | SyntaxKind::BIN_EXPR
                ) {
                    state.other_operands = Count::from(usize::from(state.other_operands) + 1);
                }
                state.frames.push(KeyFrame {
                    kind,
                    first_literal: Count::from(state.literals.len()),
                    other_operands: state.other_operands,
                });
                if kind != SyntaxKind::PAREN_EXPR {
                    state.key.0.push('(');
                }
                work.push(KeyStep::Exit);
                let start = work.len();
                for child in green.0.children() {
                    match child {
                        NodeOrToken::Node(node) => work.push(KeyStep::Enter(GreenView(node))),
                        NodeOrToken::Token(tok) => {
                            work.push(KeyStep::Token(
                                schemas::raw_kind(tok.kind().0),
                                LexemeText(tok.text()),
                            ));
                        }
                    }
                }
                if let Some(added) = work.get_mut(start..) {
                    added.reverse();
                }
            }
            KeyStep::Exit => {
                let frame = state.frames.pop().ok_or(FactMiss::Syntax)?;
                if matches!(frame.kind, SyntaxKind::LITERAL | SyntaxKind::BIN_EXPR)
                    && frame.other_operands == state.other_operands
                    && matches!(
                        state
                            .frames
                            .iter()
                            .rev()
                            .map(|ancestor| ancestor.kind)
                            .find(|ancestor| !matches!(
                                ancestor,
                                SyntaxKind::PAREN_EXPR | SyntaxKind::PREFIX_EXPR
                            )),
                        Some(
                            SyntaxKind::CAST_EXPR
                                | SyntaxKind::ARG_LIST
                                | SyntaxKind::METHOD_CALL_EXPR
                        )
                    )
                    && let Some(numbers) =
                        state.literals.get_mut(usize::from(frame.first_literal)..)
                {
                    resolve_numbers(numbers);
                }
                state.macro_depth = Count::from(
                    usize::from(state.macro_depth)
                        - usize::from(frame.kind == SyntaxKind::TOKEN_TREE),
                );
                if frame.kind != SyntaxKind::PAREN_EXPR {
                    state.key.0.push(')');
                }
            }
            KeyStep::Token(kind, text) => emit_key_token(kind, text, &mut state)?,
        }
    }
    if !state.frames.is_empty() {
        return Err(FactMiss::Syntax);
    }
    Ok(SyntaxValue::Expression(ExpressionKey {
        shape: state.key.0.into_boxed_str(),
        literals: state.literals.into_boxed_slice(),
    }))
}

/// Append one token to `state` and update numeric literal / cast state.
fn emit_key_token(
    kind: SyntaxKind,
    text: LexemeText<'_>,
    state: &mut KeyState,
) -> Result<(), FactMiss> {
    if kind.is_trivia()
        || (matches!(kind, SyntaxKind::L_PAREN | SyntaxKind::R_PAREN)
            && state
                .frames
                .last()
                .is_some_and(|frame| frame.kind == SyntaxKind::PAREN_EXPR))
    {
        return Ok(());
    }
    if matches!(kind, SyntaxKind::INT_NUMBER | SyntaxKind::FLOAT_NUMBER)
        && usize::from(state.macro_depth) == 0
    {
        state.literals.push(numeric_key(text, &mut state.key)?);
    } else {
        let pending = state.cast_operand;
        state.cast_operand = CastOperand::Absent;
        if let CastOperand::At(first) = pending
            && kind == SyntaxKind::IDENT
            && matches!(text.0, I32_SUFFIX | U32_SUFFIX)
            && let Some([LiteralKey::Integer(name)]) = state.literals.get_mut(usize::from(first)..)
            && name.as_ref() == U32_SUFFIX
        {
            *name = Box::from(I32_SUFFIX);
        }
        if kind == SyntaxKind::AS_KW
            && let Some(frame) = state.frames.last()
            && frame.kind == SyntaxKind::CAST_EXPR
            && frame.other_operands == state.other_operands
        {
            state.cast_operand = CastOperand::At(frame.first_literal);
        }
        state.key.0.push_str(text.0);
    }
    state.key.0.push('\0');
    Ok(())
}

/// Resolve numeric literal precisions inside a closed operand.
fn resolve_numbers(numbers: &mut [LiteralKey]) {
    let single = numbers
        .iter()
        .any(|number| matches!(number, LiteralKey::Single(_)));
    let integer = numbers
        .iter()
        .find_map(|number| match number {
            LiteralKey::Integer(name) => (!name.is_empty()).then_some(name.as_ref()),
            LiteralKey::Single(_) | LiteralKey::Double(_) | LiteralKey::Inferred(..) => None,
        })
        .map(Box::<str>::from);
    for number in numbers {
        match number {
            LiteralKey::Inferred(wide, narrow) => {
                *number = if single {
                    LiteralKey::Single(*narrow)
                } else {
                    LiteralKey::Double(*wide)
                };
            }
            LiteralKey::Integer(name) if name.is_empty() => {
                *name = Box::from(integer.as_deref().unwrap_or(I32_SUFFIX));
            }
            LiteralKey::Integer(_) | LiteralKey::Single(_) | LiteralKey::Double(_) => {}
        }
    }
}

/// Decode one numeric literal token into its expression-key representation.
fn numeric_key(text: LexemeText<'_>, key: &mut ShapeBuffer) -> Result<LiteralKey, FactMiss> {
    let number = literals::decode_number(text)?;
    match number.value {
        NumberValue::Integer(value) => {
            key.0.push_str(&value.0.to_string());
            let suffix = match number.suffix {
                NumericSuffix::Absent => Box::default(),
                NumericSuffix::Present(name) => Box::from(<&str>::from(name)),
            };
            Ok(LiteralKey::Integer(suffix))
        }
        NumberValue::Float(bits) => {
            key.0.push('#');
            match number.suffix {
                NumericSuffix::Present(name) if <&str>::from(name) == F32_SUFFIX => {
                    Ok(LiteralKey::Single(bits.into()))
                }
                NumericSuffix::Present(name) if <&str>::from(name) == F64_SUFFIX => {
                    Ok(LiteralKey::Double(bits.into()))
                }
                NumericSuffix::Absent => Ok(LiteralKey::Inferred(
                    bits.into(),
                    literals::parse_float(text, LexemeText(F32_SUFFIX))?.into(),
                )),
                NumericSuffix::Present(_) => Err(FactMiss::Syntax),
            }
        }
    }
}
