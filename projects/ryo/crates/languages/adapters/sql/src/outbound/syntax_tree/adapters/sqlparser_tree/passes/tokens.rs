//! O(N log(L/N) + L) direct lexical token bucketing and O(L)/O(log L + k) lexeme views.

use super::super::schemas;
use super::super::types::{
    LazySqlDirectTokens, NodeLink, SqlLexeme, SqlNodeRecord, TokenIndex, TokenRange,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    SyntaxToken, TokenSelection, TokenSignificance,
};
use ryo_language::{ByteSpan, FieldCode, Flag};

/// Direct token bucketing cursor over `(nodes, lexemes)`.
struct TokenBucketer<'a> {
    /// Sorted lexical tokens across the source file.
    lexemes: &'a [SqlLexeme],
    /// Contiguous direct tokens accumulated across all nodes.
    direct_tokens: Vec<SyntaxToken>,
}

impl TokenBucketer<'_> {
    /// Scan lexemes inside `owner_span` starting at `first_idx`, skipping tokens covered by `child_spans`.
    fn emit_direct_tokens(
        &mut self,
        owner_span: ByteSpan,
        first_idx: usize,
        child_spans: &[(u32, ByteSpan)],
    ) {
        let mut lex_idx = first_idx;
        let mut child_idx = 0_usize;
        while let Some(&lex) = self.lexemes.get(lex_idx) {
            if lex.span.start >= owner_span.end {
                break;
            }
            if lex.span.start < owner_span.start || lex.span.end > owner_span.end {
                lex_idx = lex_idx.saturating_add(1_usize);
                continue;
            }
            if child_spans
                .get(child_idx)
                .is_some_and(|&(_, child)| child.end <= lex.span.start)
            {
                child_idx = child_idx.saturating_add(1_usize);
                continue;
            }
            if let Some(rest) = child_spans.get(child_idx..) {
                let covering_prefix =
                    rest.partition_point(|&(_, child)| child.start <= lex.span.start);
                if let Some(&(_, furthest)) = covering_prefix
                    .checked_sub(1_usize)
                    .and_then(|idx| rest.get(idx))
                    && lex.span.end <= furthest.end
                {
                    let skip = match self.lexemes.get(lex_idx..) {
                        Some(tail) => tail.partition_point(|item| item.span.end <= furthest.end),
                        None => 0_usize,
                    };
                    lex_idx = lex_idx.saturating_add(skip.max(1_usize));
                    continue;
                }
            }
            self.direct_tokens.push(SyntaxToken {
                kind: lex.kind,
                field: FieldCode::NO_FIELD,
                span: lex.span,
                significance: lex.significance,
            });
            lex_idx = lex_idx.saturating_add(1_usize);
        }
    }
}

/// Lazily group direct lexical tokens contiguously per `SqlNode` from `(nodes, lexemes)`.
pub(in super::super) fn bucket_direct_tokens(
    nodes: &[SqlNodeRecord],
    lexemes: &[SqlLexeme],
) -> LazySqlDirectTokens {
    let mut all_child_spans: Vec<(u32, ByteSpan)> = Vec::with_capacity(nodes.len());
    for rec in nodes {
        if rec.span.end > rec.span.start
            && let NodeLink::Node(parent_id) = rec.parent
        {
            all_child_spans.push((parent_id.0, rec.span));
        }
    }
    all_child_spans.sort_unstable_by(|left, right| {
        left.0
            .cmp(&right.0)
            .then_with(|| left.1.start.cmp(&right.1.start))
            .then_with(|| right.1.end.cmp(&left.1.end))
    });
    let mut write = 0_usize;
    let mut prev_owner = u32::MAX;
    let mut max_end = ryo_language::Offset::from(0_u32);
    for read in 0..all_child_spans.len() {
        let Some(&(owner, span)) = all_child_spans.get(read) else {
            break;
        };
        if owner != prev_owner || span.end > max_end {
            prev_owner = owner;
            max_end = span.end;
            if let Some(dst) = all_child_spans.get_mut(write) {
                *dst = (owner, span);
            }
            write = write.saturating_add(1_usize);
        }
    }
    all_child_spans.truncate(write);

    let mut bucketer = TokenBucketer {
        lexemes,
        direct_tokens: Vec::with_capacity(lexemes.len()),
    };
    let mut ranges = Vec::with_capacity(nodes.len());
    let mut lex_hint = 0_usize;
    let mut span_cursor = 0_usize;
    for (owner_idx, rec) in nodes.iter().enumerate() {
        let owner_u32 = schemas::checked_u32(owner_idx);
        let rest_spans = match all_child_spans.get(span_cursor..) {
            Some(tail) => tail,
            None => &[],
        };
        let span_end = span_cursor
            .saturating_add(rest_spans.partition_point(|&(owner, _)| owner <= owner_u32));
        let owner_children = match all_child_spans.get(span_cursor..span_end) {
            Some(slice) => slice,
            None => &[],
        };
        span_cursor = span_end;

        let tok_start = schemas::checked_u32(bucketer.direct_tokens.len());
        let owner_span = rec.span;
        if owner_span.end > owner_span.start {
            let first_idx = find_first_lexeme(bucketer.lexemes, lex_hint, owner_span.start);
            bucketer.emit_direct_tokens(owner_span, first_idx, owner_children);
            lex_hint = first_idx;
        }
        let tok_end = schemas::checked_u32(bucketer.direct_tokens.len());
        ranges.push(TokenRange {
            start: TokenIndex(tok_start),
            end: TokenIndex(tok_end),
        });
    }
    LazySqlDirectTokens {
        tokens: bucketer.direct_tokens.into_boxed_slice(),
        ranges: ranges.into_boxed_slice(),
    }
}

/// Filter a pre-bucketed direct token slice into `out` according to `selection`.
pub(in super::super) fn filter_slice(
    slice: &[SyntaxToken],
    selection: TokenSelection,
    out: &mut Vec<SyntaxToken>,
) {
    match selection {
        TokenSelection::All => out.extend_from_slice(slice),
        TokenSelection::SignificantOnly => {
            for &tok in slice {
                if tok.significance == TokenSignificance::Significant {
                    out.push(tok);
                }
            }
        }
        TokenSelection::Only(mask) => {
            for &tok in slice {
                if mask[tok.kind] == Flag::Raised {
                    out.push(tok);
                }
            }
        }
    }
}

/// Append all file lexemes matching `selection` in O(L) directly from the flat lexeme table.
pub(in super::super) fn push_lexemes(
    lexemes: &[SqlLexeme],
    selection: TokenSelection,
    out: &mut Vec<SyntaxToken>,
) {
    for &lex in lexemes {
        if matches_selection(lex, selection) == Flag::Raised {
            out.push(SyntaxToken {
                kind: lex.kind,
                field: FieldCode::NO_FIELD,
                span: lex.span,
                significance: lex.significance,
            });
        }
    }
}

/// Append all lexemes contained within `span` matching `selection` in O(log L + k).
pub(in super::super) fn push_span_lexemes(
    lexemes: &[SqlLexeme],
    span: ByteSpan,
    selection: TokenSelection,
    out: &mut Vec<SyntaxToken>,
) {
    if span.end <= span.start {
        return;
    }
    let first_idx = lexemes.partition_point(|lex| lex.span.end <= span.start);
    let Some(tail) = lexemes.get(first_idx..) else {
        return;
    };
    for &lex in tail {
        if lex.span.start >= span.end {
            break;
        }
        if lex.span.start < span.start || lex.span.end > span.end {
            continue;
        }
        if matches_selection(lex, selection) == Flag::Raised {
            out.push(SyntaxToken {
                kind: lex.kind,
                field: FieldCode::NO_FIELD,
                span: lex.span,
                significance: lex.significance,
            });
        }
    }
}

/// Test whether `lex` satisfies `selection`.
#[inline]
fn matches_selection(lex: SqlLexeme, selection: TokenSelection) -> Flag {
    match selection {
        TokenSelection::All => Flag::Raised,
        TokenSelection::SignificantOnly => {
            if lex.significance == TokenSignificance::Significant {
                Flag::Raised
            } else {
                Flag::Lowered
            }
        }
        TokenSelection::Only(mask) => mask[lex.kind],
    }
}

/// Locate the first lexeme with `span.end > target` using `hint` for O(1) monotonic preorder lookups.
#[inline]
fn find_first_lexeme(lexemes: &[SqlLexeme], hint: usize, target: ryo_language::Offset) -> usize {
    if hint < lexemes.len() && lexemes.get(hint).is_some_and(|lex| lex.span.end <= target) {
        let mut cursor = hint;
        let limit = hint.saturating_add(16_usize).min(lexemes.len());
        while cursor < limit
            && lexemes
                .get(cursor)
                .is_some_and(|lex| lex.span.end <= target)
        {
            cursor = cursor.saturating_add(1_usize);
        }
        if cursor < limit || cursor == lexemes.len() {
            return cursor;
        }
        if let Some(rest) = lexemes.get(cursor..) {
            return cursor.saturating_add(rest.partition_point(|lex| lex.span.end <= target));
        }
        return cursor;
    }
    if hint > 0_usize
        && lexemes
            .get(hint.saturating_sub(1_usize))
            .is_some_and(|lex| lex.span.end <= target)
    {
        return hint;
    }
    lexemes.partition_point(|lex| lex.span.end <= target)
}
