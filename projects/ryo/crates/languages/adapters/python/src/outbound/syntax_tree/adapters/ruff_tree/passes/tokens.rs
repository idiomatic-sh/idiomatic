//! Node-scoped lexical token and trivia projection for `ruff_tree`.

use super::super::schemas;
use super::super::types::{
    AnnotationIdx, AnnotationOrigin, AnnotationSource, PyNode, SourceText, StringAnnotations,
    TokenScratch,
};
use super::tokens_index;
use crate::domain::extras::types::Extra;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use ruff_python_ast::token::{Token as RuffToken, TokenKind};
use ruff_text_size::Ranged as _;
use ryo_language::walk::concepts::syntax_tree::schema::{
    SyntaxToken, TokenSelection, TokenSignificance,
};
use ryo_language::{ByteSpan, FieldCode, Flag, Offset};

/// Emit one manifest validation error token when selected.
pub(in super::super) fn push_manifest_error_token(
    span: ByteSpan,
    selection: TokenSelection,
    out: &mut Vec<SyntaxToken>,
) {
    let kind = syntax_types::kind_bits(Kind::Token(Token::Errortoken));
    let wanted = match selection {
        TokenSelection::All | TokenSelection::SignificantOnly => Flag::Raised,
        TokenSelection::Only(mask) => mask[kind],
    };
    if wanted == Flag::Raised {
        out.push(SyntaxToken {
            kind,
            field: FieldCode::NO_FIELD,
            significance: TokenSignificance::Significant,
            span,
        });
    }
}

/// Emit a trivia whitespace gap `cursor..limit` when `cursor < limit`.
fn push_whitespace_gap(cursor: Offset, limit: Offset, out: &mut Vec<SyntaxToken>) {
    if u32::from(cursor) < u32::from(limit) {
        out.push(SyntaxToken {
            kind: syntax_types::kind_bits(Kind::Extra(Extra::Whitespace)),
            field: FieldCode::NO_FIELD,
            span: ByteSpan {
                start: cursor,
                end: limit,
            },
            significance: TokenSignificance::Trivia,
        });
    }
}

/// Emit one lexical token if accepted by `selection`.
#[inline]
fn emit_token_if_selected(
    tok_kind: TokenKind,
    tok_start: Offset,
    tok_end: Offset,
    selection: TokenSelection,
    out: &mut Vec<SyntaxToken>,
) {
    let is_trivia = matches!(tok_kind, TokenKind::Comment | TokenKind::NonLogicalNewline);
    let bits = schemas::token_kind_bits(tok_kind);
    let keep = match selection {
        TokenSelection::All => Flag::Raised,
        TokenSelection::SignificantOnly => {
            if is_trivia {
                Flag::Lowered
            } else {
                Flag::Raised
            }
        }
        TokenSelection::Only(mask) => mask[bits],
    };
    if keep == Flag::Raised {
        let significance = if is_trivia {
            TokenSignificance::Trivia
        } else {
            TokenSignificance::Significant
        };
        out.push(SyntaxToken {
            kind: bits,
            field: FieldCode::NO_FIELD,
            span: ByteSpan {
                start: tok_start,
                end: tok_end,
            },
            significance,
        });
    }
}

/// Binary-search the sorted child annotation list of `origin` for entries starting inside `start..=end`.
fn slice_annotations_in_span(
    origin: AnnotationOrigin,
    start: u32,
    end: u32,
    annotations: &StringAnnotations,
) -> &[AnnotationIdx] {
    let list = match origin {
        AnnotationOrigin::Main => annotations.main_roots.as_slice(),
        AnnotationOrigin::SubAst(idx) => annotations
            .sub_children
            .get(idx.0)
            .map_or(&[][..], Vec::as_slice),
    };
    if list.is_empty() {
        return &[];
    }
    let lo = list.partition_point(|&idx| {
        annotations
            .entries
            .get(idx.0)
            .is_some_and(|entry| u32::from(entry.parent_span.start) < start)
    });
    let hi = lo
        + list.get(lo..).unwrap_or_default().partition_point(|&idx| {
            annotations
                .entries
                .get(idx.0)
                .is_some_and(|entry| u32::from(entry.parent_span.start) <= end)
        });
    list.get(lo..hi).unwrap_or_default()
}

/// Append a trivia whitespace gap `cursor..limit` when `selection` includes `Extra::Whitespace`.
#[inline]
fn push_gap_if_selected(
    selection: TokenSelection,
    cursor: Offset,
    limit: Offset,
    out: &mut Vec<SyntaxToken>,
) {
    let ws_bits = syntax_types::kind_bits(Kind::Extra(Extra::Whitespace));
    let keep = match selection {
        TokenSelection::All => Flag::Raised,
        TokenSelection::SignificantOnly => Flag::Lowered,
        TokenSelection::Only(mask) => mask[ws_bits],
    };
    if keep == Flag::Raised {
        push_whitespace_gap(cursor, limit, out);
    }
}

/// Borrowed context for flushing sorted child annotations into an output token buffer.
struct AnnFlushCtx<'a> {
    /// Per-file parsed PEP 484 stringized annotations.
    annotations: &'a StringAnnotations,
    /// Caller's lexical token selection filter.
    selection: TokenSelection,
    /// Inclusive lower bound of the enclosing token span.
    span_lo: u32,
    /// Exclusive upper bound of the enclosing token span.
    span_hi: u32,
}

/// Closed optional outer span for decoded stringized annotations (zero bare `Option`).
#[derive(Clone, Copy)]
enum DecodedSpan {
    /// Annotation tokens use exact main-file byte offsets.
    Direct,
    /// Annotation tokens remap to this enclosing literal span.
    Remap(ByteSpan),
}

/// Active frame for iterative nested PEP 484 annotation token emission.
struct AnnEmitFrame<'a> {
    /// Tokens of the active parsed annotation sub-AST.
    tokens: &'a [RuffToken],
    /// Next token index to inspect in `tokens`.
    tok_pos: usize,
    /// Start byte offset of the annotation expression.
    expr_start: u32,
    /// End byte offset of the annotation expression.
    expr_end: u32,
    /// Current byte cursor inside `expr_start..expr_end`.
    cur: u32,
    /// Output slice start index for decoded-span remapping on frame pop.
    out_start: usize,
    /// Optional decoded outer span to stamp on all emitted tokens in this frame.
    decoded_outer: DecodedSpan,
    /// Nested child annotations owned by this sub-AST.
    child_anns: &'a [AnnotationIdx],
    /// Next child annotation index to flush.
    ann_pos: usize,
}

/// Closed outcome of building an [`AnnEmitFrame`] (zero bare `Option`).
enum EmitFrameBuild<'a> {
    /// Annotation index was absent.
    Absent,
    /// Ready iterative frame for this annotation subtree.
    Frame(AnnEmitFrame<'a>),
}

/// Construct one [`AnnEmitFrame`] for `idx`, if present in `annotations`.
fn make_emit_frame(
    idx: AnnotationIdx,
    annotations: &StringAnnotations,
    out_start: usize,
) -> EmitFrameBuild<'_> {
    let Some(entry) = annotations.entries.get(idx.0) else {
        return EmitFrameBuild::Absent;
    };
    let expr_range = entry.parsed.expr().range();
    let expr_start = expr_range.start().to_u32();
    let expr_end = expr_range.end().to_u32();
    let child_anns = annotations
        .sub_children
        .get(idx.0)
        .map_or(&[][..], Vec::as_slice);
    let decoded_outer = match entry.source {
        AnnotationSource::Direct => DecodedSpan::Direct,
        AnnotationSource::Decoded { outer_span, .. } => DecodedSpan::Remap(outer_span),
    };
    EmitFrameBuild::Frame(AnnEmitFrame {
        tokens: entry.parsed.tokens(),
        tok_pos: 0_usize,
        expr_start,
        expr_end,
        cur: expr_start,
        out_start,
        decoded_outer,
        child_anns,
        ann_pos: 0_usize,
    })
}

/// Remap emitted tokens in `out[out_start..]` when `decoded_outer` is `Remap`.
fn finish_emit_frame(out: &mut [SyntaxToken], out_start: usize, decoded_outer: DecodedSpan) {
    if let DecodedSpan::Remap(outer_span) = decoded_outer
        && let Some(added) = out.get_mut(out_start..)
    {
        for tok in added {
            tok.span = outer_span;
        }
    }
}

/// Iteratively emit all tokens inside one parsed PEP 484 stringized annotation subtree in canonical source order.
fn emit_annotation_subtree(
    root_idx: AnnotationIdx,
    annotations: &StringAnnotations,
    selection: TokenSelection,
    out: &mut Vec<SyntaxToken>,
) {
    let EmitFrameBuild::Frame(first) = make_emit_frame(root_idx, annotations, out.len()) else {
        return;
    };
    let mut stack = vec![first];
    while let Some(frame) = stack.last_mut() {
        let Some(tok) = frame.tokens.get(frame.tok_pos) else {
            if let Some(&ann_idx) = frame.child_anns.get(frame.ann_pos) {
                frame.ann_pos += 1;
                if let Some(entry) = annotations.entries.get(ann_idx.0) {
                    let p_lo = u32::from(entry.parent_span.start);
                    let p_hi = u32::from(entry.parent_span.end);
                    if p_lo >= frame.expr_start
                        && p_hi <= frame.expr_end
                        && let EmitFrameBuild::Frame(child) =
                            make_emit_frame(ann_idx, annotations, out.len())
                    {
                        stack.push(child);
                    }
                }
                continue;
            }
            push_gap_if_selected(
                selection,
                Offset::from(frame.cur),
                Offset::from(frame.expr_end),
                out,
            );
            let out_start = frame.out_start;
            let decoded_outer = frame.decoded_outer;
            let popped = stack.pop();
            debug_assert!(popped.is_some(), "active annotation emit frame popped");
            finish_emit_frame(out, out_start, decoded_outer);
            continue;
        };
        let ts = tok.start().to_u32();
        let te = tok.end().to_u32();
        if tok.kind() == TokenKind::Comment || ts < frame.expr_start || te > frame.expr_end {
            frame.tok_pos += 1;
            continue;
        }
        if let Some(&ann_idx) = frame.child_anns.get(frame.ann_pos)
            && let Some(entry) = annotations.entries.get(ann_idx.0)
            && u32::from(entry.parent_span.end) <= ts
        {
            frame.ann_pos += 1;
            let p_lo = u32::from(entry.parent_span.start);
            let p_hi = u32::from(entry.parent_span.end);
            if p_lo >= frame.expr_start
                && p_hi <= frame.expr_end
                && let EmitFrameBuild::Frame(child) =
                    make_emit_frame(ann_idx, annotations, out.len())
            {
                stack.push(child);
            }
            continue;
        }
        frame.tok_pos += 1;
        push_gap_if_selected(selection, Offset::from(frame.cur), Offset::from(ts), out);
        emit_token_if_selected(
            tok.kind(),
            Offset::from(ts),
            Offset::from(te),
            selection,
            out,
        );
        frame.cur = frame.cur.max(te);
    }
}

/// Flush all annotations in `anns[ann_pos..]` contained in `ctx` that end at or before `next_start`.
fn flush_annotations_before(
    anns: &[AnnotationIdx],
    ann_pos: &mut usize,
    next_start: u32,
    ctx: &AnnFlushCtx<'_>,
    out: &mut Vec<SyntaxToken>,
) {
    while let Some(&ann_idx) = anns.get(*ann_pos) {
        let Some(entry) = ctx.annotations.entries.get(ann_idx.0) else {
            *ann_pos += 1;
            continue;
        };
        let p_lo = u32::from(entry.parent_span.start);
        let p_hi = u32::from(entry.parent_span.end);
        if p_hi > next_start {
            break;
        }
        *ann_pos += 1;
        if p_lo >= ctx.span_lo && p_hi <= ctx.span_hi {
            emit_annotation_subtree(ann_idx, ctx.annotations, ctx.selection, out);
        }
    }
}

/// Flush all remaining annotations in `anns[ann_pos..]` contained in `ctx`.
fn flush_annotations_remaining(
    anns: &[AnnotationIdx],
    ann_pos: &mut usize,
    ctx: &AnnFlushCtx<'_>,
    out: &mut Vec<SyntaxToken>,
) {
    while let Some(&ann_idx) = anns.get(*ann_pos) {
        *ann_pos += 1;
        let Some(entry) = ctx.annotations.entries.get(ann_idx.0) else {
            continue;
        };
        let p_lo = u32::from(entry.parent_span.start);
        let p_hi = u32::from(entry.parent_span.end);
        if p_lo >= ctx.span_lo && p_hi <= ctx.span_hi {
            emit_annotation_subtree(ann_idx, ctx.annotations, ctx.selection, out);
        }
    }
}

/// Append all lexical tokens in `span` (owner + descendants) in exact canonical source order.
pub(in super::super) fn push_span_tokens(
    node: PyNode<'_>,
    tokens: &[RuffToken],
    span: ByteSpan,
    annotations: &StringAnnotations,
    selection: TokenSelection,
    scratch: &mut TokenScratch,
    out: &mut Vec<SyntaxToken>,
) {
    let start = u32::from(span.start);
    let end = u32::from(span.end);
    let ws_bits = syntax_types::kind_bits(Kind::Extra(Extra::Whitespace));
    let wants_ws = match selection {
        TokenSelection::All => Flag::Raised,
        TokenSelection::SignificantOnly => Flag::Lowered,
        TokenSelection::Only(mask) => mask[ws_bits],
    };
    let active_anns = slice_annotations_in_span(node.origin, start, end, annotations);
    let flush_ctx = AnnFlushCtx {
        annotations,
        selection,
        span_lo: start,
        span_hi: end,
    };
    let mut ann_pos = 0_usize;
    if wants_ws == Flag::Lowered
        && node.origin == AnnotationOrigin::Main
        && let TokenSelection::Only(mask) = selection
    {
        let prepared = tokens_index::prepare_span_range(tokens, start, end, mask, scratch);
        let indices = tokens_index::borrow_prepared(scratch, &prepared);
        for &entry in indices {
            if entry.start > end || (entry.start == end && entry.end > end) {
                break;
            }
            if entry.end > end {
                continue;
            }
            if !active_anns.is_empty() {
                flush_annotations_before(active_anns, &mut ann_pos, entry.start, &flush_ctx, out);
            }
            out.push(SyntaxToken {
                kind: entry.kind,
                field: FieldCode::NO_FIELD,
                span: ByteSpan {
                    start: Offset::from(entry.start),
                    end: Offset::from(entry.end),
                },
                significance: if entry.is_trivia == Flag::Raised {
                    TokenSignificance::Trivia
                } else {
                    TokenSignificance::Significant
                },
            });
        }
        if !active_anns.is_empty() {
            flush_annotations_remaining(active_anns, &mut ann_pos, &flush_ctx, out);
        }
        return;
    }
    let lo = tokens.partition_point(|tok| tok.start().to_u32() < start);
    let mut cursor = start;
    for tok in tokens.get(lo..).unwrap_or_default() {
        let ts = tok.start().to_u32();
        let te = tok.end().to_u32();
        if ts > end || (ts == end && te > end) {
            break;
        }
        if te > end {
            continue;
        }
        if !active_anns.is_empty() {
            flush_annotations_before(active_anns, &mut ann_pos, ts, &flush_ctx, out);
        }
        if wants_ws == Flag::Raised {
            push_whitespace_gap(Offset::from(cursor), Offset::from(ts), out);
        }
        emit_token_if_selected(
            tok.kind(),
            Offset::from(ts),
            Offset::from(te),
            selection,
            out,
        );
        cursor = cursor.max(te);
    }
    if !active_anns.is_empty() {
        flush_annotations_remaining(active_anns, &mut ann_pos, &flush_ctx, out);
    }
    if wants_ws == Flag::Raised {
        push_whitespace_gap(Offset::from(cursor), Offset::from(end), out);
    }
}

/// Append direct lexical tokens and trivia owned by `parent` matching `selection` (zero per-call allocs).
pub(in super::super) fn push_node_tokens(
    parent: PyNode<'_>,
    tokens: &[RuffToken],
    span: ByteSpan,
    selection: TokenSelection,
    scratch: &mut TokenScratch,
    out: &mut Vec<SyntaxToken>,
) {
    let start = u32::from(span.start);
    let end = u32::from(span.end);
    let ws_bits = syntax_types::kind_bits(Kind::Extra(Extra::Whitespace));
    let wants_ws = match selection {
        TokenSelection::All => Flag::Raised,
        TokenSelection::SignificantOnly => Flag::Lowered,
        TokenSelection::Only(mask) => mask[ws_bits],
    };
    if wants_ws == Flag::Lowered
        && parent.origin == AnnotationOrigin::Main
        && let TokenSelection::Only(mask) = selection
    {
        tokens_index::push_sparse_masked_tokens(parent, tokens, start, end, mask, scratch, out);
        return;
    }
    let child_spans = &mut scratch.child_spans;

    let lo = tokens.partition_point(|tok| tok.start().to_u32() < start);
    let tok_slice = tokens.get(lo..).unwrap_or_default();
    tokens_index::collect_child_spans(parent, child_spans);
    let mut child_idx = 0_usize;
    let mut tok_idx = 0_usize;
    let mut cursor = start;

    while let Some(tok) = tok_slice.get(tok_idx) {
        let tok_start = tok.start().to_u32();
        let tok_end = tok.end().to_u32();
        if tok_start > end || (tok_start == end && tok_end > end) {
            break;
        }
        if tok_end > end {
            tok_idx += 1;
            continue;
        }
        advance_ended_children(
            child_spans,
            &mut child_idx,
            tok_start,
            &mut cursor,
            selection,
            out,
        );
        if let Some(&child_span) = child_spans.get(child_idx) {
            let child_start = u32::from(child_span.start);
            let child_end = u32::from(child_span.end);
            if tok_start >= child_start && tok_end <= child_end {
                if wants_ws == Flag::Raised {
                    push_whitespace_gap(Offset::from(cursor), Offset::from(child_start), out);
                }
                cursor = cursor.max(child_end);
                tok_idx += tok_slice
                    .get(tok_idx..)
                    .unwrap_or_default()
                    .partition_point(|next| next.start().to_u32() < cursor);
                continue;
            }
        }
        tok_idx += 1;
        if wants_ws == Flag::Raised {
            push_whitespace_gap(Offset::from(cursor), Offset::from(tok_start), out);
        }
        emit_token_if_selected(
            tok.kind(),
            Offset::from(tok_start),
            Offset::from(tok_end),
            selection,
            out,
        );
        cursor = cursor.max(tok_end);
    }
    if wants_ws == Flag::Raised {
        while let Some(&child_span) = child_spans.get(child_idx) {
            let child_start = u32::from(child_span.start);
            let child_end = u32::from(child_span.end);
            if child_start >= end {
                break;
            }
            push_whitespace_gap(Offset::from(cursor), Offset::from(child_start), out);
            cursor = cursor.max(child_end.min(end));
            child_idx += 1;
        }
        push_whitespace_gap(Offset::from(cursor), Offset::from(end), out);
    }
}

/// Advance `child_idx` across all direct children that end at or before `tok_start`.
fn advance_ended_children(
    child_spans: &[ByteSpan],
    child_idx: &mut usize,
    tok_start: u32,
    cursor: &mut u32,
    selection: TokenSelection,
    out: &mut Vec<SyntaxToken>,
) {
    while let Some(&child_span) = child_spans.get(*child_idx) {
        let child_start = u32::from(child_span.start);
        let child_end = u32::from(child_span.end);
        if child_end <= tok_start {
            push_gap_if_selected(
                selection,
                Offset::from(*cursor),
                Offset::from(child_start),
                out,
            );
            *cursor = (*cursor).max(child_end);
            *child_idx += 1;
        } else {
            break;
        }
    }
}

/// Find the byte offset of the next `\n` or `\r` at or after `pos`.
fn find_physical_line_end(bytes: &[u8], pos: usize) -> usize {
    let mut line_end = pos;
    while bytes
        .get(line_end)
        .is_some_and(|&byte| byte != b'\n' && byte != b'\r')
    {
        line_end += 1;
    }
    line_end
}

/// Extend `line_end` across any multiline string, f-string, or t-string starting on or spanning this line.
fn extend_multiline_strings(tokens: &[RuffToken], tok_idx: &mut usize, line_end: usize) -> usize {
    let mut extended = line_end;
    let mut fdepth = 0_usize;
    let mut tdepth = 0_usize;
    let mut scan = *tok_idx;
    while let Some(tok) = tokens.get(scan) {
        let ts = tok.start().to_usize();
        let te = tok.end().to_usize();
        if ts > extended && fdepth == 0 && tdepth == 0 {
            break;
        }
        let kind = tok.kind();
        if kind == TokenKind::String {
            if te > extended {
                extended = te;
            }
        } else if kind == TokenKind::FStringStart {
            fdepth += 1;
        } else if kind == TokenKind::FStringEnd {
            fdepth = fdepth.saturating_sub(1);
            if te > extended {
                extended = te;
            }
        } else if kind == TokenKind::TStringStart {
            tdepth += 1;
        } else if kind == TokenKind::TStringEnd {
            tdepth = tdepth.saturating_sub(1);
            if te > extended {
                extended = te;
            }
        } else if (fdepth > 0 || tdepth > 0) && te > extended {
            extended = te;
        } else {
            // Ordinary single-line tokens do not extend the logical line.
        }
        scan += 1;
    }
    if extended > line_end {
        *tok_idx = scan;
    }
    extended
}

/// Step backward from `line_end` across trailing horizontal whitespace (` `, `\t`, `\x0c`).
fn trim_trailing_horizontal_ws(bytes: &[u8], pos: usize, line_end: usize) -> usize {
    let mut trim = line_end;
    while trim > pos
        && bytes
            .get(trim - 1)
            .is_some_and(|byte| matches!(byte, b' ' | b'\t' | b'\x0c'))
    {
        trim -= 1;
    }
    trim
}

/// Advance `tok_idx` past every token ending at or before `pos`.
fn advance_tokens_to(tokens: &[RuffToken], tok_idx: &mut usize, pos: usize) {
    while tokens
        .get(*tok_idx)
        .is_some_and(|tok| tok.end().to_usize() <= pos)
    {
        *tok_idx += 1;
    }
}

/// Resolve the physical end offset of the Python logical line containing `offset`
/// by following multiline string/f-string/t-string tokens and explicit `\` line continuations.
pub(in super::super) fn logical_line_end(
    tokens: &[RuffToken],
    source: SourceText<'_>,
    offset: Offset,
) -> Offset {
    let bytes = source.0.as_bytes();
    let len = bytes.len();
    let mut pos = usize::try_from(u32::from(offset)).unwrap_or(len).min(len);
    let mut tok_idx = tokens.partition_point(|tok| tok.end().to_usize() <= pos);
    loop {
        let line_end = find_physical_line_end(bytes, pos);
        let extended = extend_multiline_strings(tokens, &mut tok_idx, line_end);
        if extended > line_end {
            pos = extended;
            continue;
        }
        let trim = trim_trailing_horizontal_ws(bytes, pos, line_end);
        if trim > pos && bytes.get(trim - 1) == Some(&b'\\') && line_end < len {
            let next =
                if bytes.get(line_end) == Some(&b'\r') && bytes.get(line_end + 1) == Some(&b'\n') {
                    line_end + 2
                } else {
                    line_end + 1
                };
            if next > pos && next <= len {
                pos = next;
                advance_tokens_to(tokens, &mut tok_idx, pos);
                continue;
            }
        }
        return Offset::from(u32::try_from(line_end).unwrap_or(u32::MAX));
    }
}

/// Append all file-wide lexical tokens matching `selection` in exact canonical source order.
pub(in super::super) fn push_file_tokens(
    parsed_tokens: &[RuffToken],
    source_len: Offset,
    annotations: &StringAnnotations,
    selection: TokenSelection,
    out: &mut Vec<SyntaxToken>,
) {
    let ws_bits = syntax_types::kind_bits(Kind::Extra(Extra::Whitespace));
    let wants_ws = match selection {
        TokenSelection::All => Flag::Raised,
        TokenSelection::SignificantOnly => Flag::Lowered,
        TokenSelection::Only(mask) => mask[ws_bits],
    };
    let end = u32::from(source_len);
    let main_anns = annotations.main_roots.as_slice();
    let flush_ctx = AnnFlushCtx {
        annotations,
        selection,
        span_lo: 0,
        span_hi: end,
    };
    let mut ann_pos = 0_usize;
    let mut cursor = 0_u32;
    for tok in parsed_tokens {
        let ts = tok.start().to_u32();
        let te = tok.end().to_u32();
        if !main_anns.is_empty() {
            flush_annotations_before(main_anns, &mut ann_pos, ts, &flush_ctx, out);
        }
        if wants_ws == Flag::Raised {
            push_whitespace_gap(Offset::from(cursor), Offset::from(ts), out);
        }
        emit_token_if_selected(
            tok.kind(),
            Offset::from(ts),
            Offset::from(te),
            selection,
            out,
        );
        cursor = cursor.max(te);
    }
    if !main_anns.is_empty() {
        flush_annotations_remaining(main_anns, &mut ann_pos, &flush_ctx, out);
    }
    if wants_ws == Flag::Raised {
        push_whitespace_gap(Offset::from(cursor), source_len, out);
    }
}
