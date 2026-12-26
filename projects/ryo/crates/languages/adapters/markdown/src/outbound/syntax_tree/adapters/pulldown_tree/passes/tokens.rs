//! Lexical token emission and O(T) per-owner bucketing for `pulldown_tree`.

use super::super::schemas;
use super::super::types::{
    MdNode, MdSource, MdStorage, NodeLink, OwnedToken, SourcePos, TokenIndex, TokenRange,
};
use crate::domain::extras::types::Extra;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types::{self as syntax_types, Kind};
use crate::domain::tokens::types::Token;
use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, SyntaxToken, TokenSignificance};
use ryo_language::{ByteSpan, FieldCode, Flag, Offset};

/// Parameters for line-by-line lexical token emission over a verbatim block range.
#[derive(Clone, Copy)]
pub(in super::super) struct LineEmitSpec<'a> {
    /// Owning block node handle.
    pub owner: MdNode,
    /// Borrowed BOM-stripped source.
    pub source: MdSource<'a>,
    /// Leading BOM byte shift.
    pub bom: Offset,
    /// Inclusive body start offset in `source`.
    pub start: SourcePos,
    /// Exclusive body end offset in `source`.
    pub end: SourcePos,
    /// Token kind to emit for each line.
    pub kind: Token,
}

/// Parameters for emitting `>` blockquote markers and trailing horizontal spaces on each line.
#[derive(Clone, Copy)]
pub(in super::super) struct BlockquoteEmitSpec<'a> {
    /// Owning `Blockquote` node handle.
    pub owner: MdNode,
    /// Borrowed BOM-stripped source.
    pub source: MdSource<'a>,
    /// Leading BOM byte shift.
    pub bom: Offset,
    /// Inclusive blockquote start offset in `source`.
    pub start: SourcePos,
    /// Exclusive blockquote end offset in `source`.
    pub end: SourcePos,
    /// 1-based nesting depth of this blockquote.
    pub depth: usize,
}

/// Push one lexical token into `storage.raw_tokens` and mark its kind in `token_kinds`.
#[inline]
pub(in super::super) fn push_token(
    storage: &mut MdStorage,
    token_kinds: &mut KindMask,
    owner: MdNode,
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

/// Emit one token per line inside `[spec.start, spec.end)`.
pub(in super::super) fn emit_lines_as(
    storage: &mut MdStorage,
    token_kinds: &mut KindMask,
    spec: LineEmitSpec<'_>,
) {
    let bytes = spec.source.0.as_bytes();
    let end = spec.end.0.min(bytes.len());
    let mut pos = spec.start.0.min(end);
    while pos < end {
        let line_start = pos;
        while pos < end && bytes.get(pos) != Some(&b'\n') {
            pos += 1_usize;
        }
        let line_end = if pos > line_start && bytes.get(pos.saturating_sub(1_usize)) == Some(&b'\r')
        {
            pos.saturating_sub(1_usize)
        } else {
            pos
        };
        push_token(
            storage,
            token_kinds,
            spec.owner,
            Kind::Token(spec.kind),
            FieldCode::NO_FIELD,
            schemas::file_span(spec.bom, SourcePos(line_start), SourcePos(line_end)),
            TokenSignificance::Significant,
        );
        if pos < end && bytes.get(pos) == Some(&b'\n') {
            pos += 1_usize;
        }
    }
}

/// Emit `BlockquoteMarker` (`>`) and immediately following `Extra::Whitespace` tokens on each line.
pub(in super::super) fn emit_blockquote_markers(
    storage: &mut MdStorage,
    token_kinds: &mut KindMask,
    spec: BlockquoteEmitSpec<'_>,
) {
    let bytes = spec.source.0.as_bytes();
    let end = spec.end.0.min(bytes.len());
    let mut pos = spec.start.0.min(end);
    while pos < end {
        let line_start = pos;
        while pos < end && bytes.get(pos) != Some(&b'\n') {
            pos += 1_usize;
        }
        let line_end = if pos > line_start && bytes.get(pos.saturating_sub(1_usize)) == Some(&b'\r')
        {
            pos.saturating_sub(1_usize)
        } else {
            pos
        };
        emit_blockquote_line_marker(storage, token_kinds, spec, line_start, line_end);
        if pos < end && bytes.get(pos) == Some(&b'\n') {
            pos += 1_usize;
        }
    }
}

/// Locate and emit the `spec.depth`-th `>` marker on `[line_start, line_end)`.
fn emit_blockquote_line_marker(
    storage: &mut MdStorage,
    token_kinds: &mut KindMask,
    spec: BlockquoteEmitSpec<'_>,
    line_start: usize,
    line_end: usize,
) {
    let bytes = spec.source.0.as_bytes();
    let mut cursor = line_start;
    let mut seen = 0_usize;
    while cursor < line_end {
        while cursor < line_end && matches!(bytes.get(cursor), Some(b' ' | b'\t')) {
            cursor += 1_usize;
        }
        if cursor < line_end && bytes.get(cursor) == Some(&b'>') {
            seen += 1_usize;
            let marker_pos = cursor;
            cursor += 1_usize;
            if seen == spec.depth {
                push_token(
                    storage,
                    token_kinds,
                    spec.owner,
                    Kind::Token(Token::BlockquoteMarker),
                    FieldCode::NO_FIELD,
                    schemas::file_span(
                        spec.bom,
                        SourcePos(marker_pos),
                        SourcePos(marker_pos.saturating_add(1_usize)),
                    ),
                    TokenSignificance::Significant,
                );
                let ws_start = cursor;
                while cursor < line_end && matches!(bytes.get(cursor), Some(b' ' | b'\t')) {
                    cursor += 1_usize;
                }
                if cursor > ws_start {
                    push_token(
                        storage,
                        token_kinds,
                        spec.owner,
                        Kind::Extra(Extra::Whitespace),
                        FieldCode::NO_FIELD,
                        schemas::file_span(spec.bom, SourcePos(ws_start), SourcePos(cursor)),
                        TokenSignificance::Trivia,
                    );
                }
                break;
            }
        } else {
            break;
        }
    }
}

/// Emit `Token::BlankLine` (trivia) for every blank line outside verbatim blocks.
pub(in super::super) fn emit_blank_lines(
    storage: &mut MdStorage,
    token_kinds: &mut KindMask,
    source: MdSource<'_>,
    bom: Offset,
) {
    let bytes = source.0.as_bytes();
    if bytes.is_empty() {
        return;
    }
    storage
        .verbatim_spans
        .sort_unstable_by_key(|span| (span.start.0, span.end.0));
    let bom_shift = usize::try_from(u32::from(bom)).unwrap_or(0_usize);
    let mut verb_idx = 0_usize;
    let mut pos = 0_usize;
    while pos < bytes.len() {
        let line_start = pos;
        while pos < bytes.len() && bytes.get(pos) != Some(&b'\n') {
            pos += 1_usize;
        }
        let line_end = if pos > line_start && bytes.get(pos.saturating_sub(1_usize)) == Some(&b'\r')
        {
            pos.saturating_sub(1_usize)
        } else {
            pos
        };
        let next_pos = if pos < bytes.len() && bytes.get(pos) == Some(&b'\n') {
            pos.saturating_add(1_usize)
        } else {
            pos
        };
        let is_blank = bytes
            .get(line_start..line_end)
            .is_some_and(|slice| slice.iter().all(|&byte| byte == b' ' || byte == b'\t'));
        if is_blank {
            while storage
                .verbatim_spans
                .get(verb_idx)
                .is_some_and(|span| span.end.0 <= line_start)
            {
                verb_idx += 1_usize;
            }
            let in_verbatim = storage
                .verbatim_spans
                .get(verb_idx)
                .is_some_and(|span| line_start >= span.start.0 && line_start < span.end.0);
            if !in_verbatim {
                let owner = deepest_container(storage, line_start, bom_shift);
                push_token(
                    storage,
                    token_kinds,
                    owner,
                    Kind::Token(Token::BlankLine),
                    FieldCode::NO_FIELD,
                    schemas::file_span(bom, SourcePos(line_start), SourcePos(line_end)),
                    TokenSignificance::Trivia,
                );
            }
        }
        pos = next_pos;
    }
}

/// Find the deepest container node covering `offset`.
fn deepest_container(storage: &MdStorage, offset: usize, bom_shift: usize) -> MdNode {
    let target = offset.saturating_add(bom_shift);
    let mut best = MdNode(0_u32);
    let mut current = MdNode(0_u32);
    while let Some(rec) = storage
        .nodes
        .get(usize::try_from(current.0).unwrap_or(usize::MAX))
    {
        let mut child_link = rec.first_child;
        let mut found = Flag::Lowered;
        while let NodeLink::Node(child) = child_link {
            let Some(child_rec) = storage
                .nodes
                .get(usize::try_from(child.0).unwrap_or(usize::MAX))
            else {
                break;
            };
            let c_start = usize::try_from(u32::from(child_rec.span.start)).unwrap_or(usize::MAX);
            let c_end = usize::try_from(u32::from(child_rec.span.end)).unwrap_or(0_usize);
            if target >= c_start
                && target <= c_end
                && matches!(
                    child_rec.kind,
                    Node::Blockquote | Node::List | Node::ListItem | Node::FootnoteDefinition
                )
            {
                best = child;
                current = child;
                found = Flag::Raised;
                break;
            }
            if c_start > target {
                break;
            }
            child_link = child_rec.next_sibling;
        }
        if found == Flag::Lowered {
            break;
        }
    }
    best
}

/// Group `storage.raw_tokens` contiguously by owning `MdNode` into `storage.tokens` in O(N + T).
pub(in super::super) fn bucket_tokens(storage: &mut MdStorage) {
    let node_count = storage.nodes.len();
    let tok_count = storage.raw_tokens.len();
    storage.tokens.clear();
    let Some(first_raw) = storage.raw_tokens.first().copied() else {
        return;
    };
    if node_count == 0_usize {
        return;
    }
    storage.token_buckets.clear();
    storage
        .token_buckets
        .resize(node_count.saturating_add(1_usize), TokenIndex(0_u32));
    for item in &storage.raw_tokens {
        let idx = usize::try_from(item.owner.0).unwrap_or(usize::MAX);
        if let Some(slot) = storage.token_buckets.get_mut(idx.saturating_add(1_usize)) {
            slot.0 = slot.0.saturating_add(1_u32);
        }
    }
    let mut running = 0_u32;
    for slot in &mut storage.token_buckets {
        running = running.saturating_add(slot.0);
        slot.0 = running;
    }
    for (idx, node) in storage.nodes.iter_mut().enumerate() {
        let start = storage
            .token_buckets
            .get(idx)
            .copied()
            .unwrap_or(TokenIndex(0_u32));
        let end = storage
            .token_buckets
            .get(idx.saturating_add(1_usize))
            .copied()
            .unwrap_or(start);
        node.tokens = TokenRange { start, end };
    }
    storage.tokens.resize(tok_count, first_raw.token);
    for item in &storage.raw_tokens {
        let idx = usize::try_from(item.owner.0).unwrap_or(usize::MAX);
        if let Some(cursor) = storage.token_buckets.get_mut(idx) {
            let dst = usize::try_from(cursor.0).unwrap_or(usize::MAX);
            if let Some(slot) = storage.tokens.get_mut(dst) {
                *slot = item.token;
            }
            cursor.0 = cursor.0.saturating_add(1_u32);
        }
    }
    for node in &storage.nodes {
        let start = usize::try_from(node.tokens.start.0).unwrap_or(0_usize);
        let end = usize::try_from(node.tokens.end.0).unwrap_or(0_usize);
        if end.saturating_sub(start) > 1_usize
            && let Some(slice) = storage.tokens.get_mut(start..end)
        {
            slice.sort_by_key(|tok| (tok.span.start, tok.span.end));
        }
    }
}
