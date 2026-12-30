//! Node-scoped lexical token and trivia projection for `ruff_tree`.

use super::super::schemas;
use super::super::types::{
    AnnotationIdx, AnnotationOrigin, MaskedTokenSpan, PyNode, SlicePos, SourceText, TokenScratch,
};
use super::dismantle::{AnnotationSource, StringAnnotations};
use super::tokens_index::{self, SparseTokenSink};
use crate::domain::extras::types::Extra;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use ruff_python_ast::token::{Token as RuffToken, TokenKind};
use ruff_text_size::Ranged as _;
use ryo_language::walk::concepts::syntax_tree::schema::{
    SyntaxToken, TokenProbe, TokenSelection, TokenSignificance,
};
use ryo_language::{ByteSpan, FieldCode, Flag, Offset};

/// Initial nested annotation emission stack capacity when sub-annotations are present.
const ANN_EMIT_STACK_INIT_CAP: usize = 8_usize;

/// Cursor into a frame's token slice.
#[derive(Clone, Copy)]
#[repr(transparent)]
struct TokIdx(usize);

/// Cursor into a frame's sorted child annotation slice.
#[derive(Clone, Copy)]
#[repr(transparent)]
struct AnnIdx(usize);

/// Emit one manifest validation error token when selected.
pub(in super::super) fn push_manifest_error_token(
    span: ByteSpan,
    selection: TokenSelection,
    out: &mut Vec<SyntaxToken>,
) {
    let kind = syntax_types::kind_bits(Kind::Token(Token::Errortoken));
    if selection[TokenProbe {
        kind: kind,
        significance: TokenSignificance::Significant,
    }] == Flag::Raised
    {
        out.push(SyntaxToken {
            kind,
            field: FieldCode::NO_FIELD,
            significance: TokenSignificance::Significant,
            span,
        });
    }
}

/// Binary-search the sorted child annotation list of `origin` for entries starting inside `span`.
fn slice_annotations_in_span(
    origin: AnnotationOrigin,
    span: ByteSpan,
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
            .is_some_and(|entry| entry.parent_span.start < span.start)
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
                .is_some_and(|entry| entry.parent_span.start <= span.end)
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
        /// Byte span of the token within the active source buffer.
        span: ByteSpan,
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
    FinishTokens(TokIdx),
    /// Emit one lexical token.
    Token(EmitToken),
}

/// Active frame for unified iterative file/span + nested PEP 484 annotation token emission.
struct AnnEmitFrame<'a> {
    /// Filtering mode for this frame's tokens.
    origin: EmitOrigin,
    /// Tokens of the active stream.
    tokens: FrameTokens<'a>,
    /// Next token index to inspect in `tokens`.
    tok_pos: TokIdx,
    /// Start byte offset of the frame span.
    expr_start: Offset,
    /// End byte offset of the frame span.
    expr_end: Offset,
    /// Current byte cursor inside `expr_start..expr_end`.
    cur: Offset,
    /// Output slice start index for decoded-span remapping on frame pop.
    out_start: SlicePos,
    /// Optional decoded outer span to stamp on all emitted tokens in this frame.
    decoded_outer: DecodedSpan,
    /// Nested child annotations owned by this stream.
    child_anns: &'a [AnnotationIdx],
    /// Next child annotation index to flush.
    ann_pos: AnnIdx,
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
        out_start: SlicePos,
    ) -> EmitFrameBuild<'_> {
        let Some(entry) = annotations.entries.get(idx.0) else {
            return EmitFrameBuild::Absent;
        };
        let expr_range = entry.parsed.expr().range();
        let expr_start = Offset::from(expr_range.start().to_u32());
        let expr_end = Offset::from(expr_range.end().to_u32());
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
            tok_pos: TokIdx(0_usize),
            expr_start,
            expr_end,
            cur: expr_start,
            out_start,
            decoded_outer,
            child_anns,
            ann_pos: AnnIdx(0_usize),
        })
    }

    /// Inspect the token at `self.tok_pos` and classify the next iterative emission step.
    fn next_token(&self) -> NextFrameToken {
        match self.tokens {
            FrameTokens::Ruff(tokens) => {
                let Some(tok) = tokens.get(self.tok_pos.0) else {
                    return NextFrameToken::End;
                };
                let ts = Offset::from(tok.start().to_u32());
                let te = Offset::from(tok.end().to_u32());
                if self.origin == EmitOrigin::Span {
                    if ts > self.expr_end || (ts == self.expr_end && te > self.expr_end) {
                        return NextFrameToken::FinishTokens(TokIdx(tokens.len()));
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
                    span: ByteSpan { start: ts, end: te },
                })
            }
            FrameTokens::Masked(entries) => {
                let Some(&entry) = entries.get(self.tok_pos.0) else {
                    return NextFrameToken::End;
                };
                if entry.start > self.expr_end
                    || (entry.start == self.expr_end && entry.end > self.expr_end)
                {
                    return NextFrameToken::FinishTokens(TokIdx(entries.len()));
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
        let wants_ws = selection[TokenProbe {
            kind: ws_bits,
            significance: TokenSignificance::Trivia,
        }];
        Self {
            selection,
            wants_ws,
            out,
        }
    }

    /// Append a trivia whitespace gap `cursor..limit` when `cursor < limit` and whitespace is selected.
    #[inline]
    fn push_gap_if_selected(&mut self, cursor: Offset, limit: Offset) {
        if self.wants_ws == Flag::Raised && cursor < limit {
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
    fn emit_token_if_selected(&mut self, tok_kind: TokenKind, span: ByteSpan) {
        let significance = if matches!(tok_kind, TokenKind::Comment | TokenKind::NonLogicalNewline)
        {
            TokenSignificance::Trivia
        } else {
            TokenSignificance::Significant
        };
        let bits = schemas::token_kind_bits(tok_kind);
        if self.selection[TokenProbe {
            kind: bits,
            significance: significance,
        }] == Flag::Raised
        {
            self.out.push(SyntaxToken {
                kind: bits,
                field: FieldCode::NO_FIELD,
                span,
                significance,
            });
        }
    }

    /// Remap emitted tokens in `self.out[out_start..]` when `decoded_outer` is `Remap`.
    fn finish_emit_frame(&mut self, out_start: SlicePos, decoded_outer: DecodedSpan) {
        if let DecodedSpan::Remap(outer_span) = decoded_outer
            && let Some(added) = self.out.get_mut(out_start.0..)
        {
            for tok in added {
                tok.span = outer_span;
            }
        }
    }

    /// Iteratively emit `root` and all nested PEP 484 stringized annotation frames in canonical order.
    fn emit_frames(&mut self, root: AnnEmitFrame<'_>, annotations: &StringAnnotations) {
        let mut frame = root;
        let init_cap = if annotations.sub_children.is_empty() {
            0_usize
        } else {
            ANN_EMIT_STACK_INIT_CAP
        };
        let mut parent_stack: Vec<AnnEmitFrame<'_>> = Vec::with_capacity(init_cap);
        loop {
            match frame.next_token() {
                NextFrameToken::Skip => frame.tok_pos.0 += 1_usize,
                NextFrameToken::FinishTokens(end_pos) => frame.tok_pos = end_pos,
                NextFrameToken::End => {
                    if let Some(&ann_idx) = frame.child_anns.get(frame.ann_pos.0) {
                        frame.ann_pos.0 += 1_usize;
                        if let Some(entry) = annotations.entries.get(ann_idx.0)
                            && entry.parent_span.start >= frame.expr_start
                            && entry.parent_span.end <= frame.expr_end
                            && let EmitFrameBuild::Frame(child) = AnnEmitFrame::from_annotation(
                                ann_idx,
                                annotations,
                                SlicePos(self.out.len()),
                            )
                        {
                            parent_stack.push(core::mem::replace(&mut frame, child));
                        }
                        continue;
                    }
                    self.push_gap_if_selected(frame.cur, frame.expr_end);
                    self.finish_emit_frame(frame.out_start, frame.decoded_outer);
                    match parent_stack.pop() {
                        Some(parent) => frame = parent,
                        None => break,
                    }
                }
                NextFrameToken::Token(token) => {
                    let tok_start = match token {
                        EmitToken::Ruff { span, .. } => span.start,
                        EmitToken::Masked(entry) => entry.start,
                    };
                    if let Some(&ann_idx) = frame.child_anns.get(frame.ann_pos.0) {
                        match annotations.entries.get(ann_idx.0) {
                            None => {
                                frame.ann_pos.0 += 1_usize;
                                continue;
                            }
                            Some(entry) if entry.parent_span.end <= tok_start => {
                                frame.ann_pos.0 += 1_usize;
                                if entry.parent_span.start >= frame.expr_start
                                    && entry.parent_span.end <= frame.expr_end
                                    && let EmitFrameBuild::Frame(child) =
                                        AnnEmitFrame::from_annotation(
                                            ann_idx,
                                            annotations,
                                            SlicePos(self.out.len()),
                                        )
                                {
                                    parent_stack.push(core::mem::replace(&mut frame, child));
                                }
                                continue;
                            }
                            Some(_) => {}
                        }
                    }
                    frame.tok_pos.0 += 1_usize;
                    match token {
                        EmitToken::Ruff { kind, span } => {
                            self.push_gap_if_selected(frame.cur, span.start);
                            self.emit_token_if_selected(kind, span);
                            frame.cur = frame.cur.max(span.end);
                        }
                        EmitToken::Masked(entry) => {
                            self.out.push(SyntaxToken {
                                kind: entry.kind,
                                field: FieldCode::NO_FIELD,
                                span: ByteSpan {
                                    start: entry.start,
                                    end: entry.end,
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
        let active_anns = slice_annotations_in_span(node.origin, span, annotations);
        let mut emitter = TokenEmitter::new(selection, self.out);
        if emitter.wants_ws == Flag::Lowered
            && node.origin == AnnotationOrigin::Main
            && let TokenSelection::Only(mask) = selection
        {
            let prepared = tokens_index::prepare_span_range(tokens, span, mask, self.scratch);
            let indices = tokens_index::borrow_prepared(self.scratch, &prepared);
            let root = AnnEmitFrame {
                origin: EmitOrigin::Span,
                tokens: FrameTokens::Masked(indices),
                tok_pos: TokIdx(0_usize),
                expr_start: span.start,
                expr_end: span.end,
                cur: span.end,
                out_start: SlicePos(emitter.out.len()),
                decoded_outer: DecodedSpan::Direct,
                child_anns: active_anns,
                ann_pos: AnnIdx(0_usize),
            };
            emitter.emit_frames(root, annotations);
            return;
        }
        let lo = tokens.partition_point(|tok| Offset::from(tok.start().to_u32()) < span.start);
        let tok_slice = match tokens.get(lo..) {
            Some(slice) => slice,
            None => &[],
        };
        let root = AnnEmitFrame {
            origin: EmitOrigin::Span,
            tokens: FrameTokens::Ruff(tok_slice),
            tok_pos: TokIdx(0_usize),
            expr_start: span.start,
            expr_end: span.end,
            cur: span.start,
            out_start: SlicePos(emitter.out.len()),
            decoded_outer: DecodedSpan::Direct,
            child_anns: active_anns,
            ann_pos: AnnIdx(0_usize),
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
        let mut emitter = TokenEmitter::new(selection, self.out);
        if emitter.wants_ws == Flag::Lowered
            && parent.origin == AnnotationOrigin::Main
            && let TokenSelection::Only(mask) = selection
        {
            let mut sink = SparseTokenSink {
                scratch: self.scratch,
                out: emitter.out,
            };
            sink.push_masked_tokens(parent, tokens, span, mask);
            return;
        }
        let child_spans = &mut self.scratch.child_spans;
        let lo = tokens.partition_point(|tok| Offset::from(tok.start().to_u32()) < span.start);
        let tok_slice = match tokens.get(lo..) {
            Some(slice) => slice,
            None => &[],
        };
        tokens_index::collect_child_spans(parent, child_spans);
        let mut child_idx = 0_usize;
        let mut tok_idx = 0_usize;
        let mut cursor = span.start;

        while let Some(tok) = tok_slice.get(tok_idx) {
            let tok_start = Offset::from(tok.start().to_u32());
            let tok_end = Offset::from(tok.end().to_u32());
            if tok_start > span.end || (tok_start == span.end && tok_end > span.end) {
                break;
            }
            if tok_end > span.end {
                tok_idx += 1_usize;
                continue;
            }
            if let Some(&child_span) = child_spans.get(child_idx) {
                if child_span.end <= tok_start {
                    emitter.push_gap_if_selected(cursor, child_span.start);
                    cursor = cursor.max(child_span.end);
                    child_idx += 1_usize;
                    continue;
                }
                if tok_start >= child_span.start && tok_end <= child_span.end {
                    emitter.push_gap_if_selected(cursor, child_span.start);
                    cursor = cursor.max(child_span.end);
                    let advance = match tok_slice.get(tok_idx..) {
                        Some(tail) => tail
                            .partition_point(|next| Offset::from(next.start().to_u32()) < cursor),
                        None => 0_usize,
                    };
                    tok_idx += advance;
                    continue;
                }
            }
            tok_idx += 1_usize;
            emitter.push_gap_if_selected(cursor, tok_start);
            emitter.emit_token_if_selected(
                tok.kind(),
                ByteSpan {
                    start: tok_start,
                    end: tok_end,
                },
            );
            cursor = cursor.max(tok_end);
        }
        if emitter.wants_ws == Flag::Raised {
            while let Some(&child_span) = child_spans.get(child_idx) {
                if child_span.start >= span.end {
                    break;
                }
                emitter.push_gap_if_selected(cursor, child_span.start);
                cursor = cursor.max(child_span.end.min(span.end));
                child_idx += 1_usize;
            }
            emitter.push_gap_if_selected(cursor, span.end);
        }
    }
}

/// Resolve the physical end offset of the Python logical line containing `offset`
/// by following multiline string/f-string/t-string tokens and explicit `\` line continuations.
#[inline]
pub(in super::super) fn logical_line_end(
    tokens: &[RuffToken],
    source: SourceText<'_>,
    offset: Offset,
) -> Offset {
    tokens_index::logical_line_end(tokens, source, offset)
}

/// Append all file-wide lexical tokens matching `selection` in exact canonical source order.
pub(in super::super) fn push_file_tokens(
    parsed_tokens: &[RuffToken],
    source_len: Offset,
    annotations: &StringAnnotations,
    selection: TokenSelection,
    out: &mut Vec<SyntaxToken>,
) {
    let mut emitter = TokenEmitter::new(selection, out);
    if annotations.main_roots.is_empty() {
        if emitter.wants_ws == Flag::Raised {
            let mut cur = Offset::from(0_u32);
            for tok in parsed_tokens {
                let start = Offset::from(tok.start().to_u32());
                let tok_end = Offset::from(tok.end().to_u32());
                emitter.push_gap_if_selected(cur, start);
                emitter.emit_token_if_selected(
                    tok.kind(),
                    ByteSpan {
                        start,
                        end: tok_end,
                    },
                );
                cur = cur.max(tok_end);
            }
            emitter.push_gap_if_selected(cur, source_len);
        } else {
            for tok in parsed_tokens {
                emitter.emit_token_if_selected(
                    tok.kind(),
                    ByteSpan {
                        start: Offset::from(tok.start().to_u32()),
                        end: Offset::from(tok.end().to_u32()),
                    },
                );
            }
        }
        return;
    }
    let root = AnnEmitFrame {
        origin: EmitOrigin::MainFile,
        tokens: FrameTokens::Ruff(parsed_tokens),
        tok_pos: TokIdx(0_usize),
        expr_start: Offset::from(0_u32),
        expr_end: source_len,
        cur: Offset::from(0_u32),
        out_start: SlicePos(emitter.out.len()),
        decoded_outer: DecodedSpan::Direct,
        child_anns: annotations.main_roots.as_slice(),
        ann_pos: AnnIdx(0_usize),
    };
    emitter.emit_frames(root, annotations);
}
