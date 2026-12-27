//! O(N log(L/N) + L) direct lexical token bucketing and O(L)/O(log L + k) lexeme views.

use super::super::schemas;
use super::super::types::{
    CoverSkip, LazySqlDirectTokens, NodeLink, SpanOrder, SqlLexeme, SqlNodeRecord, TokenIndex,
    TokenRange,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    SyntaxToken, TokenSelection, TokenSignificance,
};
use ryo_language::{ByteSpan, FieldCode, Flag};

/// Lazily group direct lexical tokens contiguously per `SqlNode` from `(nodes, lexemes)`.
pub(in super::super) fn bucket_direct_tokens(
    nodes: &[SqlNodeRecord],
    lexemes: &[SqlLexeme],
) -> LazySqlDirectTokens {
    let mut direct_tokens = Vec::with_capacity(lexemes.len());
    let mut ranges = Vec::with_capacity(nodes.len());
    let mut child_spans = Vec::new();
    let mut lex_hint = 0_usize;
    for rec in nodes {
        let tok_start = schemas::checked_u32(direct_tokens.len());
        if rec.span.end > rec.span.start {
            lex_hint = collect_node_direct_tokens(
                rec.span,
                rec.first_child,
                lex_hint,
                nodes,
                lexemes,
                &mut child_spans,
                &mut direct_tokens,
            );
        }
        let tok_end = schemas::checked_u32(direct_tokens.len());
        ranges.push(TokenRange {
            start: TokenIndex(tok_start),
            end: TokenIndex(tok_end),
        });
    }
    LazySqlDirectTokens {
        tokens: direct_tokens.into_boxed_slice(),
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
    for &lex in lexemes.get(first_idx..).unwrap_or_default() {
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
        let rest = lexemes.get(cursor..).unwrap_or_default();
        return cursor.saturating_add(rest.partition_point(|lex| lex.span.end <= target));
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

/// Collect direct lexemes owned by one node in a single canonical loop, skipping direct child spans.
fn collect_node_direct_tokens(
    owner_span: ByteSpan,
    first_child: NodeLink,
    lex_hint: usize,
    nodes: &[SqlNodeRecord],
    lexemes: &[SqlLexeme],
    child_spans: &mut Vec<ByteSpan>,
    out: &mut Vec<SyntaxToken>,
) -> usize {
    let first_idx = find_first_lexeme(lexemes, lex_hint, owner_span.start);
    child_spans.clear();
    let mut cursor = first_child;
    while let NodeLink::Node(child_id) = cursor {
        let Some(child_rec) = nodes.get(usize::try_from(child_id.0).unwrap_or(usize::MAX)) else {
            break;
        };
        if child_rec.span.end > child_rec.span.start {
            child_spans.push(child_rec.span);
        }
        cursor = child_rec.next_sibling;
    }
    normalize_child_spans(child_spans);

    let mut lex_idx = first_idx;
    let mut child_idx = 0_usize;
    while let Some(&lex) = lexemes.get(lex_idx) {
        if lex.span.start >= owner_span.end {
            break;
        }
        if lex.span.start < owner_span.start || lex.span.end > owner_span.end {
            lex_idx = lex_idx.saturating_add(1_usize);
            continue;
        }
        if let CoverSkip::Until(end) = advance_child_cover(child_spans, &mut child_idx, lex.span) {
            let rest = lexemes.get(lex_idx..).unwrap_or_default();
            let skip = rest.partition_point(|item| item.span.end <= end);
            lex_idx = lex_idx.saturating_add(skip.max(1_usize));
            continue;
        }
        out.push(SyntaxToken {
            kind: lex.kind,
            field: FieldCode::NO_FIELD,
            span: lex.span,
            significance: lex.significance,
        });
        lex_idx = lex_idx.saturating_add(1_usize);
    }
    first_idx
}

/// Advance `child_idx` past intervals ending before `lex_span` and report any covering child span.
fn advance_child_cover(
    child_spans: &[ByteSpan],
    child_idx: &mut usize,
    lex_span: ByteSpan,
) -> CoverSkip {
    while child_spans
        .get(*child_idx)
        .is_some_and(|child| child.end <= lex_span.start)
    {
        *child_idx = child_idx.saturating_add(1_usize);
    }
    let mut cover = CoverSkip::None;
    let mut probe = *child_idx;
    while let Some(&child) = child_spans.get(probe) {
        if child.start > lex_span.start {
            break;
        }
        if lex_span.end <= child.end {
            cover = match cover {
                CoverSkip::None => CoverSkip::Until(child.end),
                CoverSkip::Until(prev) => CoverSkip::Until(prev.max(child.end)),
            };
        }
        probe = probe.saturating_add(1_usize);
    }
    cover
}

/// Sort `spans` by `(start, Reverse(end))` when unordered, then remove strictly nested intervals.
fn normalize_child_spans(spans: &mut Vec<ByteSpan>) {
    if spans.len() <= 1_usize {
        return;
    }
    let mut order = SpanOrder::Sorted;
    for pair in spans.windows(2) {
        if let [left, right] = pair
            && (left.start > right.start || (left.start == right.start && left.end < right.end))
        {
            order = SpanOrder::Unsorted;
            break;
        }
    }
    if order == SpanOrder::Unsorted {
        spans.sort_unstable_by(|left, right| {
            left.start
                .cmp(&right.start)
                .then_with(|| right.end.cmp(&left.end))
        });
    }
    let mut write = 1_usize;
    let mut max_end = spans
        .first()
        .map_or(ryo_language::Offset::from(0_u32), |span| span.end);
    for read in 1..spans.len() {
        let Some(&span) = spans.get(read) else {
            break;
        };
        if span.end > max_end {
            max_end = span.end;
            if let Some(dst) = spans.get_mut(write) {
                *dst = span;
            }
            write = write.saturating_add(1_usize);
        }
    }
    spans.truncate(write);
}
