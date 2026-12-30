//! Direct lexical token projection and lazy DOM comment collection over `HtmlArena`.

use super::super::constants::{
    COMMENT_CLOSE, COMMENT_OPEN, COMMENT_OPEN_SHORT, EMPTY_TEXT, RETAIN_SCRATCH_CAP,
};
use super::super::schemas;
use super::super::types::{
    ArenaNodeKind, DirectTokenScratch, HtmlArena, HtmlNode, NodeIdx, PackedTokenMeta, SourceText,
    TokenBuffer, UnpackedTokenMeta,
};
use super::arena_ops::{self, NONE_NODE};
use crate::domain::syntax::types::{self as syntax_types, Kind};
use ryo_language::walk::concepts::syntax_stream::schema::RawComment;
use ryo_language::walk::concepts::syntax_tree::schema::{SyntaxToken, TokenProbe, TokenSelection};
use ryo_language::{ByteSpan, FieldCode, Flag, Offset};

/// Stateful token emitter writing filtered tokens from a `TokenBuffer` into an output buffer.
struct TokenEmitter<'a> {
    /// Flat token buffer for the parsed document.
    tokens: &'a TokenBuffer,
    /// Selection filter controlling which tokens are emitted.
    selection: TokenSelection,
    /// Destination token sink.
    out: &'a mut Vec<SyntaxToken>,
}

impl TokenEmitter<'_> {
    /// Unpack one flat `SoA` token entry and push it into `self.out` when accepted by `self.selection`.
    #[inline]
    fn push_matching(&mut self, span: ByteSpan, packed: PackedTokenMeta) {
        let UnpackedTokenMeta {
            kind: tok_kind,
            significance,
        } = arena_ops::unpack_token_meta(packed);
        let kind = syntax_types::kind_bits(Kind::Token(tok_kind));
        if self.selection[TokenProbe {
            kind: kind,
            significance: significance,
        }] == Flag::Raised
        {
            self.out.push(SyntaxToken {
                kind,
                field: FieldCode::NO_FIELD,
                span,
                significance,
            });
        }
    }

    /// Binary-search and append tokens completely contained within `gap` matching `self.selection`.
    fn emit_in_gap(&mut self, gap: ByteSpan) {
        let first_idx = self
            .tokens
            .spans
            .partition_point(|span| span.end <= gap.start);
        let (Some(spans), Some(metas)) = (
            self.tokens.spans.get(first_idx..),
            self.tokens.meta.get(first_idx..),
        ) else {
            return;
        };
        for (&span, &packed) in spans.iter().zip(metas) {
            if span.start >= gap.end {
                break;
            }
            if span.start < gap.start || span.end > gap.end {
                continue;
            }
            self.push_matching(span, packed);
        }
    }
}

/// Co-borrowed output and scratch state for `direct_tokens`.
pub(in super::super) struct DirectTokenContext<'a> {
    /// Destination token output buffer.
    pub(in super::super) out: &'a mut Vec<SyntaxToken>,
    /// Reusable per-file child-span scratch buffers.
    pub(in super::super) scratch: &'a mut DirectTokenScratch,
}

impl DirectTokenContext<'_> {
    /// Collect direct lexical tokens owned by `node` (excluding tokens inside direct non-attribute children).
    pub(in super::super) fn emit_direct_tokens(
        &mut self,
        arena: &HtmlArena,
        node: HtmlNode,
        source_len: Offset,
        selection: TokenSelection,
    ) {
        let Ok(n_idx) = arena_ops::node_index(node.idx) else {
            return;
        };
        let Some(entry) = arena.nodes.get(n_idx.0) else {
            return;
        };
        let owner_span = schemas::node_span(entry, source_len);
        if owner_span.start >= owner_span.end {
            return;
        }
        self.collect_owned_child_spans(arena, node.idx);
        self.merge_sorted_spans();
        let mut emitter = TokenEmitter {
            tokens: &arena.tokens,
            selection,
            out: self.out,
        };

        // Emit tokens only in the disjoint gaps not covered by any direct child production.
        let mut cursor = owner_span.start;
        for hole in self.scratch.child_spans.iter() {
            if hole.end <= cursor {
                continue;
            }
            if hole.start >= owner_span.end {
                break;
            }
            if hole.start > cursor {
                emitter.emit_in_gap(ByteSpan {
                    start: cursor,
                    end: hole.start.min(owner_span.end),
                });
            }
            cursor = cursor.max(hole.end);
        }
        if cursor < owner_span.end {
            emitter.emit_in_gap(ByteSpan {
                start: cursor,
                end: owner_span.end,
            });
        }
    }

    /// Sort and coalesce overlapping or adjacent child spans in place into minimal disjoint intervals.
    fn merge_sorted_spans(&mut self) {
        let spans = &mut self.scratch.child_spans;
        if spans.len() <= 1_usize {
            return;
        }
        spans.sort_unstable_by_key(|span| (span.start, span.end));
        let mut write_idx = 0_usize;
        for read_idx in 1_usize..spans.len() {
            let Some(&span) = spans.get(read_idx) else {
                break;
            };
            let Some(last) = spans.get_mut(write_idx) else {
                break;
            };
            if span.start <= last.end {
                last.end = last.end.max(span.end);
            } else {
                write_idx += 1_usize;
                if let Some(slot) = spans.get_mut(write_idx) {
                    *slot = span;
                }
            }
        }
        spans.truncate(write_idx + 1_usize);
    }

    /// Collect spans of direct non-attribute child productions, recursing through implied zero-span nodes.
    fn collect_owned_child_spans(&mut self, arena: &HtmlArena, owner_idx: NodeIdx) {
        self.scratch.child_spans.clear();
        if self.scratch.child_spans.capacity() > RETAIN_SCRATCH_CAP {
            self.scratch.child_spans.shrink_to(RETAIN_SCRATCH_CAP);
        }
        self.scratch.pending.clear();
        if self.scratch.pending.capacity() > RETAIN_SCRATCH_CAP {
            self.scratch.pending.shrink_to(RETAIN_SCRATCH_CAP);
        }
        let Ok(o_idx) = arena_ops::node_index(owner_idx) else {
            return;
        };
        let Some(owner) = arena.nodes.get(o_idx.0) else {
            return;
        };
        if !matches!(
            owner.kind,
            ArenaNodeKind::Document | ArenaNodeKind::Element | ArenaNodeKind::DocumentFragment
        ) {
            return;
        }
        if owner.first_child != NONE_NODE {
            self.scratch.pending.push(owner.first_child);
        }
        while let Some(child_idx) = self.scratch.pending.pop() {
            let Ok(c_idx) = arena_ops::node_index(child_idx) else {
                continue;
            };
            let Some(child) = arena.nodes.get(c_idx.0) else {
                continue;
            };
            if child.next_sibling != NONE_NODE {
                self.scratch.pending.push(child.next_sibling);
            }
            if child.kind == ArenaNodeKind::Attribute {
                continue;
            }
            if child.span.start < child.span.end {
                self.scratch.child_spans.push(child.span);
            } else if matches!(
                child.kind,
                ArenaNodeKind::Element | ArenaNodeKind::DocumentFragment
            ) && child.first_child != NONE_NODE
            {
                self.scratch.pending.push(child.first_child);
            } else {
                // Zero-span leaf carries no covered byte interval.
            }
        }
    }
}

/// Binary-search and append all tokens contained in `span` matching `selection` in `O(log T + k)`.
pub(in super::super) fn span_tokens(
    tokens: &TokenBuffer,
    span: ByteSpan,
    selection: TokenSelection,
    out: &mut Vec<SyntaxToken>,
) {
    if span.start >= span.end {
        return;
    }
    let mut emitter = TokenEmitter {
        tokens,
        selection,
        out,
    };
    emitter.emit_in_gap(span);
}

/// Append all tokens in `tokens` matching `selection` in `O(T)` without walking the DOM.
pub(in super::super) fn file_tokens(
    tokens: &TokenBuffer,
    selection: TokenSelection,
    out: &mut Vec<SyntaxToken>,
) {
    let mut emitter = TokenEmitter {
        tokens,
        selection,
        out,
    };
    for (&span, &packed) in tokens.spans.iter().zip(&tokens.meta) {
        emitter.push_matching(span, packed);
    }
}

/// Lazily collect all HTML comments from `HtmlArena` in byte order.
pub(in super::super) fn collect_comments(
    arena: &HtmlArena,
    source: SourceText<'_>,
    bom: Offset,
) -> Box<[RawComment]> {
    let mut out = Vec::with_capacity(8_usize);
    for entry in &arena.nodes {
        if entry.kind == ArenaNodeKind::Comment && entry.span.start < entry.span.end {
            out.push(raw_comment(entry.span, source, bom));
        }
    }
    out.sort_unstable_by_key(|comment| (comment.span.start, comment.span.end));
    out.into_boxed_slice()
}

/// Compute exact delimiter-stripped comment body span for one HTML comment node.
fn raw_comment(span: ByteSpan, source: SourceText<'_>, bom: Offset) -> RawComment {
    let shift = schemas::u32_to_usize(u32::from(bom));
    let start_local = schemas::u32_to_usize(u32::from(span.start)).saturating_sub(shift);
    let end_local = schemas::u32_to_usize(u32::from(span.end)).saturating_sub(shift);
    let raw = if let Some(slice) = source.0.get(start_local..end_local) {
        slice
    } else {
        EMPTY_TEXT
    };
    let prefix_len: u32 = if raw.starts_with(COMMENT_OPEN) {
        4_u32
    } else if raw.starts_with(COMMENT_OPEN_SHORT) {
        2_u32
    } else {
        0_u32
    };
    let prefix_usize = schemas::u32_to_usize(prefix_len);
    let suffix_len: u32 = if raw.len() >= prefix_usize + 3_usize && raw.ends_with(COMMENT_CLOSE) {
        3_u32
    } else {
        u32::from(raw.len() > prefix_usize && raw.ends_with('>'))
    };
    let body_start = Offset::from(
        u32::from(span.start)
            .saturating_add(prefix_len)
            .min(u32::from(span.end)),
    );
    let body_end = Offset::from(
        u32::from(span.end)
            .saturating_sub(suffix_len)
            .max(u32::from(body_start)),
    );
    RawComment {
        span,
        body: ByteSpan {
            start: body_start,
            end: body_end,
        },
    }
}
