//! Bounded O(1)-delimiter token lookahead helpers for Go 1.24 expression-vs-type disambiguation.

use crate::parser_frames::GoBracketForm;
use crate::parser_state::GoParserState;
use crate::syntax::{GoField, GoFlag, GoNodeKind};
use crate::tokens::GoLexKind;
use ryo_parser::{NodeIndex, SiblingLink};

/// Check whether `(...)` starting at `parser.pos` holds a pure Go type followed by `(` (for `(T)(x)`).
pub(crate) fn is_paren_pure_type_conversion(parser: &GoParserState<'_, '_>) -> GoFlag {
    let close = parser.find_matching_delim(parser.pos);
    let after = parser.token_kind_at(close.saturating_add(1_usize));
    if after != GoLexKind::Lparen {
        return GoFlag::No;
    }
    is_pure_type_span(parser, parser.pos.saturating_add(1_usize), close)
}

/// Check whether `func` token at `func_idx` has a `{` body (`FuncLiteral` vs `FunctionType`).
pub(crate) fn func_after_idx_has_body(parser: &GoParserState<'_, '_>, func_idx: usize) -> GoFlag {
    if parser
        .tokens
        .get(func_idx.saturating_add(1_usize))
        .map(|tok| tok.kind)
        != Some(GoLexKind::Lparen)
    {
        return GoFlag::No;
    }
    let close_params = parser.find_matching_delim(func_idx.saturating_add(1_usize));
    let next_idx = close_params.saturating_add(1_usize);
    let next_kind = parser.token_kind_at(next_idx);
    if next_kind == GoLexKind::Lbrace {
        return GoFlag::Yes;
    }
    if next_kind == GoLexKind::Lparen {
        let close_res = parser.find_matching_delim(next_idx);
        let after = parser.token_kind_at(close_res.saturating_add(1_usize));
        return if after == GoLexKind::Lbrace {
            GoFlag::Yes
        } else {
            GoFlag::No
        };
    }
    let mut idx = next_idx;
    while let Some(tok) = parser.tokens.get(idx) {
        #[cfg(test)]
        parser.note_lookahead_step();
        if tok.kind == GoLexKind::Lbrace {
            return GoFlag::Yes;
        }
        if matches!(
            tok.kind,
            GoLexKind::Rparen
                | GoLexKind::Rbrack
                | GoLexKind::Rbrace
                | GoLexKind::Semi
                | GoLexKind::AsiSemi
                | GoLexKind::Comma
                | GoLexKind::Eof
        ) {
            return GoFlag::No;
        }
        if matches!(tok.kind, GoLexKind::Lparen | GoLexKind::Lbrack) {
            let close = parser.find_matching_delim(idx);
            idx = close.max(idx).saturating_add(1_usize);
        } else {
            idx = idx.saturating_add(1_usize);
        }
    }
    GoFlag::No
}

/// Peel balanced outer `(...)` and leading `*` tokens from `tokens[start..end]`.
fn peel_paren_and_ptr(
    parser: &GoParserState<'_, '_>,
    mut start: usize,
    mut end: usize,
) -> (usize, usize) {
    while start < end {
        let Some(tok) = parser.tokens.get(start) else {
            return (end, end);
        };
        if tok.kind == GoLexKind::Lparen {
            let inner_close = parser.find_matching_delim(start);
            if inner_close.saturating_add(1_usize) != end {
                return (end, end);
            }
            start = start.saturating_add(1_usize);
            end = inner_close;
        } else if tok.kind == GoLexKind::Mul {
            start = start.saturating_add(1_usize);
        } else {
            break;
        }
    }
    (start, end)
}

/// Check whether `tokens[start..end]` is a pure Go type (no trailing composite literal or call).
pub(crate) fn is_pure_type_span(
    parser: &GoParserState<'_, '_>,
    start: usize,
    end: usize,
) -> GoFlag {
    let (start, end) = peel_paren_and_ptr(parser, start, end);
    if start >= end {
        return GoFlag::No;
    }
    let Some(tok) = parser.tokens.get(start) else {
        return GoFlag::No;
    };
    if tok.kind == GoLexKind::Arrow {
        if parser
            .tokens
            .get(start.saturating_add(1_usize))
            .map(|item| item.kind)
            != Some(GoLexKind::KwChan)
        {
            return GoFlag::No;
        }
        let body = start.saturating_add(2_usize);
        return if body < end && ends_with_call_or_complit(parser, body, end) == GoFlag::No {
            GoFlag::Yes
        } else {
            GoFlag::No
        };
    }
    if tok.kind == GoLexKind::KwChan {
        let next = start.saturating_add(1_usize);
        let val_start = if parser.tokens.get(next).map(|item| item.kind) == Some(GoLexKind::Arrow) {
            next.saturating_add(1_usize)
        } else {
            next
        };
        return if val_start < end && ends_with_call_or_complit(parser, val_start, end) == GoFlag::No
        {
            GoFlag::Yes
        } else {
            GoFlag::No
        };
    }
    if tok.kind == GoLexKind::Lbrack {
        let close_br = parser.find_matching_delim(start);
        let elem = close_br.saturating_add(1_usize);
        return if elem < end && ends_with_call_or_complit(parser, elem, end) == GoFlag::No {
            GoFlag::Yes
        } else {
            GoFlag::No
        };
    }
    if tok.kind == GoLexKind::KwMap {
        if parser
            .tokens
            .get(start.saturating_add(1_usize))
            .map(|item| item.kind)
            != Some(GoLexKind::Lbrack)
        {
            return GoFlag::No;
        }
        let close_br = parser.find_matching_delim(start.saturating_add(1_usize));
        let val = close_br.saturating_add(1_usize);
        return if val < end && ends_with_call_or_complit(parser, val, end) == GoFlag::No {
            GoFlag::Yes
        } else {
            GoFlag::No
        };
    }
    if matches!(tok.kind, GoLexKind::KwStruct | GoLexKind::KwInterface) {
        if parser
            .tokens
            .get(start.saturating_add(1_usize))
            .map(|item| item.kind)
            != Some(GoLexKind::Lbrace)
        {
            return GoFlag::No;
        }
        let close_brace = parser.find_matching_delim(start.saturating_add(1_usize));
        return if close_brace.saturating_add(1_usize) == end {
            GoFlag::Yes
        } else {
            GoFlag::No
        };
    }
    if tok.kind == GoLexKind::KwFunc {
        return if func_after_idx_has_body(parser, start) == GoFlag::No
            && ends_with_call_or_complit(parser, start, end) == GoFlag::No
        {
            GoFlag::Yes
        } else {
            GoFlag::No
        };
    }
    if tok.kind == GoLexKind::Tilde {
        GoFlag::Yes
    } else {
        GoFlag::No
    }
}

/// Whether `tokens[start..end]` ends with a composite literal `{...}` or call/conversion `(...)`.
fn ends_with_call_or_complit(parser: &GoParserState<'_, '_>, start: usize, end: usize) -> GoFlag {
    let last_idx = end.saturating_sub(1_usize);
    let Some(last) = parser.tokens.get(last_idx) else {
        return GoFlag::No;
    };
    if last.kind == GoLexKind::Rbrace {
        let opener = parser.find_matching_delim(last_idx);
        if opener < start || opener >= last_idx {
            return GoFlag::No;
        }
        let prev_kind = opener
            .checked_sub(1_usize)
            .and_then(|idx| parser.tokens.get(idx))
            .map(|tok| tok.kind);
        return if matches!(
            prev_kind,
            Some(GoLexKind::KwStruct | GoLexKind::KwInterface)
        ) {
            GoFlag::No
        } else {
            GoFlag::Yes
        };
    }
    if last.kind == GoLexKind::Rparen {
        let opener = parser.find_matching_delim(last_idx);
        if opener <= start || opener >= last_idx {
            return GoFlag::No;
        }
        let prev_kind = opener
            .checked_sub(1_usize)
            .and_then(|idx| parser.tokens.get(idx))
            .map(|tok| tok.kind);
        if matches!(prev_kind, Some(GoLexKind::KwFunc)) {
            return GoFlag::No;
        }
        if prev_kind == Some(GoLexKind::Rparen)
            && parser.tokens.get(start).map(|tok| tok.kind) == Some(GoLexKind::KwFunc)
        {
            let close_params = parser.find_matching_delim(start.saturating_add(1_usize));
            if close_params.saturating_add(1_usize) == opener {
                return GoFlag::No;
            }
        }
        return GoFlag::Yes;
    }
    GoFlag::No
}

/// Check whether `tokens[start..end]` looks syntactically like a valid single Go type argument.
fn looks_like_type_arg(parser: &GoParserState<'_, '_>, start: usize, end: usize) -> GoFlag {
    if is_pure_type_span(parser, start, end) == GoFlag::Yes {
        return GoFlag::Yes;
    }
    let Some(first) = parser.tokens.get(start) else {
        return GoFlag::No;
    };
    if first.kind == GoLexKind::Mul {
        let mut idx = start.saturating_add(1_usize);
        while parser.tokens.get(idx).map(|tok| tok.kind) == Some(GoLexKind::Mul) {
            idx = idx.saturating_add(1_usize);
        }
        if idx >= end {
            return GoFlag::No;
        }
        looks_like_simple_type_span(parser, idx, end)
    } else if first.kind == GoLexKind::Ident {
        looks_like_simple_type_span(parser, start, end)
    } else {
        GoFlag::No
    }
}

/// Check whether `tokens[start..end]` is a pure named/qualified/generic type with no expr ops.
fn looks_like_simple_type_span(parser: &GoParserState<'_, '_>, start: usize, end: usize) -> GoFlag {
    if is_pure_type_span(parser, start, end) == GoFlag::Yes {
        return GoFlag::Yes;
    }
    if parser.tokens.get(start).map(|tok| tok.kind) != Some(GoLexKind::Ident) {
        return GoFlag::No;
    }
    let mut idx = start.saturating_add(1_usize);
    if idx < end && parser.tokens.get(idx).map(|tok| tok.kind) == Some(GoLexKind::Period) {
        idx = idx.saturating_add(1_usize);
        if idx >= end || parser.tokens.get(idx).map(|tok| tok.kind) != Some(GoLexKind::Ident) {
            return GoFlag::No;
        }
        idx = idx.saturating_add(1_usize);
    }
    if idx == end {
        return GoFlag::Yes;
    }
    if parser.tokens.get(idx).map(|tok| tok.kind) == Some(GoLexKind::Lbrack) {
        let close = parser.find_matching_delim(idx);
        if close.saturating_add(1_usize) == end {
            return GoFlag::Yes;
        }
    }
    GoFlag::No
}

/// Classify `[...]` in expression postfix position using O(1) paired-delimiter jumps.
pub(crate) fn classify_bracket(parser: &GoParserState<'_, '_>, operand: u32) -> GoBracketForm {
    let close = parser.find_matching_delim(parser.pos);
    let mut has_comma = GoFlag::No;
    let mut idx = parser.pos.saturating_add(1_usize);
    while idx < close {
        let Some(tok) = parser.tokens.get(idx) else {
            break;
        };
        #[cfg(test)]
        parser.note_lookahead_step();
        if tok.kind == GoLexKind::Colon {
            return GoBracketForm::Slice;
        }
        if tok.kind == GoLexKind::Comma {
            has_comma = GoFlag::Yes;
        }
        if matches!(
            tok.kind,
            GoLexKind::Lparen | GoLexKind::Lbrack | GoLexKind::Lbrace
        ) {
            let paired = parser.find_matching_delim(idx);
            idx = paired.max(idx).saturating_add(1_usize);
        } else {
            idx = idx.saturating_add(1_usize);
        }
    }
    let after = parser.token_kind_at(close.saturating_add(1_usize));
    let inner_start = parser.pos.saturating_add(1_usize);
    let op_kind = match NodeIndex::try_from(operand).and_then(|node_idx| parser.draft.get(node_idx))
    {
        Ok(node) => Some(node.kind()),
        Err(_) => None,
    };

    if after == GoLexKind::Lbrace
        && parser.xnest >= 0_i32
        && matches!(
            op_kind,
            Some(GoNodeKind::Identifier | GoNodeKind::SelectorExpression)
        )
    {
        return GoBracketForm::TypeArgsForComposite;
    }
    if after == GoLexKind::Lparen {
        if has_comma == GoFlag::Yes || is_pure_type_span(parser, inner_start, close) == GoFlag::Yes
        {
            return GoBracketForm::TypeArgsForCall;
        }
        return GoBracketForm::Index;
    }
    if has_comma == GoFlag::Yes || is_pure_type_span(parser, inner_start, close) == GoFlag::Yes {
        return GoBracketForm::TypeInstantiation;
    }
    GoBracketForm::Index
}

/// Check whether the first argument in `make(...)`/`new(...)` up to `,` or `)` is a Go type.
pub(crate) fn first_arg_is_type(parser: &GoParserState<'_, '_>) -> GoFlag {
    let mut idx = parser.pos;
    while let Some(tok) = parser.tokens.get(idx) {
        #[cfg(test)]
        parser.note_lookahead_step();
        if matches!(
            tok.kind,
            GoLexKind::Eof | GoLexKind::Comma | GoLexKind::Rparen
        ) {
            break;
        }
        if matches!(
            tok.kind,
            GoLexKind::Lparen | GoLexKind::Lbrack | GoLexKind::Lbrace
        ) {
            let paired = parser.find_matching_delim(idx);
            idx = paired.max(idx).saturating_add(1_usize);
        } else {
            idx = idx.saturating_add(1_usize);
        }
    }
    looks_like_type_arg(parser, parser.pos, idx)
}

/// Convert an expression-side `Identifier` or `SelectorExpression` in-place to a Go type node.
pub(crate) fn convert_expr_to_type_node(parser: &mut GoParserState<'_, '_>, idx: u32) -> GoFlag {
    let Ok(node_idx) = NodeIndex::try_from(idx) else {
        return GoFlag::No;
    };
    let Ok(&node) = parser.draft.get(node_idx) else {
        return GoFlag::No;
    };
    if node.kind() == GoNodeKind::Identifier {
        if let Ok(slot) = parser.draft.get_mut(node_idx) {
            slot.set_kind(GoNodeKind::TypeIdentifier);
        }
        return GoFlag::Yes;
    }
    if node.kind() == GoNodeKind::SelectorExpression {
        let SiblingLink::Node(lhs_idx) = node.first_child() else {
            return GoFlag::No;
        };
        let Ok(&lhs_node) = parser.draft.get(lhs_idx) else {
            return GoFlag::No;
        };
        if lhs_node.kind() != GoNodeKind::Identifier {
            return GoFlag::No;
        }
        let SiblingLink::Node(rhs_idx) = lhs_node.next_sibling() else {
            return GoFlag::No;
        };
        if let Ok(slot) = parser.draft.get_mut(node_idx) {
            slot.set_kind(GoNodeKind::QualifiedType);
        }
        if let Ok(slot) = parser.draft.get_mut(lhs_idx) {
            slot.set_kind(GoNodeKind::PackageIdentifier);
            slot.set_field(GoField::Package);
        }
        if let Ok(slot) = parser.draft.get_mut(rhs_idx) {
            slot.set_kind(GoNodeKind::TypeIdentifier);
            slot.set_field(GoField::Name);
        }
        return GoFlag::Yes;
    }
    if matches!(
        node.kind(),
        GoNodeKind::MapType
            | GoNodeKind::SliceType
            | GoNodeKind::ArrayType
            | GoNodeKind::ImplicitLengthArrayType
            | GoNodeKind::StructType
            | GoNodeKind::TypeIdentifier
            | GoNodeKind::QualifiedType
            | GoNodeKind::GenericType
    ) {
        GoFlag::Yes
    } else {
        GoFlag::No
    }
}
