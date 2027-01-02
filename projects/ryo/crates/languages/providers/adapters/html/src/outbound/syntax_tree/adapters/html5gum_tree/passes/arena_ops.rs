//! Arena, `NodeIdx`, `TextRef`, `HtmlQuirksKind`, and `TokenBuffer` operations for `html5gum_tree`.

use super::super::constants::{
    MODE_LIMITED_QUIRKS, MODE_NO_QUIRKS, MODE_QUIRKS, NODE_IDX_NONE, RETAIN_DIAG_CAP,
    RETAIN_NODE_CAP, RETAIN_SLAB_BYTES, RETAIN_TOKEN_CAP, SLAB_TAG_BIT,
};
use super::super::schemas;
use super::super::types::{
    ArenaNode, FactMiss, HtmlArena, HtmlBytePos, HtmlQuirksKind, HtmlSlabStart, HtmlSlice,
    HtmlTextBuffer, NodeIdx, NodeSlot, PackedTokenMeta, SourceText, TaggedLen, TextRef,
    TokenBuffer, UnpackedTokenMeta,
};
use crate::domain::tokens::types::Token;
use ryo_language::walk::concepts::syntax_tree::schema::{TokenSignificance, UNSUPPORTED_TOKEN_KIND_MASKS};
use ryo_language::{ByteSpan, Flag};

/// Sentinel `NodeIdx` denoting no node.
pub(in super::super) const NONE_NODE: NodeIdx = NodeIdx(NODE_IDX_NONE);

/// Empty string reference.
pub(in super::super) const EMPTY_TEXT_REF: TextRef = TextRef {
    start: HtmlSlabStart(0_u32),
    len_tagged: TaggedLen(0_u32),
};

/// Absent text reference sentinel.
pub(in super::super) const ABSENT_TEXT_REF: TextRef = TextRef {
    start: HtmlSlabStart(u32::MAX),
    len_tagged: TaggedLen(u32::MAX),
};

/// Convert `NodeIdx` to a `NodeSlot` slice index, returning `Err(FactMiss::Inapplicable)` when absent.
#[inline]
pub(in super::super) fn node_index(idx: NodeIdx) -> Result<NodeSlot, FactMiss> {
    if idx.0 == NODE_IDX_NONE {
        Err(FactMiss::Inapplicable)
    } else {
        Ok(NodeSlot(schemas::u32_to_usize(idx.0)))
    }
}

/// Construct a zero-copy `TextRef` pointing into `source`.
#[inline]
pub(in super::super) const fn text_from_source(start: HtmlSlabStart, len: TaggedLen) -> TextRef {
    TextRef {
        start,
        len_tagged: TaggedLen(len.0 & !SLAB_TAG_BIT),
    }
}

/// Construct a `TextRef` pointing into `HtmlArena::slab`.
#[inline]
pub(in super::super) const fn text_from_slab(start: HtmlSlabStart, len: TaggedLen) -> TextRef {
    TextRef {
        start,
        len_tagged: TaggedLen((len.0 & !SLAB_TAG_BIT) | SLAB_TAG_BIT),
    }
}

/// Whether `text_ref` carries a present string value.
#[inline]
pub(in super::super) const fn text_is_present(text_ref: TextRef) -> Flag {
    if text_ref.start.0 != u32::MAX || text_ref.len_tagged.0 != u32::MAX {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Resolve `text_ref` against `(source, slab)`.
#[inline]
pub(in super::super) fn resolve_text<'a>(
    text_ref: TextRef,
    source: SourceText<'a>,
    slab: &'a HtmlTextBuffer,
) -> Result<HtmlSlice<'a>, FactMiss> {
    if text_is_present(text_ref) == Flag::Lowered {
        return Err(FactMiss::Inapplicable);
    }
    let in_slab = (text_ref.len_tagged.0 & SLAB_TAG_BIT) != 0_u32;
    let len = schemas::u32_to_usize(text_ref.len_tagged.0 & !SLAB_TAG_BIT);
    let start = schemas::u32_to_usize(text_ref.start.0);
    let end = start.saturating_add(len);
    let backing = if in_slab { slab.0.as_str() } else { source.0 };
    match backing.get(start..end) {
        Some(slice) => Ok(HtmlSlice(slice)),
        None => Err(FactMiss::Inapplicable),
    }
}

/// Canonical string name for an `HtmlQuirksKind`.
#[inline]
pub(in super::super) const fn quirks_kind_str(quirks: HtmlQuirksKind) -> HtmlSlice<'static> {
    match quirks {
        HtmlQuirksKind::NoQuirks => HtmlSlice(MODE_NO_QUIRKS),
        HtmlQuirksKind::LimitedQuirks => HtmlSlice(MODE_LIMITED_QUIRKS),
        HtmlQuirksKind::Quirks => HtmlSlice(MODE_QUIRKS),
    }
}

/// Pack a `Token` kind and `TokenSignificance` into a single byte.
#[inline]
pub(in super::super) const fn pack_token_meta(
    kind: Token,
    significance: TokenSignificance,
) -> PackedTokenMeta {
    let kind_code = match kind {
        Token::Doctype => 0_u8,
        Token::StartTag => 1_u8,
        Token::EndTag => 2_u8,
        Token::Comment => 3_u8,
        Token::Characters => 4_u8,
        Token::ErrorLex => 5_u8,
    };
    let sig_bit = match significance {
        TokenSignificance::Trivia => 0_u8,
        TokenSignificance::Significant => 1_u8,
    };
    PackedTokenMeta((kind_code << 1_u32) | sig_bit)
}

/// Unpack a single metadata byte into `UnpackedTokenMeta`.
#[inline]
pub(in super::super) const fn unpack_token_meta(packed: PackedTokenMeta) -> UnpackedTokenMeta {
    let code = packed.0 >> 1_u32;
    let kind = if code == 0_u8 {
        Token::Doctype
    } else if code == 1_u8 {
        Token::StartTag
    } else if code == 2_u8 {
        Token::EndTag
    } else if code == 3_u8 {
        Token::Comment
    } else if code == 4_u8 {
        Token::Characters
    } else {
        Token::ErrorLex
    };
    let significance = if (packed.0 & 1_u8) != 0_u8 {
        TokenSignificance::Significant
    } else {
        TokenSignificance::Trivia
    };
    UnpackedTokenMeta { kind, significance }
}

/// Append one token span and its packed metadata into `tokens`.
#[inline]
pub(in super::super) fn push_token(
    tokens: &mut TokenBuffer,
    kind: Token,
    span: ByteSpan,
    significance: TokenSignificance,
) {
    tokens.spans.push(span);
    tokens.meta.push(pack_token_meta(kind, significance));
}

/// Clear recorded tokens and release oversized backing buffers above `RETAIN_TOKEN_CAP`.
pub(in super::super) fn clear_tokens(tokens: &mut TokenBuffer) {
    tokens.spans.clear();
    tokens.meta.clear();
    if tokens.spans.capacity() > RETAIN_TOKEN_CAP {
        tokens.spans.shrink_to(RETAIN_TOKEN_CAP);
    }
    if tokens.meta.capacity() > RETAIN_TOKEN_CAP {
        tokens.meta.shrink_to(RETAIN_TOKEN_CAP);
    }
}

/// Construct an empty reusable `HtmlArena` with zero initial heap allocations.
pub(in super::super) const fn empty_arena() -> HtmlArena {
    HtmlArena {
        nodes: Vec::new(),
        slab: HtmlTextBuffer(String::new()),
        mode: HtmlQuirksKind::Quirks,
        diagnostics: Vec::new(),
        tokens: TokenBuffer {
            spans: Vec::new(),
            meta: Vec::new(),
        },
        token_masks: UNSUPPORTED_TOKEN_KIND_MASKS,
    }
}

/// Clear all per-file data in `arena` and trim oversized backing buffers to bounded caps.
pub(in super::super) fn clear_and_trim_arena(arena: &mut HtmlArena) {
    arena.nodes.clear();
    if arena.nodes.capacity() > RETAIN_NODE_CAP {
        arena.nodes.shrink_to(RETAIN_NODE_CAP);
    }
    arena.slab.0.clear();
    if arena.slab.0.capacity() > RETAIN_SLAB_BYTES {
        arena.slab.0.shrink_to(RETAIN_SLAB_BYTES);
    }
    arena.mode = HtmlQuirksKind::Quirks;
    arena.diagnostics.clear();
    if arena.diagnostics.capacity() > RETAIN_DIAG_CAP {
        arena.diagnostics.shrink_to(RETAIN_DIAG_CAP);
    }
    clear_tokens(&mut arena.tokens);
    arena.token_masks = UNSUPPORTED_TOKEN_KIND_MASKS;
}

/// Append a node to `arena` and return its dense index.
#[inline]
pub(in super::super) fn push_node(
    arena: &mut HtmlArena,
    node: ArenaNode,
) -> Result<NodeIdx, FactMiss> {
    let idx = u32::try_from(arena.nodes.len()).map_err(|err| {
        debug_assert!(!err.to_string().is_empty(), "node count exceeds u32");
        FactMiss::Overflow
    })?;
    if idx == NODE_IDX_NONE {
        return Err(FactMiss::Overflow);
    }
    arena.nodes.push(node);
    Ok(NodeIdx(idx))
}

/// Append `child` as the last child of `parent` in O(1).
#[inline]
pub(in super::super) fn append_child(arena: &mut HtmlArena, parent: NodeIdx, child: NodeIdx) {
    let Ok(p_idx) = node_index(parent) else {
        return;
    };
    let Some(prev_last) = arena.nodes.get(p_idx.0).map(|node| node.last_child) else {
        return;
    };
    if prev_last == NONE_NODE {
        if let Some(p_node) = arena.nodes.get_mut(p_idx.0) {
            p_node.first_child = child;
            p_node.last_child = child;
        }
    } else {
        if let Ok(prev_idx) = node_index(prev_last)
            && let Some(prev_node) = arena.nodes.get_mut(prev_idx.0)
        {
            prev_node.next_sibling = child;
        }
        if let Some(p_node) = arena.nodes.get_mut(p_idx.0) {
            p_node.last_child = child;
        }
    }
}

/// Copy `text` into `arena.slab` and return its `TextRef`.
#[inline]
pub(in super::super) fn intern_slab(arena: &mut HtmlArena, text: HtmlSlice<'_>) -> TextRef {
    if text.0.is_empty() {
        return EMPTY_TEXT_REF;
    }
    let Ok(start) = u32::try_from(arena.slab.0.len()) else {
        return EMPTY_TEXT_REF;
    };
    let Ok(len) = u32::try_from(text.0.len()) else {
        return EMPTY_TEXT_REF;
    };
    if len >= SLAB_TAG_BIT {
        return EMPTY_TEXT_REF;
    }
    arena.slab.0.push_str(text.0);
    text_from_slab(HtmlSlabStart(start), TaggedLen(len))
}

/// Store `decoded` zero-copy from `source` when identical to `raw_slice`, otherwise in `slab`.
#[inline]
pub(in super::super) fn store_text(
    arena: &mut HtmlArena,
    source: SourceText<'_>,
    raw_start: HtmlBytePos,
    raw_end: HtmlBytePos,
    decoded: HtmlSlice<'_>,
) -> TextRef {
    if decoded.0.is_empty() {
        return EMPTY_TEXT_REF;
    }
    if let Some(raw) = source.0.get(raw_start.0..raw_end.0)
        && raw == decoded.0
        && let (Ok(start), Ok(len)) = (u32::try_from(raw_start.0), u32::try_from(raw.len()))
        && len < SLAB_TAG_BIT
    {
        return text_from_source(HtmlSlabStart(start), TaggedLen(len));
    }
    intern_slab(arena, decoded)
}
