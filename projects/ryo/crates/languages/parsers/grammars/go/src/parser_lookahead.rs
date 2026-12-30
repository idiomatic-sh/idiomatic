//! Bounded O(1)-delimiter token lookahead helpers for Go 1.24 expression-vs-type disambiguation.

use crate::parser_frames::GoBracketForm;
use crate::parser_state::GoParserState;
use crate::schema::{GoDraftNodeId, GoTokPos, TokRange};
use crate::syntax::{GoField, GoFlag, GoNodeKind};
use crate::tokens::GoLexKind;
use ryo_parser::{NodeIndex, SiblingLink};

/// Check whether `(...)` starting at `parser.pos` holds a pure Go type followed by `(` (for `(T)(x)`).
pub(crate) fn is_paren_pure_type_conversion(parser: &mut GoParserState<'_, '_>) -> GoFlag {
    let close = parser.find_matching_delim(parser.pos);
    let after = parser.token_kind_at(close.add_one());
    if after != GoLexKind::Lparen {
        return GoFlag::No;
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
) -> GoFlag {
    if parser.tokens.get(func_idx.add_one().0).map(|tok| tok.kind) != Some(GoLexKind::Lparen) {
        return GoFlag::No;
    }
    let close_params = parser.find_matching_delim(func_idx.add_one());
    let next_idx = close_params.add_one();
    let next_kind = parser.token_kind_at(next_idx);
    if next_kind == GoLexKind::Lbrace {
        return GoFlag::Yes;
    }
    if next_kind == GoLexKind::Lparen {
        let close_res = parser.find_matching_delim(next_idx);
        let after = parser.token_kind_at(close_res.add_one());
        return if after == GoLexKind::Lbrace {
            GoFlag::Yes
        } else {
            GoFlag::No
        };
    }
    let mut idx = next_idx;
    while let Some(tok) = parser.tokens.get(idx.0) {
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
            idx = GoTokPos(close.0.max(idx.0)).add_one();
        } else {
            idx = idx.add_one();
        }
    }
    GoFlag::No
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
        if tok.kind == GoLexKind::Lparen {
            let inner_close = parser.find_matching_delim(range.start);
            if inner_close.add_one() != range.end {
                return TokRange {
                    start: range.end,
                    end: range.end,
                };
            }
            range.start = range.start.add_one();
            range.end = inner_close;
        } else if tok.kind == GoLexKind::Mul {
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
    kind: GoLexKind,
    range: TokRange,
) -> GoFlag {
    let body = if kind == GoLexKind::Arrow {
        if parser
            .tokens
            .get(range.start.add_one().0)
            .map(|item| item.kind)
            != Some(GoLexKind::KwChan)
        {
            return GoFlag::No;
        }
        range.start.add_two()
    } else {
        let next = range.start.add_one();
        if parser.tokens.get(next.0).map(|item| item.kind) == Some(GoLexKind::Arrow) {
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
        ) == GoFlag::No
    {
        GoFlag::Yes
    } else {
        GoFlag::No
    }
}

/// Check whether `tokens[range]` is a pure Go type (no trailing composite literal or call).
pub(crate) fn is_pure_type_span(parser: &mut GoParserState<'_, '_>, range: TokRange) -> GoFlag {
    let TokRange { start, end } = peel_paren_and_ptr(parser, range);
    if start.0 >= end.0 {
        return GoFlag::No;
    }
    let Some(tok) = parser.tokens.get(start.0) else {
        return GoFlag::No;
    };
    if matches!(tok.kind, GoLexKind::Arrow | GoLexKind::KwChan) {
        return is_pure_chan_type_span(parser, tok.kind, TokRange { start, end });
    }
    if tok.kind == GoLexKind::Lbrack {
        let close_br = parser.find_matching_delim(start);
        let elem = close_br.add_one();
        return if elem.0 < end.0
            && ends_with_call_or_complit(parser, TokRange { start: elem, end }) == GoFlag::No
        {
            GoFlag::Yes
        } else {
            GoFlag::No
        };
    }
    if tok.kind == GoLexKind::KwMap {
        if parser.tokens.get(start.add_one().0).map(|item| item.kind) != Some(GoLexKind::Lbrack) {
            return GoFlag::No;
        }
        let close_br = parser.find_matching_delim(start.add_one());
        let val = close_br.add_one();
        return if val.0 < end.0
            && ends_with_call_or_complit(parser, TokRange { start: val, end }) == GoFlag::No
        {
            GoFlag::Yes
        } else {
            GoFlag::No
        };
    }
    if matches!(tok.kind, GoLexKind::KwStruct | GoLexKind::KwInterface) {
        if parser.tokens.get(start.add_one().0).map(|item| item.kind) != Some(GoLexKind::Lbrace) {
            return GoFlag::No;
        }
        let close_brace = parser.find_matching_delim(start.add_one());
        return if close_brace.add_one() == end {
            GoFlag::Yes
        } else {
            GoFlag::No
        };
    }
    if tok.kind == GoLexKind::KwFunc {
        return if func_after_idx_has_body(parser, start) == GoFlag::No
            && ends_with_call_or_complit(parser, TokRange { start, end }) == GoFlag::No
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

/// Whether `tokens[range]` ends with a composite literal `{...}` or call/conversion `(...)`.
pub(super) fn ends_with_call_or_complit(
    parser: &mut GoParserState<'_, '_>,
    range: TokRange,
) -> GoFlag {
    let last_idx = GoTokPos(range.end.0.saturating_sub(1_usize));
    let Some(last) = parser.tokens.get(last_idx.0) else {
        return GoFlag::No;
    };
    if last.kind == GoLexKind::Rbrace {
        let opener = parser.find_matching_delim(last_idx);
        if opener.0 < range.start.0 || opener.0 >= last_idx.0 {
            return GoFlag::No;
        }
        let prev_kind = opener
            .0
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
        if opener.0 <= range.start.0 || opener.0 >= last_idx.0 {
            return GoFlag::No;
        }
        let prev_kind = opener
            .0
            .checked_sub(1_usize)
            .and_then(|idx| parser.tokens.get(idx))
            .map(|tok| tok.kind);
        if matches!(prev_kind, Some(GoLexKind::KwFunc)) {
            return GoFlag::No;
        }
        if prev_kind == Some(GoLexKind::Rparen)
            && parser.tokens.get(range.start.0).map(|tok| tok.kind) == Some(GoLexKind::KwFunc)
        {
            let close_params = parser.find_matching_delim(range.start.add_one());
            if close_params.add_one() == opener {
                return GoFlag::No;
            }
        }
        return GoFlag::Yes;
    }
    GoFlag::No
}

/// Check whether `tokens[range]` looks syntactically like a valid single Go type argument.
pub(super) fn looks_like_type_arg(parser: &mut GoParserState<'_, '_>, range: TokRange) -> GoFlag {
    if is_pure_type_span(parser, range) == GoFlag::Yes {
        return GoFlag::Yes;
    }
    let Some(first) = parser.tokens.get(range.start.0) else {
        return GoFlag::No;
    };
    if first.kind == GoLexKind::Mul {
        let mut idx = range.start.add_one();
        while parser.tokens.get(idx.0).map(|tok| tok.kind) == Some(GoLexKind::Mul) {
            idx = idx.add_one();
        }
        if idx.0 >= range.end.0 {
            return GoFlag::No;
        }
        looks_like_simple_type_span(
            parser,
            TokRange {
                start: idx,
                end: range.end,
            },
        )
    } else if first.kind == GoLexKind::Ident {
        looks_like_simple_type_span(parser, range)
    } else {
        GoFlag::No
    }
}

/// Check whether `tokens[range]` is a pure named/qualified/generic type with no expr ops.
pub(super) fn looks_like_simple_type_span(
    parser: &mut GoParserState<'_, '_>,
    range: TokRange,
) -> GoFlag {
    if is_pure_type_span(parser, range) == GoFlag::Yes {
        return GoFlag::Yes;
    }
    if parser.tokens.get(range.start.0).map(|tok| tok.kind) != Some(GoLexKind::Ident) {
        return GoFlag::No;
    }
    let mut idx = range.start.add_one();
    if idx.0 < range.end.0
        && parser.tokens.get(idx.0).map(|tok| tok.kind) == Some(GoLexKind::Period)
    {
        idx = idx.add_one();
        if idx.0 >= range.end.0
            || parser.tokens.get(idx.0).map(|tok| tok.kind) != Some(GoLexKind::Ident)
        {
            return GoFlag::No;
        }
        idx = idx.add_one();
    }
    if idx == range.end {
        return GoFlag::Yes;
    }
    if parser.tokens.get(idx.0).map(|tok| tok.kind) == Some(GoLexKind::Lbrack) {
        let close = parser.find_matching_delim(idx);
        if close.add_one() == range.end {
            return GoFlag::Yes;
        }
    }
    GoFlag::No
}

/// Classify `[...]` in expression postfix position using O(1) paired-delimiter jumps.
pub(crate) fn classify_bracket(
    parser: &mut GoParserState<'_, '_>,
    operand: GoDraftNodeId,
) -> GoBracketForm {
    let close = parser.find_matching_delim(parser.pos);
    let mut has_comma = GoFlag::No;
    let mut idx = parser.pos.add_one();
    while idx.0 < close.0 {
        let Some(tok) = parser.tokens.get(idx.0) else {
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

    if after == GoLexKind::Lbrace
        && parser.xnest.0 >= 0_i32
        && matches!(
            op_kind,
            Some(GoNodeKind::Identifier | GoNodeKind::SelectorExpression)
        )
    {
        return GoBracketForm::TypeArgsForComposite;
    }
    if after == GoLexKind::Lparen {
        if has_comma == GoFlag::Yes || is_pure_type_span(parser, inner_range) == GoFlag::Yes {
            return GoBracketForm::TypeArgsForCall;
        }
        return GoBracketForm::Index;
    }
    if has_comma == GoFlag::Yes || is_pure_type_span(parser, inner_range) == GoFlag::Yes {
        return GoBracketForm::TypeInstantiation;
    }
    GoBracketForm::Index
}

/// Check whether the first argument in `make(...)`/`new(...)` up to `,` or `)` is a Go type.
pub(crate) fn first_arg_is_type(parser: &mut GoParserState<'_, '_>) -> GoFlag {
    let mut idx = parser.pos;
    while let Some(tok) = parser.tokens.get(idx.0) {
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
) -> GoFlag {
    let Ok(node_idx) = NodeIndex::try_from(idx.0) else {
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
