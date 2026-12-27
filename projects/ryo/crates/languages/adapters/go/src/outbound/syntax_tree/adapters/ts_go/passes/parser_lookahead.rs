//! Bounded token lookahead helpers for Go 1.24 expression-vs-type disambiguation.

use super::super::schemas;
use super::super::types::{DecodedNodeKind, LexKind};
use super::parser::GoParser;
use super::parser_frames::BracketForm;
use crate::domain::fields::types::Role;
use crate::domain::nodes::types::Node;
use ryo_language::Flag;

/// Check whether `(...)` starting at `parser.pos` holds a pure Go type followed by `(` (for `(T)(x)`).
pub(super) fn is_paren_pure_type_conversion(parser: &GoParser<'_, '_>) -> Flag {
    let close = parser.find_matching_delim(parser.pos);
    let after = parser
        .tokens
        .get(close.saturating_add(1_usize))
        .map_or(LexKind::Eof, |tok| tok.kind);
    if after != LexKind::Lparen {
        return Flag::Lowered;
    }
    is_pure_type_span(parser, parser.pos.saturating_add(1_usize), close)
}

/// Check whether `func` token at `func_idx` has a `{` body (`FuncLiteral` vs `FunctionType`).
pub(super) fn func_after_idx_has_body(parser: &GoParser<'_, '_>, func_idx: usize) -> Flag {
    if parser
        .tokens
        .get(func_idx.saturating_add(1_usize))
        .map(|tok| tok.kind)
        != Some(LexKind::Lparen)
    {
        return Flag::Lowered;
    }
    let close_params = parser.find_matching_delim(func_idx.saturating_add(1_usize));
    let next_idx = close_params.saturating_add(1_usize);
    let next_kind = parser
        .tokens
        .get(next_idx)
        .map_or(LexKind::Eof, |tok| tok.kind);
    if next_kind == LexKind::Lbrace {
        return Flag::Raised;
    }
    if next_kind == LexKind::Lparen {
        let close_res = parser.find_matching_delim(next_idx);
        let after = parser
            .tokens
            .get(close_res.saturating_add(1_usize))
            .map_or(LexKind::Eof, |tok| tok.kind);
        return if after == LexKind::Lbrace {
            Flag::Raised
        } else {
            Flag::Lowered
        };
    }
    let mut idx = next_idx;
    let mut depth = 0_usize;
    while let Some(tok) = parser.tokens.get(idx) {
        if depth == 0_usize {
            if tok.kind == LexKind::Lbrace {
                return Flag::Raised;
            }
            if matches!(
                tok.kind,
                LexKind::Rparen
                    | LexKind::Rbrack
                    | LexKind::Rbrace
                    | LexKind::Semi
                    | LexKind::AsiSemi
                    | LexKind::Comma
                    | LexKind::Eof
            ) {
                return Flag::Lowered;
            }
        }
        if matches!(
            tok.kind,
            LexKind::Lparen | LexKind::Lbrack | LexKind::Lbrace
        ) {
            depth = depth.saturating_add(1_usize);
        } else if matches!(
            tok.kind,
            LexKind::Rparen | LexKind::Rbrack | LexKind::Rbrace
        ) {
            depth = depth.saturating_sub(1_usize);
        } else {
            // Non-delimiter token.
        }
        idx = idx.saturating_add(1_usize);
    }
    Flag::Lowered
}

/// Peel balanced outer `(...)` and leading `*` tokens from `tokens[start..end]`.
fn peel_paren_and_ptr(
    parser: &GoParser<'_, '_>,
    mut start: usize,
    mut end: usize,
) -> (usize, usize) {
    while start < end {
        let Some(tok) = parser.tokens.get(start) else {
            return (end, end);
        };
        if tok.kind == LexKind::Lparen {
            let inner_close = parser.find_matching_delim(start);
            if inner_close.saturating_add(1_usize) != end {
                return (end, end);
            }
            start = start.saturating_add(1_usize);
            end = inner_close;
        } else if tok.kind == LexKind::Mul {
            start = start.saturating_add(1_usize);
        } else {
            break;
        }
    }
    (start, end)
}

/// Check whether `tokens[start..end]` is a pure Go type (no trailing composite literal or call).
pub(super) fn is_pure_type_span(parser: &GoParser<'_, '_>, start: usize, end: usize) -> Flag {
    let (start, end) = peel_paren_and_ptr(parser, start, end);
    if start >= end {
        return Flag::Lowered;
    }
    let Some(tok) = parser.tokens.get(start) else {
        return Flag::Lowered;
    };
    if tok.kind == LexKind::Arrow {
        if parser
            .tokens
            .get(start.saturating_add(1_usize))
            .map(|item| item.kind)
            != Some(LexKind::KwChan)
        {
            return Flag::Lowered;
        }
        let body = start.saturating_add(2_usize);
        return if body < end && ends_with_call_or_complit(parser, body, end) == Flag::Lowered {
            Flag::Raised
        } else {
            Flag::Lowered
        };
    }
    if tok.kind == LexKind::KwChan {
        let next = start.saturating_add(1_usize);
        let val_start = if parser.tokens.get(next).map(|item| item.kind) == Some(LexKind::Arrow) {
            next.saturating_add(1_usize)
        } else {
            next
        };
        return if val_start < end
            && ends_with_call_or_complit(parser, val_start, end) == Flag::Lowered
        {
            Flag::Raised
        } else {
            Flag::Lowered
        };
    }
    if tok.kind == LexKind::Lbrack {
        let close_br = parser.find_matching_delim(start);
        let elem = close_br.saturating_add(1_usize);
        return if elem < end && ends_with_call_or_complit(parser, elem, end) == Flag::Lowered {
            Flag::Raised
        } else {
            Flag::Lowered
        };
    }
    if tok.kind == LexKind::KwMap {
        if parser
            .tokens
            .get(start.saturating_add(1_usize))
            .map(|item| item.kind)
            != Some(LexKind::Lbrack)
        {
            return Flag::Lowered;
        }
        let close_br = parser.find_matching_delim(start.saturating_add(1_usize));
        let val = close_br.saturating_add(1_usize);
        return if val < end && ends_with_call_or_complit(parser, val, end) == Flag::Lowered {
            Flag::Raised
        } else {
            Flag::Lowered
        };
    }
    if matches!(tok.kind, LexKind::KwStruct | LexKind::KwInterface) {
        if parser
            .tokens
            .get(start.saturating_add(1_usize))
            .map(|item| item.kind)
            != Some(LexKind::Lbrace)
        {
            return Flag::Lowered;
        }
        let close_brace = parser.find_matching_delim(start.saturating_add(1_usize));
        return if close_brace.saturating_add(1_usize) == end {
            Flag::Raised
        } else {
            Flag::Lowered
        };
    }
    if tok.kind == LexKind::KwFunc {
        return if func_after_idx_has_body(parser, start) == Flag::Lowered
            && ends_with_call_or_complit(parser, start, end) == Flag::Lowered
        {
            Flag::Raised
        } else {
            Flag::Lowered
        };
    }
    if tok.kind == LexKind::Tilde {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Locate the last top-level occurrence of `target` inside `tokens[start..end]`.
fn find_last_top_level_opener(
    parser: &GoParser<'_, '_>,
    start: usize,
    end: usize,
    target: LexKind,
) -> usize {
    let mut depth = 0_usize;
    let mut opener = start;
    let mut idx = start;
    while idx < end {
        if let Some(tok) = parser.tokens.get(idx) {
            if matches!(
                tok.kind,
                LexKind::Lparen | LexKind::Lbrack | LexKind::Lbrace
            ) {
                if depth == 0_usize && tok.kind == target {
                    opener = idx;
                }
                depth = depth.saturating_add(1_usize);
            } else if matches!(
                tok.kind,
                LexKind::Rparen | LexKind::Rbrack | LexKind::Rbrace
            ) {
                depth = depth.saturating_sub(1_usize);
            } else {
                // Non-delimiter token.
            }
        }
        idx = idx.saturating_add(1_usize);
    }
    opener
}

/// Whether `tokens[start..end]` ends with a composite literal `{...}` or call/conversion `(...)`.
fn ends_with_call_or_complit(parser: &GoParser<'_, '_>, start: usize, end: usize) -> Flag {
    let Some(last) = parser.tokens.get(end.saturating_sub(1_usize)) else {
        return Flag::Lowered;
    };
    if last.kind == LexKind::Rbrace {
        let opener = find_last_top_level_opener(parser, start, end, LexKind::Lbrace);
        let prev_kind = opener
            .checked_sub(1_usize)
            .and_then(|idx| parser.tokens.get(idx))
            .map(|tok| tok.kind);
        return if matches!(prev_kind, Some(LexKind::KwStruct | LexKind::KwInterface)) {
            Flag::Lowered
        } else {
            Flag::Raised
        };
    }
    if last.kind == LexKind::Rparen {
        let opener = find_last_top_level_opener(parser, start, end, LexKind::Lparen);
        if opener == start {
            return Flag::Lowered;
        }
        let prev_kind = opener
            .checked_sub(1_usize)
            .and_then(|idx| parser.tokens.get(idx))
            .map(|tok| tok.kind);
        if matches!(prev_kind, Some(LexKind::KwFunc)) {
            return Flag::Lowered;
        }
        if prev_kind == Some(LexKind::Rparen)
            && parser.tokens.get(start).map(|tok| tok.kind) == Some(LexKind::KwFunc)
        {
            let close_params = parser.find_matching_delim(start.saturating_add(1_usize));
            if close_params.saturating_add(1_usize) == opener {
                return Flag::Lowered;
            }
        }
        return Flag::Raised;
    }
    Flag::Lowered
}

/// Check whether `tokens[start..end]` looks syntactically like a valid single Go type argument.
fn looks_like_type_arg(parser: &GoParser<'_, '_>, start: usize, end: usize) -> Flag {
    if is_pure_type_span(parser, start, end) == Flag::Raised {
        return Flag::Raised;
    }
    let Some(first) = parser.tokens.get(start) else {
        return Flag::Lowered;
    };
    if first.kind == LexKind::Mul {
        let mut idx = start.saturating_add(1_usize);
        while parser.tokens.get(idx).map(|tok| tok.kind) == Some(LexKind::Mul) {
            idx = idx.saturating_add(1_usize);
        }
        if idx >= end {
            return Flag::Lowered;
        }
        looks_like_simple_type_span(parser, idx, end)
    } else if first.kind == LexKind::Ident {
        looks_like_simple_type_span(parser, start, end)
    } else {
        Flag::Lowered
    }
}

/// Check whether `tokens[start..end]` is a pure named/qualified/generic type with no expr ops.
fn looks_like_simple_type_span(parser: &GoParser<'_, '_>, start: usize, end: usize) -> Flag {
    if is_pure_type_span(parser, start, end) == Flag::Raised {
        return Flag::Raised;
    }
    if parser.tokens.get(start).map(|tok| tok.kind) != Some(LexKind::Ident) {
        return Flag::Lowered;
    }
    let mut idx = start.saturating_add(1_usize);
    if idx < end && parser.tokens.get(idx).map(|tok| tok.kind) == Some(LexKind::Period) {
        idx = idx.saturating_add(1_usize);
        if idx >= end || parser.tokens.get(idx).map(|tok| tok.kind) != Some(LexKind::Ident) {
            return Flag::Lowered;
        }
        idx = idx.saturating_add(1_usize);
    }
    if idx == end {
        return Flag::Raised;
    }
    if parser.tokens.get(idx).map(|tok| tok.kind) == Some(LexKind::Lbrack) {
        let close = parser.find_matching_delim(idx);
        if close.saturating_add(1_usize) == end {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Classify `[...]` in expression postfix position without backtracking.
pub(super) fn classify_bracket(parser: &GoParser<'_, '_>, operand: u32) -> BracketForm {
    let close = parser.find_matching_delim(parser.pos);
    let mut depth = 0_usize;
    let mut has_comma = Flag::Lowered;
    let mut has_pipe = Flag::Lowered;
    let mut idx = parser.pos.saturating_add(1_usize);
    while idx < close {
        let Some(tok) = parser.tokens.get(idx) else {
            break;
        };
        if depth == 0_usize {
            if tok.kind == LexKind::Colon {
                return BracketForm::Slice;
            }
            if tok.kind == LexKind::Comma {
                has_comma = Flag::Raised;
            } else if tok.kind == LexKind::Or {
                has_pipe = Flag::Raised;
            } else {
                // Other top-level token.
            }
        }
        if matches!(
            tok.kind,
            LexKind::Lparen | LexKind::Lbrack | LexKind::Lbrace
        ) {
            depth = depth.saturating_add(1_usize);
        } else if matches!(
            tok.kind,
            LexKind::Rparen | LexKind::Rbrack | LexKind::Rbrace
        ) {
            depth = depth.saturating_sub(1_usize);
        } else {
            // Non-delimiter token.
        }
        idx = idx.saturating_add(1_usize);
    }
    let after = parser
        .tokens
        .get(close.saturating_add(1_usize))
        .map_or(LexKind::Eof, |tok| tok.kind);
    let inner_start = parser.pos.saturating_add(1_usize);
    let op_kind = parser
        .draft
        .get(schemas::u32_to_usize(operand))
        .map_or(DecodedNodeKind::Unknown, |node| {
            schemas::decode_node(node.kind_raw)
        });

    if after == LexKind::Lbrace
        && parser.xnest >= 0_i32
        && matches!(
            op_kind,
            DecodedNodeKind::Known(Node::Identifier | Node::SelectorExpression)
        )
    {
        return BracketForm::TypeArgsForComposite;
    }
    if after == LexKind::Lparen {
        if has_comma == Flag::Raised
            || has_pipe == Flag::Raised
            || looks_like_type_arg(parser, inner_start, close) == Flag::Raised
        {
            return BracketForm::TypeArgsForCall;
        }
        return BracketForm::Index;
    }
    if has_comma == Flag::Raised || is_pure_type_span(parser, inner_start, close) == Flag::Raised {
        return BracketForm::TypeInstantiation;
    }
    BracketForm::Index
}

/// Check whether the first argument in `make(...)`/`new(...)` up to `,` or `)` is a Go type.
pub(super) fn first_arg_is_type(parser: &GoParser<'_, '_>) -> Flag {
    let mut depth = 0_usize;
    let mut idx = parser.pos;
    while let Some(tok) = parser.tokens.get(idx) {
        if tok.kind == LexKind::Eof {
            break;
        }
        if depth == 0_usize && matches!(tok.kind, LexKind::Comma | LexKind::Rparen) {
            break;
        }
        if matches!(
            tok.kind,
            LexKind::Lparen | LexKind::Lbrack | LexKind::Lbrace
        ) {
            depth = depth.saturating_add(1_usize);
        } else if matches!(
            tok.kind,
            LexKind::Rparen | LexKind::Rbrack | LexKind::Rbrace
        ) {
            depth = depth.saturating_sub(1_usize);
        } else {
            // Non-delimiter token.
        }
        idx = idx.saturating_add(1_usize);
    }
    looks_like_type_arg(parser, parser.pos, idx)
}

/// Convert an expression-side `Identifier` or `SelectorExpression` in-place to a Go type node.
pub(super) fn convert_expr_to_type_node(parser: &mut GoParser<'_, '_>, idx: u32) -> Flag {
    let Some(&node) = parser.draft.get(schemas::u32_to_usize(idx)) else {
        return Flag::Lowered;
    };
    match schemas::decode_node(node.kind_raw) {
        DecodedNodeKind::Known(Node::Identifier) => {
            if let Some(slot) = parser.draft.get_mut(schemas::u32_to_usize(idx)) {
                slot.kind_raw = schemas::encode_node(Node::TypeIdentifier);
            }
            Flag::Raised
        }
        DecodedNodeKind::Known(Node::SelectorExpression) => {
            let lhs = node.first_child;
            let Some(&lhs_node) = parser.draft.get(schemas::u32_to_usize(lhs)) else {
                return Flag::Lowered;
            };
            if schemas::decode_node(lhs_node.kind_raw) != DecodedNodeKind::Known(Node::Identifier) {
                return Flag::Lowered;
            }
            let rhs = lhs_node.next_sibling;
            if let Some(slot) = parser.draft.get_mut(schemas::u32_to_usize(idx)) {
                slot.kind_raw = schemas::encode_node(Node::QualifiedType);
            }
            if let Some(slot) = parser.draft.get_mut(schemas::u32_to_usize(lhs)) {
                slot.kind_raw = schemas::encode_node(Node::PackageIdentifier);
                slot.field_raw = schemas::encode_role(Role::Package);
            }
            if let Some(slot) = parser.draft.get_mut(schemas::u32_to_usize(rhs)) {
                slot.kind_raw = schemas::encode_node(Node::TypeIdentifier);
                slot.field_raw = schemas::encode_role(Role::Name);
            }
            Flag::Raised
        }
        DecodedNodeKind::Known(
            Node::MapType
            | Node::SliceType
            | Node::ArrayType
            | Node::ImplicitLengthArrayType
            | Node::StructType
            | Node::TypeIdentifier
            | Node::QualifiedType
            | Node::GenericType,
        ) => Flag::Raised,
        DecodedNodeKind::Known(_) | DecodedNodeKind::Unknown => Flag::Lowered,
    }
}
