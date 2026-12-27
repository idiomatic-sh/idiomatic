//! Node-scoped lexical token and trivia projection for `ruff_tree`.

use super::super::schemas;
use super::super::types::{
    AnnotationIdx, AnnotationOrigin, AnnotationSource, MaskedTokenSpan, PyNode, SourceText,
    StringAnnotations, TokenScratch,
};
use super::tokens_index::{self, SparseTokenSink};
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

/// Binary-search the sorted child annotation list of `origin` for entries starting inside `start..=end`.
fn slice_annotations_in_span(
    origin: AnnotationOrigin,
    start: u32,
    end: u32,
    annotations: &StringAnnotations,
) -> &[AnnotationIdx] {
    let list = match origin {
        AnnotationOrigin::Main => annotations.main_roots.as_slice(),
        AnnotationOrigin::SubAst(idx) => match annotations.sub_children.get(idx.0) {
            Some(children) => children.as_slice(),
            None => &[],
        },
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
    let tail = match list.get(lo..) {
        Some(slice) => slice,
        None => &[],
    };
    let hi = lo
        + tail.partition_point(|&idx| {
            annotations
                .entries
                .get(idx.0)
                .is_some_and(|entry| u32::from(entry.parent_span.start) <= end)
        });
    match list.get(lo..hi) {
        Some(slice) => slice,
        None => &[],
    }
}

/// Closed optional outer span for decoded stringized annotations (zero bare `Option`).
#[derive(Clone, Copy)]
enum DecodedSpan {
    /// Annotation tokens use exact main-file byte offsets.
    Direct,
    /// Annotation tokens remap to this enclosing literal span.
    Remap(ByteSpan),
}

/// Origin filtering mode for an [`AnnEmitFrame`].
#[derive(Clone, Copy, PartialEq, Eq)]
enum EmitOrigin {
    /// Full main-file token stream (no span or comment filtering).
    MainFile,
    /// Span-bounded token stream (`start..=end`, keeps comments).
    Span,
    /// Parsed PEP 484 stringized annotation sub-AST (skips comments and out-of-range tokens).
    Annotation,
}

/// Backing token slice for one iterative emission frame.
enum FrameTokens<'a> {
    /// Raw Ruff tokens from the main module or a parsed annotation sub-AST.
    Ruff(&'a [RuffToken]),
    /// Pre-filtered CSR spans for sparse masked main-file span queries.
    Masked(&'a [MaskedTokenSpan]),
}

/// Lexical token payload ready for emission from an [`AnnEmitFrame`].
#[derive(Clone, Copy)]
enum EmitToken {
    /// Raw Ruff token.
    Ruff {
        /// Ruff lexical token kind.
        kind: TokenKind,
        /// Inclusive UTF-8 start byte offset.
        start: u32,
        /// Exclusive UTF-8 end byte offset.
        end: u32,
    },
    /// Pre-filtered CSR masked token span.
    Masked(MaskedTokenSpan),
}

/// Next step yielded by inspecting the active token cursor of an [`AnnEmitFrame`].
enum NextFrameToken {
    /// All tokens in this frame have been consumed.
    End,
    /// Skip this single token and advance `tok_pos`.
    Skip,
    /// Remaining tokens lie past `expr_end`; jump `tok_pos` to the end of the slice.
    FinishTokens(usize),
    /// Emit one lexical token at `start`.
    Token(EmitToken),
}

/// Active frame for unified iterative file/span + nested PEP 484 annotation token emission.
struct AnnEmitFrame<'a> {
    /// Filtering mode for this frame's tokens.
    origin: EmitOrigin,
    /// Tokens of the active stream.
    tokens: FrameTokens<'a>,
    /// Next token index to inspect in `tokens`.
    tok_pos: usize,
    /// Start byte offset of the frame span.
    expr_start: u32,
    /// End byte offset of the frame span.
    expr_end: u32,
    /// Current byte cursor inside `expr_start..expr_end`.
    cur: u32,
    /// Output slice start index for decoded-span remapping on frame pop.
    out_start: usize,
    /// Optional decoded outer span to stamp on all emitted tokens in this frame.
    decoded_outer: DecodedSpan,
    /// Nested child annotations owned by this stream.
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

impl AnnEmitFrame<'_> {
    /// Construct one [`AnnEmitFrame`] for `idx`, if present in `annotations`.
    fn from_annotation(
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
        let child_anns = match annotations.sub_children.get(idx.0) {
            Some(children) => children.as_slice(),
            None => &[],
        };
        let decoded_outer = match entry.source {
            AnnotationSource::Direct => DecodedSpan::Direct,
            AnnotationSource::Decoded { outer_span, .. } => DecodedSpan::Remap(outer_span),
        };
        EmitFrameBuild::Frame(AnnEmitFrame {
            origin: EmitOrigin::Annotation,
            tokens: FrameTokens::Ruff(entry.parsed.tokens()),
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

    /// Inspect the token at `self.tok_pos` and classify the next iterative emission step.
    fn next_token(&self) -> NextFrameToken {
        match self.tokens {
            FrameTokens::Ruff(tokens) => {
                let Some(tok) = tokens.get(self.tok_pos) else {
                    return NextFrameToken::End;
                };
                let ts = tok.start().to_u32();
                let te = tok.end().to_u32();
                if self.origin == EmitOrigin::Span {
                    if ts > self.expr_end || (ts == self.expr_end && te > self.expr_end) {
                        return NextFrameToken::FinishTokens(tokens.len());
                    }
                    if te > self.expr_end {
                        return NextFrameToken::Skip;
                    }
                } else if self.origin == EmitOrigin::Annotation
                    && (tok.kind() == TokenKind::Comment
                        || ts < self.expr_start
                        || te > self.expr_end)
                {
                    return NextFrameToken::Skip;
                } else {
                    // Main-file tokens are emitted without span/comment filtering.
                }
                NextFrameToken::Token(EmitToken::Ruff {
                    kind: tok.kind(),
                    start: ts,
                    end: te,
                })
            }
            FrameTokens::Masked(entries) => {
                let Some(&entry) = entries.get(self.tok_pos) else {
                    return NextFrameToken::End;
                };
                if entry.start > self.expr_end
                    || (entry.start == self.expr_end && entry.end > self.expr_end)
                {
                    return NextFrameToken::FinishTokens(entries.len());
                }
                if entry.end > self.expr_end {
                    return NextFrameToken::Skip;
                }
                NextFrameToken::Token(EmitToken::Masked(entry))
            }
        }
    }
}

/// Cohesive token-stream emitter holding selection policy and destination output buffer.
struct TokenEmitter<'a> {
    /// Caller's lexical token selection filter.
    selection: TokenSelection,
    /// Raised when `selection` accepts `Extra::Whitespace` trivia gaps.
    wants_ws: Flag,
    /// Destination token buffer.
    out: &'a mut Vec<SyntaxToken>,
}

impl<'a> TokenEmitter<'a> {
    /// Construct a token emitter for `selection` writing into `out`.
    fn new(selection: TokenSelection, out: &'a mut Vec<SyntaxToken>) -> Self {
        let ws_bits = syntax_types::kind_bits(Kind::Extra(Extra::Whitespace));
        let wants_ws = match selection {
            TokenSelection::All => Flag::Raised,
            TokenSelection::SignificantOnly => Flag::Lowered,
            TokenSelection::Only(mask) => mask[ws_bits],
        };
        Self {
            selection,
            wants_ws,
            out,
        }
    }

    /// Append a trivia whitespace gap `cursor..limit` when `cursor < limit` and whitespace is selected.
    #[inline]
    fn push_gap_if_selected(&mut self, cursor: Offset, limit: Offset) {
        if self.wants_ws == Flag::Raised && u32::from(cursor) < u32::from(limit) {
            self.out.push(SyntaxToken {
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

    /// Emit one lexical token if accepted by `self.selection`.
    #[inline]
    fn emit_token_if_selected(&mut self, tok_kind: TokenKind, tok_start: Offset, tok_end: Offset) {
        let is_trivia = matches!(tok_kind, TokenKind::Comment | TokenKind::NonLogicalNewline);
        let bits = schemas::token_kind_bits(tok_kind);
        let keep = match self.selection {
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
            self.out.push(SyntaxToken {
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

    /// Remap emitted tokens in `self.out[out_start..]` when `decoded_outer` is `Remap`.
    fn finish_emit_frame(&mut self, out_start: usize, decoded_outer: DecodedSpan) {
        if let DecodedSpan::Remap(outer_span) = decoded_outer
            && let Some(added) = self.out.get_mut(out_start..)
        {
            for tok in added {
                tok.span = outer_span;
            }
        }
    }

    /// Iteratively emit `root` and all nested PEP 484 stringized annotation frames in canonical order.
    fn emit_frames(&mut self, root: AnnEmitFrame<'_>, annotations: &StringAnnotations) {
        let mut stack = vec![root];
        while let Some(frame) = stack.last_mut() {
            match frame.next_token() {
                NextFrameToken::Skip => {
                    frame.tok_pos += 1;
                }
                NextFrameToken::FinishTokens(end_pos) => {
                    frame.tok_pos = end_pos;
                }
                NextFrameToken::End => {
                    if let Some(&ann_idx) = frame.child_anns.get(frame.ann_pos) {
                        frame.ann_pos += 1;
                        if let Some(entry) = annotations.entries.get(ann_idx.0) {
                            let p_lo = u32::from(entry.parent_span.start);
                            let p_hi = u32::from(entry.parent_span.end);
                            if p_lo >= frame.expr_start
                                && p_hi <= frame.expr_end
                                && let EmitFrameBuild::Frame(child) = AnnEmitFrame::from_annotation(
                                    ann_idx,
                                    annotations,
                                    self.out.len(),
                                )
                            {
                                stack.push(child);
                            }
                        }
                        continue;
                    }
                    self.push_gap_if_selected(
                        Offset::from(frame.cur),
                        Offset::from(frame.expr_end),
                    );
                    let out_start = frame.out_start;
                    let decoded_outer = frame.decoded_outer;
                    let popped = stack.pop();
                    debug_assert!(popped.is_some(), "active emit frame popped");
                    self.finish_emit_frame(out_start, decoded_outer);
                }
                NextFrameToken::Token(token) => {
                    let tok_start = match token {
                        EmitToken::Ruff { start, .. } => start,
                        EmitToken::Masked(entry) => entry.start,
                    };
                    if let Some(&ann_idx) = frame.child_anns.get(frame.ann_pos) {
                        match annotations.entries.get(ann_idx.0) {
                            None => {
                                frame.ann_pos += 1;
                                continue;
                            }
                            Some(entry) if u32::from(entry.parent_span.end) <= tok_start => {
                                frame.ann_pos += 1;
                                let p_lo = u32::from(entry.parent_span.start);
                                let p_hi = u32::from(entry.parent_span.end);
                                if p_lo >= frame.expr_start
                                    && p_hi <= frame.expr_end
                                    && let EmitFrameBuild::Frame(child) =
                                        AnnEmitFrame::from_annotation(
                                            ann_idx,
                                            annotations,
                                            self.out.len(),
                                        )
                                {
                                    stack.push(child);
                                }
                                continue;
                            }
                            Some(_) => {}
                        }
                    }
                    frame.tok_pos += 1;
                    match token {
                        EmitToken::Ruff { kind, start, end } => {
                            self.push_gap_if_selected(Offset::from(frame.cur), Offset::from(start));
                            self.emit_token_if_selected(
                                kind,
                                Offset::from(start),
                                Offset::from(end),
                            );
                            frame.cur = frame.cur.max(end);
                        }
                        EmitToken::Masked(entry) => {
                            self.out.push(SyntaxToken {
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
                    }
                }
            }
        }
    }
}

/// Bundled per-file token scratch and destination vector for node/span token queries.
pub(in super::super) struct TokenEmitSink<'a> {
    /// Reusable per-file CSR and child-span scratch buffers.
    pub(in super::super) scratch: &'a mut TokenScratch,
    /// Destination lexical token buffer.
    pub(in super::super) out: &'a mut Vec<SyntaxToken>,
}

impl TokenEmitSink<'_> {
    /// Append all lexical tokens in `span` (owner + descendants) in exact canonical source order.
    pub(in super::super) fn push_span_tokens(
        &mut self,
        node: PyNode<'_>,
        tokens: &[RuffToken],
        span: ByteSpan,
        annotations: &StringAnnotations,
        selection: TokenSelection,
    ) {
        let start = u32::from(span.start);
        let end = u32::from(span.end);
        let active_anns = slice_annotations_in_span(node.origin, start, end, annotations);
        let mut emitter = TokenEmitter::new(selection, self.out);
        if emitter.wants_ws == Flag::Lowered
            && node.origin == AnnotationOrigin::Main
            && let TokenSelection::Only(mask) = selection
        {
            let prepared = tokens_index::prepare_span_range(tokens, start, end, mask, self.scratch);
            let indices = tokens_index::borrow_prepared(self.scratch, &prepared);
            let root = AnnEmitFrame {
                origin: EmitOrigin::Span,
                tokens: FrameTokens::Masked(indices),
                tok_pos: 0_usize,
                expr_start: start,
                expr_end: end,
                cur: end,
                out_start: emitter.out.len(),
                decoded_outer: DecodedSpan::Direct,
                child_anns: active_anns,
                ann_pos: 0_usize,
            };
            emitter.emit_frames(root, annotations);
            return;
        }
        let lo = tokens.partition_point(|tok| tok.start().to_u32() < start);
        let tok_slice = match tokens.get(lo..) {
            Some(slice) => slice,
            None => &[],
        };
        let root = AnnEmitFrame {
            origin: EmitOrigin::Span,
            tokens: FrameTokens::Ruff(tok_slice),
            tok_pos: 0_usize,
            expr_start: start,
            expr_end: end,
            cur: start,
            out_start: emitter.out.len(),
            decoded_outer: DecodedSpan::Direct,
            child_anns: active_anns,
            ann_pos: 0_usize,
        };
        emitter.emit_frames(root, annotations);
    }

    /// Append direct lexical tokens and trivia owned by `parent` matching `selection` (zero per-call allocs).
    pub(in super::super) fn push_node_tokens(
        &mut self,
        parent: PyNode<'_>,
        tokens: &[RuffToken],
        span: ByteSpan,
        selection: TokenSelection,
    ) {
        let start = u32::from(span.start);
        let end = u32::from(span.end);
        let mut emitter = TokenEmitter::new(selection, self.out);
        if emitter.wants_ws == Flag::Lowered
            && parent.origin == AnnotationOrigin::Main
            && let TokenSelection::Only(mask) = selection
        {
            let mut sink = SparseTokenSink {
                scratch: self.scratch,
                out: emitter.out,
            };
            sink.push_masked_tokens(parent, tokens, start, end, mask);
            return;
        }
        let child_spans = &mut self.scratch.child_spans;
        let lo = tokens.partition_point(|tok| tok.start().to_u32() < start);
        let tok_slice = match tokens.get(lo..) {
            Some(slice) => slice,
            None => &[],
        };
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
            if let Some(&child_span) = child_spans.get(child_idx) {
                let child_start = u32::from(child_span.start);
                let child_end = u32::from(child_span.end);
                if child_end <= tok_start {
                    emitter.push_gap_if_selected(Offset::from(cursor), Offset::from(child_start));
                    cursor = cursor.max(child_end);
                    child_idx += 1;
                    continue;
                }
                if tok_start >= child_start && tok_end <= child_end {
                    emitter.push_gap_if_selected(Offset::from(cursor), Offset::from(child_start));
                    cursor = cursor.max(child_end);
                    let advance = match tok_slice.get(tok_idx..) {
                        Some(tail) => tail.partition_point(|next| next.start().to_u32() < cursor),
                        None => 0,
                    };
                    tok_idx += advance;
                    continue;
                }
            }
            tok_idx += 1;
            emitter.push_gap_if_selected(Offset::from(cursor), Offset::from(tok_start));
            emitter.emit_token_if_selected(
                tok.kind(),
                Offset::from(tok_start),
                Offset::from(tok_end),
            );
            cursor = cursor.max(tok_end);
        }
        if emitter.wants_ws == Flag::Raised {
            while let Some(&child_span) = child_spans.get(child_idx) {
                let child_start = u32::from(child_span.start);
                let child_end = u32::from(child_span.end);
                if child_start >= end {
                    break;
                }
                emitter.push_gap_if_selected(Offset::from(cursor), Offset::from(child_start));
                cursor = cursor.max(child_end.min(end));
                child_idx += 1;
            }
            emitter.push_gap_if_selected(Offset::from(cursor), Offset::from(end));
        }
    }
}

/// Explicit state-machine phase for single-loop logical line-end resolution.
enum LineEndState {
    /// Advance `line_end` to the next `\n`, `\r`, or EOF.
    FindLineEnd {
        /// Current physical line-end cursor.
        line_end: usize,
    },
    /// Scan tokens across multiline strings, f-strings, and t-strings spanning `line_end`.
    ExtendStrings {
        /// Unextended physical line end.
        line_end: usize,
        /// Furthest byte offset reached by spanning string tokens.
        extended: usize,
        /// Nesting depth of open f-strings.
        fdepth: usize,
        /// Nesting depth of open t-strings.
        tdepth: usize,
        /// Token cursor during this scan.
        scan: usize,
    },
    /// Step backward across trailing horizontal whitespace (` `, `\t`, `\x0c`) before `\`.
    TrimWs {
        /// Physical line end before trailing whitespace.
        line_end: usize,
        /// Current reverse trim cursor.
        trim: usize,
    },
    /// Advance `tok_idx` past every token ending at or before `pos`.
    AdvanceTokens,
}

/// Update multiline-string logical-line bounds for one token during [`logical_line_end`].
fn step_string_token(tok: &RuffToken, ext: usize, fd: usize, td: usize) -> (usize, usize, usize) {
    let te = tok.end().to_usize();
    let kind = tok.kind();
    if kind == TokenKind::FStringStart {
        (ext, fd + 1, td)
    } else if kind == TokenKind::FStringEnd {
        (ext.max(te), fd.saturating_sub(1), td)
    } else if kind == TokenKind::TStringStart {
        (ext, fd, td + 1)
    } else if kind == TokenKind::TStringEnd {
        (ext.max(te), fd, td.saturating_sub(1))
    } else if kind == TokenKind::String || fd > 0 || td > 0 {
        (ext.max(te), fd, td)
    } else {
        (ext, fd, td)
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
    let mut state = LineEndState::FindLineEnd { line_end: pos };
    loop {
        match state {
            LineEndState::FindLineEnd { line_end } => {
                if bytes
                    .get(line_end)
                    .is_some_and(|&byte| byte != b'\n' && byte != b'\r')
                {
                    state = LineEndState::FindLineEnd {
                        line_end: line_end + 1,
                    };
                } else {
                    state = LineEndState::ExtendStrings {
                        line_end,
                        extended: line_end,
                        fdepth: 0,
                        tdepth: 0,
                        scan: tok_idx,
                    };
                }
            }
            LineEndState::ExtendStrings {
                line_end,
                extended,
                fdepth,
                tdepth,
                scan,
            } => {
                if let Some(tok) = tokens.get(scan)
                    && !(tok.start().to_usize() > extended && fdepth == 0 && tdepth == 0)
                {
                    let (extended, fdepth, tdepth) =
                        step_string_token(tok, extended, fdepth, tdepth);
                    state = LineEndState::ExtendStrings {
                        line_end,
                        extended,
                        fdepth,
                        tdepth,
                        scan: scan + 1,
                    };
                } else if extended > line_end {
                    tok_idx = scan;
                    pos = extended;
                    state = LineEndState::FindLineEnd { line_end: pos };
                } else {
                    state = LineEndState::TrimWs {
                        line_end,
                        trim: line_end,
                    };
                }
            }
            LineEndState::TrimWs { line_end, trim } => {
                if trim > pos
                    && bytes
                        .get(trim - 1)
                        .is_some_and(|byte| matches!(byte, b' ' | b'\t' | b'\x0c'))
                {
                    state = LineEndState::TrimWs {
                        line_end,
                        trim: trim - 1,
                    };
                } else {
                    if trim > pos && bytes.get(trim - 1) == Some(&b'\\') && line_end < len {
                        let next = if bytes.get(line_end) == Some(&b'\r')
                            && bytes.get(line_end + 1) == Some(&b'\n')
                        {
                            line_end + 2
                        } else {
                            line_end + 1
                        };
                        if next > pos && next <= len {
                            pos = next;
                            state = LineEndState::AdvanceTokens;
                            continue;
                        }
                    }
                    return Offset::from(u32::try_from(line_end).unwrap_or(u32::MAX));
                }
            }
            LineEndState::AdvanceTokens => {
                if tokens
                    .get(tok_idx)
                    .is_some_and(|tok| tok.end().to_usize() <= pos)
                {
                    tok_idx += 1;
                } else {
                    state = LineEndState::FindLineEnd { line_end: pos };
                }
            }
        }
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
    let end = u32::from(source_len);
    let mut emitter = TokenEmitter::new(selection, out);
    let root = AnnEmitFrame {
        origin: EmitOrigin::MainFile,
        tokens: FrameTokens::Ruff(parsed_tokens),
        tok_pos: 0_usize,
        expr_start: 0_u32,
        expr_end: end,
        cur: 0_u32,
        out_start: emitter.out.len(),
        decoded_outer: DecodedSpan::Direct,
        child_anns: annotations.main_roots.as_slice(),
        ann_pos: 0_usize,
    };
    emitter.emit_frames(root, annotations);
}
