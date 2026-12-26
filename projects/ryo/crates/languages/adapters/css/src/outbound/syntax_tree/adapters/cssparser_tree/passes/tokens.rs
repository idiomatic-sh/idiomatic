//! Lexical token recording, `!important` classification, and O(N + T) owner bucketing.

use super::super::constants::{IMPORTANT_BANG, IMPORTANT_KEYWORD};
use super::super::schemas;
use super::super::types::{
    CssNode, CssSource, CssStorage, OwnedToken, SourcePos, TokenIndex, TokenPieces, TokenRange,
};
use crate::domain::extras::types::Extra;
use crate::domain::fields::types::Role;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token as Lexeme;
use cssparser::{ParseError, Parser};
use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, SyntaxToken, TokenSignificance};
use ryo_language::{ByteSpan, FieldCode, Flag, Offset};

/// Record one lexical token for `owner` and update `token_kinds`.
pub(super) fn push_token(
    storage: &mut CssStorage,
    token_kinds: &mut KindMask,
    owner: CssNode,
    kind: Kind,
    field: FieldCode,
    span: ByteSpan,
    significance: TokenSignificance,
) {
    let bits = syntax_types::kind_bits(kind);
    token_kinds.extend([bits]);
    storage.raw_tokens.push(OwnedToken {
        owner,
        token: SyntaxToken {
            kind: bits,
            field,
            span,
            significance,
        },
    });
}

/// Tokenize one bounded `cssparser::Parser` slice into `owner`'s direct tokens.
pub(super) fn tokenize_range(
    storage: &mut CssStorage,
    token_kinds: &mut KindMask,
    bom: Offset,
    parser: &mut Parser<'_>,
    shift: SourcePos,
    owner: CssNode,
    field: FieldCode,
) {
    loop {
        let local_start = schemas::parser_pos(parser);
        let Ok(token) = parser.next_including_whitespace_and_comments().cloned() else {
            break;
        };
        let local_end = schemas::parser_pos(parser);
        let abs_start = SourcePos(shift.0 + local_start.0);
        let abs_end = SourcePos(shift.0 + local_end.0);
        let kind = schemas::token_kind(&token);
        let sig = schemas::token_significance(&token);
        let tok_field = if sig == TokenSignificance::Trivia
            || matches!(
                kind,
                Kind::Token(
                    Lexeme::Colon
                        | Lexeme::Semicolon
                        | Lexeme::LeftCurly
                        | Lexeme::RightCurly
                        | Lexeme::RightParenthesis
                        | Lexeme::RightSquare
                )
            ) {
            FieldCode::NO_FIELD
        } else {
            field
        };

        match schemas::token_pieces(&token) {
            TokenPieces::TwoDelims => {
                let mid = SourcePos(abs_start.0 + 1);
                push_token(
                    storage,
                    token_kinds,
                    owner,
                    kind,
                    tok_field,
                    ByteSpan {
                        start: schemas::file_offset(bom, abs_start),
                        end: schemas::file_offset(bom, mid),
                    },
                    sig,
                );
                push_token(
                    storage,
                    token_kinds,
                    owner,
                    kind,
                    tok_field,
                    ByteSpan {
                        start: schemas::file_offset(bom, mid),
                        end: schemas::file_offset(bom, abs_end),
                    },
                    sig,
                );
            }
            TokenPieces::Whole => {
                push_token(
                    storage,
                    token_kinds,
                    owner,
                    kind,
                    tok_field,
                    ByteSpan {
                        start: schemas::file_offset(bom, abs_start),
                        end: schemas::file_offset(bom, abs_end),
                    },
                    sig,
                );
            }
        }

        if schemas::is_opening_kind(kind) == Flag::Raised {
            let mut inside_end = abs_end;
            let nested: Result<(), ParseError<()>> = parser.parse_nested_block(|inner| {
                tokenize_range(storage, token_kinds, bom, inner, shift, owner, field);
                inside_end = SourcePos(shift.0 + schemas::parser_pos(inner).0);
                Ok(())
            });
            let after = SourcePos(shift.0 + schemas::parser_pos(parser).0);
            if nested.is_ok() && after > inside_end {
                push_token(
                    storage,
                    token_kinds,
                    owner,
                    schemas::closing_token_kind(kind),
                    FieldCode::NO_FIELD,
                    ByteSpan {
                        start: schemas::file_offset(bom, inside_end),
                        end: schemas::file_offset(bom, after),
                    },
                    TokenSignificance::Significant,
                );
            }
        }
    }
}

/// Tag the trailing `!important` keyword token on a `Declaration` with `Role::Important`.
pub(super) fn mark_declaration_important(
    storage: &mut CssStorage,
    source: CssSource<'_>,
    bom: Offset,
    decl_node: CssNode,
) {
    let mut last_sig_idx = None;
    let mut prev_sig_idx = None;
    for (idx, item) in storage.raw_tokens.iter().enumerate().rev() {
        if item.owner != decl_node {
            if last_sig_idx.is_some() {
                break;
            }
            continue;
        }
        if item.token.significance == TokenSignificance::Trivia {
            continue;
        }
        if last_sig_idx.is_none() {
            last_sig_idx = Some(idx);
        } else {
            prev_sig_idx = Some(idx);
            break;
        }
    }
    let (Some(kw_idx), Some(bang_idx)) = (last_sig_idx, prev_sig_idx) else {
        return;
    };
    let (Some(kw_item), Some(bang_item)) = (
        storage.raw_tokens.get(kw_idx),
        storage.raw_tokens.get(bang_idx),
    ) else {
        return;
    };
    let kw_tok = kw_item.token;
    let bang_tok = bang_item.token;
    let ident_bits = syntax_types::kind_bits(Kind::Token(Lexeme::Ident));
    let delim_bits = syntax_types::kind_bits(Kind::Token(Lexeme::Delim));
    if kw_tok.kind != ident_bits || bang_tok.kind != delim_bits {
        return;
    }
    let shift = usize::try_from(u32::from(bom)).unwrap_or(0);
    let bang_slice = source
        .0
        .get(
            usize::try_from(u32::from(bang_tok.span.start))
                .unwrap_or(0)
                .saturating_sub(shift)
                ..usize::try_from(u32::from(bang_tok.span.end))
                    .unwrap_or(0)
                    .saturating_sub(shift),
        )
        .unwrap_or_default();
    let kw_slice = source
        .0
        .get(
            usize::try_from(u32::from(kw_tok.span.start))
                .unwrap_or(0)
                .saturating_sub(shift)
                ..usize::try_from(u32::from(kw_tok.span.end))
                    .unwrap_or(0)
                    .saturating_sub(shift),
        )
        .unwrap_or_default();
    if bang_slice == IMPORTANT_BANG && kw_slice.eq_ignore_ascii_case(IMPORTANT_KEYWORD) {
        if let Some(slot) = storage.raw_tokens.get_mut(kw_idx) {
            slot.token.field = FieldCode::from(Role::Important);
        }
        if let Some(slot) = storage.raw_tokens.get_mut(bang_idx) {
            slot.token.field = FieldCode::NO_FIELD;
        }
    }
}

/// Group `storage.raw_tokens` into contiguous per-node slices in `storage.tokens` in O(N + T).
pub(super) fn group_tokens_by_owner(storage: &mut CssStorage) {
    let node_count = storage.nodes.len();
    let tok_count = storage.raw_tokens.len();
    if tok_count == 0 || node_count == 0 {
        return;
    }
    storage.token_buckets.clear();
    storage.token_buckets.resize(node_count, TokenIndex(0_u32));
    for item in &storage.raw_tokens {
        if let Some(count) = storage
            .token_buckets
            .get_mut(usize::try_from(item.owner.0).unwrap_or(usize::MAX))
        {
            count.0 = count.0.saturating_add(1);
        }
    }
    let mut cursor = 0_u32;
    for (idx, count_slot) in storage.token_buckets.iter_mut().enumerate() {
        let count = count_slot.0;
        count_slot.0 = cursor;
        let end = cursor.saturating_add(count);
        if let Some(rec) = storage.nodes.get_mut(idx) {
            rec.tokens = TokenRange {
                start: TokenIndex(cursor),
                end: TokenIndex(end),
            };
        }
        cursor = end;
    }
    let placeholder = SyntaxToken {
        kind: syntax_types::kind_bits(Kind::Extra(Extra::Error)),
        field: FieldCode::NO_FIELD,
        span: ByteSpan {
            start: Offset::from(0_u32),
            end: Offset::from(0_u32),
        },
        significance: TokenSignificance::Trivia,
    };
    storage.tokens.resize(tok_count, placeholder);
    for item in &storage.raw_tokens {
        let owner_idx = usize::try_from(item.owner.0).unwrap_or(usize::MAX);
        if let Some(slot) = storage.token_buckets.get_mut(owner_idx) {
            let dest = usize::try_from(slot.0).unwrap_or(usize::MAX);
            if let Some(out) = storage.tokens.get_mut(dest) {
                *out = item.token;
            }
            slot.0 = slot.0.saturating_add(1);
        }
    }
}
