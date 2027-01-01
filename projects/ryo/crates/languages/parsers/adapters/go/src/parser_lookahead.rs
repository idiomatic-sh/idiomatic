//! Bounded O(1)-delimiter token lookahead helpers for Go 1.24 expression-vs-type disambiguation.

use crate::parser_frames::GoBracketForm;
use crate::parser_state::GoParserState;
use crate::schema::{GoDraftNodeId, GoTokPos, TokRange};
use crate::syntax::{Field, LexFlag, NodeKind};
use crate::tokens::LexKind;
use ryo_parser::tree::schema::NodeIndex;
use ryo_parser::tree::types::SiblingLink;

/// Check whether `(...)` starting at `parser.pos` holds a pure Go type followed by `(` (for `(T)(x)`).
pub(crate) fn is_paren_pure_type_conversion(parser: &mut GoParserState<'_, '_>) -> LexFlag {
    let close = parser.find_matching_delim(parser.pos);
    let after = parser.token_kind_at(close.add_one());
    if after != LexKind::Lparen {
        return LexFlag::No;
    }
    is_pure_type_span(
        parser,
        TokRange {
            start: parser.pos.add_one(),
            end: close,
        },
    )
}

/// Check whether `func` token at `func_idx` has a `{` body (`FuncLiteral` vs `FunctionType`).
pub(crate) fn func_after_idx_has_body(
    parser: &mut GoParserState<'_, '_>,
    func_idx: GoTokPos,
) -> LexFlag {
    if parser.tokens.get(func_idx.add_one().0).map(|tok| tok.kind) != Some(LexKind::Lparen) {
        return LexFlag::No;
    }
    let close_params = parser.find_matching_delim(func_idx.add_one());
    let next_idx = close_params.add_one();
    let next_kind = parser.token_kind_at(next_idx);
    if next_kind == LexKind::Lbrace {
        return LexFlag::Yes;
    }
    if next_kind == LexKind::Lparen {
        let close_res = parser.find_matching_delim(next_idx);
        let after = parser.token_kind_at(close_res.add_one());
        return if after == LexKind::Lbrace {
            LexFlag::Yes
        } else {
            LexFlag::No
        };
    }
    let mut idx = next_idx;
    while let Some(tok) = parser.tokens.get(idx.0) {
        #[cfg(test)]
        parser.note_lookahead_step();
        if tok.kind == LexKind::Lbrace {
            return LexFlag::Yes;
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
            return LexFlag::No;
        }
        if matches!(tok.kind, LexKind::Lparen | LexKind::Lbrack) {
            let close = parser.find_matching_delim(idx);
            idx = GoTokPos(close.0.max(idx.0)).add_one();
        } else {
            idx = idx.add_one();
        }
    }
    LexFlag::No
}

/// Peel balanced outer `(...)` and leading `*` tokens from `range`.
pub(super) fn peel_paren_and_ptr(
    parser: &mut GoParserState<'_, '_>,
    mut range: TokRange,
) -> TokRange {
    while range.start.0 < range.end.0 {
        let Some(tok) = parser.tokens.get(range.start.0) else {
            return TokRange {
                start: range.end,
                end: range.end,
            };
        };
        if tok.kind == LexKind::Lparen {
            let inner_close = parser.find_matching_delim(range.start);
            if inner_close.add_one() != range.end {
                return TokRange {
                    start: range.end,
                    end: range.end,
                };
            }
            range.start = range.start.add_one();
            range.end = inner_close;
        } else if tok.kind == LexKind::Mul {
            range.start = range.start.add_one();
        } else {
            break;
        }
    }
    range
}

/// Check whether `tokens[start..end]` starting with `<-` or `chan` is a pure channel type.
pub(super) fn is_pure_chan_type_span(
    parser: &mut GoParserState<'_, '_>,
    kind: LexKind,
    range: TokRange,
) -> LexFlag {
    let body = if kind == LexKind::Arrow {
        if parser
            .tokens
            .get(range.start.add_one().0)
            .map(|item| item.kind)
            != Some(LexKind::KwChan)
        {
            return LexFlag::No;
        }
        range.start.add_two()
    } else {
        let next = range.start.add_one();
        if parser.tokens.get(next.0).map(|item| item.kind) == Some(LexKind::Arrow) {
            next.add_one()
        } else {
            next
        }
    };
    if body.0 < range.end.0
        && ends_with_call_or_complit(
            parser,
            TokRange {
                start: body,
                end: range.end,
            },
        ) == LexFlag::No
    {
        LexFlag::Yes
    } else {
        LexFlag::No
    }
}

/// Check whether `tokens[range]` is a pure Go type (no trailing composite literal or call).
pub(crate) fn is_pure_type_span(parser: &mut GoParserState<'_, '_>, range: TokRange) -> LexFlag {
    let TokRange { start, end } = peel_paren_and_ptr(parser, range);
    if start.0 >= end.0 {
        return LexFlag::No;
    }
    let Some(tok) = parser.tokens.get(start.0) else {
        return LexFlag::No;
    };
    if matches!(tok.kind, LexKind::Arrow | LexKind::KwChan) {
        return is_pure_chan_type_span(parser, tok.kind, TokRange { start, end });
    }
    if tok.kind == LexKind::Lbrack {
        let close_br = parser.find_matching_delim(start);
        let elem = close_br.add_one();
        return if elem.0 < end.0
            && ends_with_call_or_complit(parser, TokRange { start: elem, end }) == LexFlag::No
        {
            LexFlag::Yes
        } else {
            LexFlag::No
        };
    }
    if tok.kind == LexKind::KwMap {
        if parser.tokens.get(start.add_one().0).map(|item| item.kind) != Some(LexKind::Lbrack) {
            return LexFlag::No;
        }
        let close_br = parser.find_matching_delim(start.add_one());
        let val = close_br.add_one();
        return if val.0 < end.0
            && ends_with_call_or_complit(parser, TokRange { start: val, end }) == LexFlag::No
        {
            LexFlag::Yes
        } else {
            LexFlag::No
        };
    }
    if matches!(tok.kind, LexKind::KwStruct | LexKind::KwInterface) {
        if parser.tokens.get(start.add_one().0).map(|item| item.kind) != Some(LexKind::Lbrace) {
            return LexFlag::No;
        }
        let close_brace = parser.find_matching_delim(start.add_one());
        return if close_brace.add_one() == end {
            LexFlag::Yes
        } else {
            LexFlag::No
        };
    }
    if tok.kind == LexKind::KwFunc {
        return if func_after_idx_has_body(parser, start) == LexFlag::No
            && ends_with_call_or_complit(parser, TokRange { start, end }) == LexFlag::No
        {
            LexFlag::Yes
        } else {
            LexFlag::No
        };
    }
    if tok.kind == LexKind::Tilde {
        LexFlag::Yes
    } else {
        LexFlag::No
    }
}

/// Whether `tokens[range]` ends with a composite literal `{...}` or call/conversion `(...)`.
pub(super) fn ends_with_call_or_complit(
    parser: &mut GoParserState<'_, '_>,
    range: TokRange,
) -> LexFlag {
    let last_idx = GoTokPos(range.end.0.saturating_sub(1_usize));
    let Some(last) = parser.tokens.get(last_idx.0) else {
        return LexFlag::No;
    };
    if last.kind == LexKind::Rbrace {
        let opener = parser.find_matching_delim(last_idx);
        if opener.0 < range.start.0 || opener.0 >= last_idx.0 {
            return LexFlag::No;
        }
        let prev_kind = opener
            .0
            .checked_sub(1_usize)
            .and_then(|idx| parser.tokens.get(idx))
            .map(|tok| tok.kind);
        return if matches!(prev_kind, Some(LexKind::KwStruct | LexKind::KwInterface)) {
            LexFlag::No
        } else {
            LexFlag::Yes
        };
    }
    if last.kind == LexKind::Rparen {
        let opener = parser.find_matching_delim(last_idx);
        if opener.0 <= range.start.0 || opener.0 >= last_idx.0 {
            return LexFlag::No;
        }
        let prev_kind = opener
            .0
            .checked_sub(1_usize)
            .and_then(|idx| parser.tokens.get(idx))
            .map(|tok| tok.kind);
        if matches!(prev_kind, Some(LexKind::KwFunc)) {
            return LexFlag::No;
        }
        if prev_kind == Some(LexKind::Rparen)
            && parser.tokens.get(range.start.0).map(|tok| tok.kind) == Some(LexKind::KwFunc)
        {
            let close_params = parser.find_matching_delim(range.start.add_one());
            if close_params.add_one() == opener {
                return LexFlag::No;
            }
        }
        return LexFlag::Yes;
    }
    LexFlag::No
}

/// Check whether `tokens[range]` looks syntactically like a valid single Go type argument.
pub(super) fn looks_like_type_arg(parser: &mut GoParserState<'_, '_>, range: TokRange) -> LexFlag {
    if is_pure_type_span(parser, range) == LexFlag::Yes {
        return LexFlag::Yes;
    }
    let Some(first) = parser.tokens.get(range.start.0) else {
        return LexFlag::No;
    };
    if first.kind == LexKind::Mul {
        let mut idx = range.start.add_one();
        while parser.tokens.get(idx.0).map(|tok| tok.kind) == Some(LexKind::Mul) {
            idx = idx.add_one();
        }
        if idx.0 >= range.end.0 {
            return LexFlag::No;
        }
        looks_like_simple_type_span(
            parser,
            TokRange {
                start: idx,
                end: range.end,
            },
        )
    } else if first.kind == LexKind::Ident {
        looks_like_simple_type_span(parser, range)
    } else {
        LexFlag::No
    }
}

/// Check whether `tokens[range]` is a pure named/qualified/generic type with no expr ops.
pub(super) fn looks_like_simple_type_span(
    parser: &mut GoParserState<'_, '_>,
    range: TokRange,
) -> LexFlag {
    if is_pure_type_span(parser, range) == LexFlag::Yes {
        return LexFlag::Yes;
    }
    if parser.tokens.get(range.start.0).map(|tok| tok.kind) != Some(LexKind::Ident) {
        return LexFlag::No;
    }
    let mut idx = range.start.add_one();
    if idx.0 < range.end.0 && parser.tokens.get(idx.0).map(|tok| tok.kind) == Some(LexKind::Period)
    {
        idx = idx.add_one();
        if idx.0 >= range.end.0
            || parser.tokens.get(idx.0).map(|tok| tok.kind) != Some(LexKind::Ident)
        {
            return LexFlag::No;
        }
        idx = idx.add_one();
    }
    if idx == range.end {
        return LexFlag::Yes;
    }
    if parser.tokens.get(idx.0).map(|tok| tok.kind) == Some(LexKind::Lbrack) {
        let close = parser.find_matching_delim(idx);
        if close.add_one() == range.end {
            return LexFlag::Yes;
        }
    }
    LexFlag::No
}

/// Classify `[...]` in expression postfix position using O(1) paired-delimiter jumps.
pub(crate) fn classify_bracket(
    parser: &mut GoParserState<'_, '_>,
    operand: GoDraftNodeId,
) -> GoBracketForm {
    let close = parser.find_matching_delim(parser.pos);
    let mut has_comma = LexFlag::No;
    let mut idx = parser.pos.add_one();
    while idx.0 < close.0 {
        let Some(tok) = parser.tokens.get(idx.0) else {
            break;
        };
        #[cfg(test)]
        parser.note_lookahead_step();
        if tok.kind == LexKind::Colon {
            return GoBracketForm::Slice;
        }
        if tok.kind == LexKind::Comma {
            has_comma = LexFlag::Yes;
        }
        if matches!(
            tok.kind,
            LexKind::Lparen | LexKind::Lbrack | LexKind::Lbrace
        ) {
            let paired = parser.find_matching_delim(idx);
            idx = GoTokPos(paired.0.max(idx.0)).add_one();
        } else {
            idx = idx.add_one();
        }
    }
    let after = parser.token_kind_at(close.add_one());
    let inner_range = TokRange {
        start: parser.pos.add_one(),
        end: close,
    };
    let op_kind =
        match NodeIndex::try_from(operand.0).and_then(|node_idx| parser.draft.get(node_idx)) {
            Ok(node) => Some(node.kind()),
            Err(_) => None,
        };

    if after == LexKind::Lbrace
        && parser.xnest.0 >= 0_i32
        && matches!(
            op_kind,
            Some(NodeKind::Identifier | NodeKind::SelectorExpression)
        )
    {
        return GoBracketForm::TypeArgsForComposite;
    }
    if after == LexKind::Lparen {
        if has_comma == LexFlag::Yes || is_pure_type_span(parser, inner_range) == LexFlag::Yes {
            return GoBracketForm::TypeArgsForCall;
        }
        return GoBracketForm::Index;
    }
    if has_comma == LexFlag::Yes || is_pure_type_span(parser, inner_range) == LexFlag::Yes {
        return GoBracketForm::TypeInstantiation;
    }
    GoBracketForm::Index
}

/// Check whether the first argument in `make(...)`/`new(...)` up to `,` or `)` is a Go type.
pub(crate) fn first_arg_is_type(parser: &mut GoParserState<'_, '_>) -> LexFlag {
    let mut idx = parser.pos;
    while let Some(tok) = parser.tokens.get(idx.0) {
        #[cfg(test)]
        parser.note_lookahead_step();
        if matches!(tok.kind, LexKind::Eof | LexKind::Comma | LexKind::Rparen) {
            break;
        }
        if matches!(
            tok.kind,
            LexKind::Lparen | LexKind::Lbrack | LexKind::Lbrace
        ) {
            let paired = parser.find_matching_delim(idx);
            idx = GoTokPos(paired.0.max(idx.0)).add_one();
        } else {
            idx = idx.add_one();
        }
    }
    looks_like_type_arg(
        parser,
        TokRange {
            start: parser.pos,
            end: idx,
        },
    )
}

/// Convert an expression-side `Identifier` or `SelectorExpression` in-place to a Go type node.
pub(crate) fn convert_expr_to_type_node(
    parser: &mut GoParserState<'_, '_>,
    idx: GoDraftNodeId,
) -> LexFlag {
    let Ok(node_idx) = NodeIndex::try_from(idx.0) else {
        return LexFlag::No;
    };
    let Ok(&node) = parser.draft.get(node_idx) else {
        return LexFlag::No;
    };
    if node.kind() == NodeKind::Identifier {
        if let Ok(slot) = parser.draft.get_mut(node_idx) {
            slot.set_kind(NodeKind::TypeIdentifier);
        }
        return LexFlag::Yes;
    }
    if node.kind() == NodeKind::SelectorExpression {
        let SiblingLink::Node(lhs_idx) = node.first_child() else {
            return LexFlag::No;
        };
        let Ok(&lhs_node) = parser.draft.get(lhs_idx) else {
            return LexFlag::No;
        };
        if lhs_node.kind() != NodeKind::Identifier {
            return LexFlag::No;
        }
        let SiblingLink::Node(rhs_idx) = lhs_node.next_sibling() else {
            return LexFlag::No;
        };
        if let Ok(slot) = parser.draft.get_mut(node_idx) {
            slot.set_kind(NodeKind::QualifiedType);
        }
        if let Ok(slot) = parser.draft.get_mut(lhs_idx) {
            slot.set_kind(NodeKind::PackageIdentifier);
            slot.set_field(Field::Package);
        }
        if let Ok(slot) = parser.draft.get_mut(rhs_idx) {
            slot.set_kind(NodeKind::TypeIdentifier);
            slot.set_field(Field::Name);
        }
        return LexFlag::Yes;
    }
    if matches!(
        node.kind(),
        NodeKind::MapType
            | NodeKind::SliceType
            | NodeKind::ArrayType
            | NodeKind::ImplicitLengthArrayType
            | NodeKind::StructType
            | NodeKind::TypeIdentifier
            | NodeKind::QualifiedType
            | NodeKind::GenericType
    ) {
        LexFlag::Yes
    } else {
        LexFlag::No
    }
}
