//! Pre-parse literal screening over pushed shapes and Aho-Corasick / SIMD Teddy chunk building.

use super::{classify, screening_facts, screening_policy};
use crate::direct_match::concepts::compiler_screening::constants::CHUNK_SIZE;
use crate::direct_match::concepts::compiler_screening::schema::{
    CiChunks, LiteralScreenBuf, PreparedChunk, ShapeScreenBuf, SubStateBase,
};
use crate::direct_match::concepts::compiler_screening::types::ChunkItem;
use crate::direct_match::concepts::compiler_shape::types::{
    ByteBox, CompilerBytes, MaskWord, WordSlice,
};
use crate::direct_match::concepts::program_ir::schema::{CompiledEdge, CompiledShape};
use crate::direct_match::concepts::screen_ir::schema::{
    ChunkSlot, CiLiteralChunk, LiteralChunk, ScreenId,
};
use crate::direct_match::concepts::vm_ir::schema::OpSpellingFilter;
use crate::direct_match::concepts::vm_search::schema::{
    ByteNeedles, CompiledAsciiCiMultiNeedle, CompiledByteFinder, CompiledMultiNeedle,
    MULTI_NEEDLE_SUB_WIDTH, SearchBuildError, SingleNeedleBytes,
};
use crate::direct_match::errors::DirectCompileError;
use aho_corasick::packed::{
    Config as PackedConfig, MatchKind as PackedMatchKind, Searcher as PackedSearcher,
};
use ryo_language::{Count, Flag, SyntaxProperty};
use ryo_relations::description::types::{
    BindingTargetSource, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
};

/// Extracts local pre-parse literal and regex screens directly attached to `shape`.
pub(super) fn screen_shape_local(
    shape: &CompiledShape,
    capabilities: ProviderCapabilities,
    buf: &mut ShapeScreenBuf<'_>,
) {
    for set in &shape.source_one_of {
        let mut lit_buf = LiteralScreenBuf {
            needles: buf.needles,
            groups: buf.groups,
        };
        screening_policy::screen_words(WordSlice(set), &mut lit_buf);
    }
    if let OpSpellingFilter::OneOf(set) = &shape.op_spellings {
        let mut lit_buf = LiteralScreenBuf {
            needles: buf.needles,
            groups: buf.groups,
        };
        screening_policy::screen_words(WordSlice(set), &mut lit_buf);
    }
    screening_facts::screen_shape_matches(&shape.matches, buf);
    for ft in &shape.fact_tests {
        if ft.property == SyntaxProperty::BindingTarget
            && capabilities.binding_target_source == BindingTargetSource::Verbatim
            && capabilities.static_name_raw_bytes
                == RawNameNormalization::VerbatimOrBackslashEscaped
        {
            let mut lit_buf = LiteralScreenBuf {
                needles: buf.needles,
                groups: buf.groups,
            };
            screening_facts::screen_binding_target_fact(ft, &mut lit_buf);
        } else if ft.property == SyntaxProperty::StringDecoded
            && capabilities.string_decoded_source == StringDecodedSource::LocalSpan
        {
            let mut lit_buf = LiteralScreenBuf {
                needles: buf.needles,
                groups: buf.groups,
            };
            screening_facts::screen_string_decoded_fact(
                ft,
                capabilities.escape_introducers,
                &mut lit_buf,
            );
        } else if ft.property == SyntaxProperty::StaticName
            && capabilities.static_name_raw_bytes
                == RawNameNormalization::VerbatimOrBackslashEscaped
        {
            screening_facts::screen_static_name_fact(ft, buf);
        } else {
            // Other properties (including synthesized QualifiedName, alias-resolved StringDecoded,
            // normalized StaticName, or synthetic BindingTarget providers) do not yield sound raw-source screens.
        }
    }
}

/// Iteratively walks a compiled shape's positive edges and extracts pre-parse literal and regex screens.
pub(super) fn screen_pushed_shape(
    root: &CompiledShape,
    capabilities: ProviderCapabilities,
    buf: &mut ShapeScreenBuf<'_>,
) {
    screen_shape_local(root, capabilities, buf);
    let mut stack: Vec<&[CompiledEdge]> = Vec::with_capacity(8);
    if !root.edges.is_empty() {
        stack.push(&root.edges);
    }
    while let Some(edges) = stack.pop() {
        let Some((edge, rest)) = edges.split_first() else {
            continue;
        };
        if !rest.is_empty() {
            stack.push(rest);
        }
        if classify::pos_seal(edge.seal) == Flag::Raised {
            screen_shape_local(&edge.target, capabilities, buf);
            if !edge.target.edges.is_empty() {
                stack.push(&edge.target.edges);
            }
        }
    }
}

/// Sorts chunk items and builds the pattern and ID arrays without compiling the automaton.
fn prepare_chunk<'a>(items: &[ChunkItem<'a>]) -> PreparedChunk<'a> {
    let mut sorted: Vec<ChunkItem<'a>> = items.iter().copied().collect();
    sorted.sort_unstable_by(|lhs, rhs| {
        rhs.bytes
            .0
            .len()
            .cmp(&lhs.bytes.0.len())
            .then_with(|| lhs.bytes.0.cmp(rhs.bytes.0))
            .then_with(|| lhs.id.0.cmp(&rhs.id.0))
    });
    let max_pat_len = match sorted.first() {
        Some(first) => Count(first.bytes.0.len()),
        None => Count(0),
    };
    let pats: Vec<CompilerBytes<'a>> = sorted.iter().map(|it| it.bytes).collect();
    let ids: Vec<ScreenId> = sorted.iter().map(|it| it.id).collect();
    let local_all = if pats.len() >= 64 {
        MaskWord(u64::MAX)
    } else {
        MaskWord((1_u64 << pats.len()) - 1)
    };
    PreparedChunk {
        pats,
        local_all,
        max_pat_len,
        ids: ids.into_boxed_slice(),
    }
}

/// Compile a 2-level SIMD Teddy multi-needle index with per-needle `memmem` finders.
pub(super) fn build_multi_needle(
    input: ByteNeedles<'_>,
) -> Result<CompiledMultiNeedle, SearchBuildError> {
    let patterns = input.0;
    let Some(teddy) = PackedConfig::new()
        .match_kind(PackedMatchKind::LeftmostFirst)
        .builder()
        .extend(patterns)
        .build()
    else {
        return Err(SearchBuildError::MultiNeedle);
    };
    let sub_teddies: Box<[PackedSearcher]> = if patterns.len() > MULTI_NEEDLE_SUB_WIDTH {
        let mut built = Vec::with_capacity(patterns.len().div_ceil(MULTI_NEEDLE_SUB_WIDTH));
        for group in patterns.chunks(MULTI_NEEDLE_SUB_WIDTH) {
            let Some(sub) = PackedConfig::new()
                .match_kind(PackedMatchKind::LeftmostFirst)
                .builder()
                .extend(group)
                .build()
            else {
                return Err(SearchBuildError::MultiNeedle);
            };
            built.push(sub);
        }
        built.into_boxed_slice()
    } else {
        Box::new([])
    };
    let finders: Box<[CompiledByteFinder]> = patterns
        .iter()
        .map(|pat| CompiledByteFinder::from(SingleNeedleBytes(pat)))
        .collect();
    Ok(CompiledMultiNeedle {
        teddy,
        sub_teddies,
        finders,
    })
}

/// Builds a case-sensitive 2-level SIMD Teddy + per-needle `Finder` multi-needle chunk.
pub(super) fn build_chunk_exact(
    items: &[ChunkItem<'_>],
    sub_state_base: SubStateBase,
) -> Result<LiteralChunk, DirectCompileError> {
    let prep = prepare_chunk(items);
    let raw_pats: Vec<&[u8]> = prep.pats.iter().map(|pat| pat.0).collect();
    let ac = match build_multi_needle(ByteNeedles(&raw_pats)) {
        Ok(ac) => ac,
        Err(..) => return Err(DirectCompileError::LiteralAutomaton),
    };
    Ok(LiteralChunk {
        ac,
        sub_state_base: sub_state_base.0,
        ids: prep.ids,
    })
}

/// Builds an ASCII case-insensitive standard Aho-Corasick multi-needle chunk for overlapping scans.
fn build_chunk_ci(items: &[ChunkItem<'_>]) -> Result<CiLiteralChunk, DirectCompileError> {
    let prep = prepare_chunk(items);
    let raw_pats: Vec<&[u8]> = prep.pats.iter().map(|pat| pat.0).collect();
    let ac = match CompiledAsciiCiMultiNeedle::try_from(ByteNeedles(&raw_pats)) {
        Ok(ac) => ac,
        Err(..) => return Err(DirectCompileError::LiteralAutomaton),
    };
    Ok(CiLiteralChunk {
        ac,
        local_all: prep.local_all.0,
        max_pat_len: prep.max_pat_len.0,
        ids: prep.ids,
    })
}

/// Chunks case-insensitive ASCII words into Aho-Corasick automata and maps each word to its chunk.
pub(super) fn build_ci_chunks(words: &[ByteBox]) -> Result<CiChunks, DirectCompileError> {
    if words.is_empty() {
        return Ok(CiChunks {
            chunks: Box::new([]),
            word_chunk: Box::new([]),
        });
    }
    let mut items: Vec<ChunkItem<'_>> = words
        .iter()
        .enumerate()
        .map(|(idx, word)| ChunkItem {
            bytes: CompilerBytes(word.0.as_ref()),
            id: ScreenId(idx),
        })
        .collect();
    items.sort_unstable_by(|lhs, rhs| {
        let lhs_long = lhs.bytes.0.len() >= 6;
        let rhs_long = rhs.bytes.0.len() >= 6;
        rhs_long
            .cmp(&lhs_long)
            .then_with(|| rhs.bytes.0.len().cmp(&lhs.bytes.0.len()))
            .then_with(|| lhs.bytes.0.cmp(rhs.bytes.0))
            .then_with(|| lhs.id.0.cmp(&rhs.id.0))
    });
    let mut word_chunk = vec![ChunkSlot::Absent; words.len()];
    for (item_idx, it) in items.iter().enumerate() {
        let cidx_u16 = match u16::try_from(item_idx / CHUNK_SIZE) {
            Ok(val) => val,
            Err(..) => return Err(DirectCompileError::LiteralAutomaton),
        };
        if let Some(slot) = word_chunk.get_mut(it.id.0) {
            *slot = ChunkSlot::At(cidx_u16);
        }
    }
    let chunks: Box<[CiLiteralChunk]> = items
        .chunks(CHUNK_SIZE)
        .map(build_chunk_ci)
        .collect::<Result<Box<[_]>, _>>()?;
    Ok(CiChunks {
        chunks,
        word_chunk: word_chunk.into_boxed_slice(),
    })
}
