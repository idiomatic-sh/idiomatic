//! Pre-parse literal screening, Aho-Corasick chunking, and screen compaction.

mod compact;
mod facts;

pub(super) use self::compact::{
    AllScreenedPack, UnscreenedPack, compact_literal_screen, is_group_allowed_unscreened,
};

use super::super::constants::CHUNK_SIZE;
use super::super::types::{
    ByteBox, ByteSliceRef, ChunkItem, NeedleInterner, RegexScreenSpec, WordSlice,
};
use super::classify;
use crate::direct_match::concepts::vm_ir::schema::OpSpellingFilter;
use crate::direct_match::concepts::vm_ir::search::{
    CompiledAsciiCiMultiNeedle, CompiledMultiNeedle,
};
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::internal::{
    ChunkSlot, CiLiteralChunk, CompiledEdge, CompiledShape, LiteralChunk, ScreenId,
};
use ryo_language::{Flag, SyntaxProperty};
use ryo_relations::description::types::{
    BindingTargetSource, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
};

/// Returns whether a byte sequence is selective enough for pre-parse literal screening.
fn is_high_value_screen_word(bytes: ByteSliceRef<'_>) -> Flag {
    let mut has_upper = false;
    let mut has_punct = false;
    for &byte in bytes.0 {
        if byte.is_ascii_uppercase() {
            has_upper = true;
        }
        if matches!(byte, b'_' | b'$' | b'<' | b'/' | b'\\' | b'-' | b'(') {
            has_punct = true;
        } else if !byte.is_ascii_alphanumeric() && !matches!(byte, b'.' | b':' | b')' | b'@') {
            return Flag::Lowered;
        } else {
            // Allowed non-punct alphanumeric or delimiter character.
        }
    }
    let ok_len = bytes.0.len() >= 4
        || (bytes.0.len() == 3 && has_upper)
        || (bytes.0.len() >= 2 && has_punct);
    if ok_len { Flag::Raised } else { Flag::Lowered }
}

/// Returns whether `byte` is a rare non-alphanumeric ASCII punctuation byte safe for `StringDecoded` screening.
const fn is_rare_decoded_byte(byte: u8) -> Flag {
    if matches!(
        byte,
        b'<' | b'>' | b'(' | b')' | b'$' | b'@' | b'#' | b'!' | b'?' | b'~' | b'^' | b'`' | b'|'
    ) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Mutable literal-screen sink bundling the pack needle interner and clause literal-group buffer.
pub(super) struct LiteralScreenSink<'a> {
    /// Pack-wide literal needle interning table.
    pub(super) needles: &'a mut NeedleInterner,
    /// Per-clause literal screen groups buffer.
    pub(super) groups: &'a mut Vec<Box<[ScreenId]>>,
}

impl LiteralScreenSink<'_> {
    /// Screens a small disjunction of candidate words if every word is high-value.
    pub(super) fn screen_words(&mut self, words: WordSlice<'_>) {
        if words.0.is_empty() || words.0.len() > 8 {
            return;
        }
        for bytes in words.0 {
            if is_high_value_screen_word(ByteSliceRef(bytes.as_ref())) == Flag::Lowered {
                return;
            }
        }
        self.push_group(words);
    }

    /// Interns each word in `words` into `self.needles` and appends the deduplicated ID group.
    pub(super) fn push_group(&mut self, words: WordSlice<'_>) {
        let group: Box<[ScreenId]> = words
            .0
            .iter()
            .map(|bytes| {
                if let Some(&id) = self.needles.index.get(bytes.as_ref()) {
                    id
                } else {
                    let id = ScreenId(self.needles.items.len());
                    self.needles.items.push(ByteBox(bytes.clone()));
                    let prev = self.needles.index.insert(bytes.clone(), id);
                    debug_assert!(
                        prev.is_none(),
                        "needle index must not overwrite an existing interned ScreenId"
                    );
                    id
                }
            })
            .collect();
        for existing in self.groups.iter() {
            if existing.as_ref() == group.as_ref() {
                return;
            }
        }
        self.groups.push(group);
    }
}

/// Mutable literal-and-regex screen sink bundling pack tables and clause screen ID buffers.
pub(super) struct ShapeScreenSink<'a> {
    /// Pack-wide literal needle interning table.
    pub(super) needles: &'a mut NeedleInterner,
    /// Per-clause literal screen groups buffer.
    pub(super) groups: &'a mut Vec<Box<[ScreenId]>>,
    /// Pack-wide regex/CI screen specification table.
    pub(super) regexes: &'a mut Vec<RegexScreenSpec>,
    /// Per-clause regex screen IDs buffer.
    pub(super) regex_ids: &'a mut Vec<ScreenId>,
}

impl ShapeScreenSink<'_> {
    /// Borrows the literal-screen projection of this sink.
    pub(super) fn literals(&mut self) -> LiteralScreenSink<'_> {
        LiteralScreenSink {
            needles: self.needles,
            groups: self.groups,
        }
    }

    /// Interns `spec` into `self.regexes` and records its deduplicated screen ID in `self.regex_ids`.
    pub(super) fn intern_regex_spec(&mut self, spec: RegexScreenSpec) {
        let id = self
            .regexes
            .iter()
            .position(|existing| *existing == spec)
            .map_or_else(
                || {
                    self.regexes.push(spec);
                    ScreenId(self.regexes.len() - 1)
                },
                ScreenId,
            );
        if !self.regex_ids.contains(&id) {
            self.regex_ids.push(id);
        }
    }

    /// Extracts local pre-parse literal and regex screens directly attached to `shape`.
    fn screen_shape_local(&mut self, shape: &CompiledShape, capabilities: ProviderCapabilities) {
        for set in &shape.source_one_of {
            self.literals().screen_words(WordSlice(set));
        }
        if let OpSpellingFilter::OneOf(set) = &shape.op_spellings {
            self.literals().screen_words(WordSlice(set));
        }
        facts::screen_shape_matches(&shape.matches, self);
        for ft in &shape.fact_tests {
            if ft.property == SyntaxProperty::BindingTarget
                && capabilities.binding_target_source == BindingTargetSource::Verbatim
                && capabilities.static_name_raw_bytes
                    == RawNameNormalization::VerbatimOrBackslashEscaped
            {
                facts::screen_binding_target_fact(ft, &mut self.literals());
            } else if ft.property == SyntaxProperty::StringDecoded
                && capabilities.string_decoded_source == StringDecodedSource::LocalSpan
            {
                facts::screen_string_decoded_fact(
                    ft,
                    capabilities.escape_introducers,
                    &mut self.literals(),
                );
            } else if ft.property == SyntaxProperty::StaticName
                && capabilities.static_name_raw_bytes
                    == RawNameNormalization::VerbatimOrBackslashEscaped
            {
                facts::screen_static_name_fact(ft, self);
            } else {
                // Other properties (including synthesized QualifiedName, alias-resolved StringDecoded,
                // normalized StaticName, or synthetic BindingTarget providers) do not yield sound raw-source screens.
            }
        }
    }

    /// Iteratively walks a compiled shape's positive edges and extracts pre-parse literal and regex screens.
    pub(super) fn screen_pushed_shape(
        &mut self,
        root: &CompiledShape,
        capabilities: ProviderCapabilities,
    ) {
        self.screen_shape_local(root, capabilities);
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
                self.screen_shape_local(&edge.target, capabilities);
                if !edge.target.edges.is_empty() {
                    stack.push(&edge.target.edges);
                }
            }
        }
    }
}

/// Precomputed pattern slice, IDs, max pattern length, and local-all bitmask for one chunk.
struct PreparedChunk<'a> {
    /// Sorted pattern byte slices fed to Aho-Corasick.
    pats: Vec<&'a [u8]>,
    /// Mask of all local pattern bits in this chunk.
    local_all: u64,
    /// Longest pattern byte length in this chunk (pats are sorted longest-first).
    max_pat_len: usize,
    /// Interned screening IDs corresponding to `pats`.
    ids: Box<[ScreenId]>,
}

/// Sorts chunk items and builds the pattern and ID tables without compiling the automaton.
fn prepare_chunk<'a>(items: &[ChunkItem<'a>]) -> PreparedChunk<'a> {
    let mut sorted: Vec<ChunkItem<'a>> = items.to_vec();
    sorted.sort_unstable_by(|lhs, rhs| {
        rhs.bytes
            .0
            .len()
            .cmp(&lhs.bytes.0.len())
            .then_with(|| lhs.bytes.0.cmp(rhs.bytes.0))
            .then_with(|| lhs.id.0.cmp(&rhs.id.0))
    });
    let max_pat_len = sorted.first().map_or(0, |it| it.bytes.0.len());
    let pats: Vec<&'a [u8]> = sorted.iter().map(|it| it.bytes.0).collect();
    let ids: Vec<ScreenId> = sorted.iter().map(|it| it.id).collect();
    let local_all = if pats.len() >= 64 {
        u64::MAX
    } else {
        (1_u64 << pats.len()) - 1
    };
    PreparedChunk {
        pats,
        local_all,
        max_pat_len,
        ids: ids.into_boxed_slice(),
    }
}

/// Builds a case-sensitive 2-level SIMD Teddy + per-needle `Finder` multi-needle chunk.
fn build_chunk_exact(
    items: &[ChunkItem<'_>],
    sub_state_base: u32,
) -> Result<LiteralChunk, DirectCompileError> {
    let prep = prepare_chunk(items);
    let ac = CompiledMultiNeedle::build_standard_case_sensitive(&prep.pats)
        .ok()
        .ok_or(DirectCompileError::LiteralAutomaton)?;
    Ok(LiteralChunk {
        ac,
        sub_state_base,
        ids: prep.ids,
    })
}

/// Builds an ASCII case-insensitive standard Aho-Corasick multi-needle chunk for overlapping scans.
fn build_chunk_ci(items: &[ChunkItem<'_>]) -> Result<CiLiteralChunk, DirectCompileError> {
    let prep = prepare_chunk(items);
    let ac = CompiledAsciiCiMultiNeedle::build(&prep.pats)
        .ok()
        .ok_or(DirectCompileError::LiteralAutomaton)?;
    Ok(CiLiteralChunk {
        ac,
        local_all: prep.local_all,
        max_pat_len: prep.max_pat_len,
        ids: prep.ids,
    })
}

/// Compiled case-insensitive Aho-Corasick chunks and per-word chunk ownership index.
pub(super) struct CiChunks {
    /// Compiled case-insensitive multi-needle chunks.
    pub(super) chunks: Box<[CiLiteralChunk]>,
    /// Maps each CI word ordinal to the chunk index that owns it.
    pub(super) word_chunk: Box<[ChunkSlot]>,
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
            bytes: ByteSliceRef(word.0.as_ref()),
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
        let cidx_u16 = u16::try_from(item_idx / CHUNK_SIZE)
            .ok()
            .ok_or(DirectCompileError::LiteralAutomaton)?;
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
