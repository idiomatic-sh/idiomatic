//! Pre-parse literal screening over pushed shapes and single-level SIMD Teddy chunk building.

use super::super::types::{LiteralLaneAssigner, ShapeLiteralScreener};
use super::{classify, regex_opt, screening_policy, search_build};
use crate::direct_match::concepts::compiler_screening::constants::{
    BACKSLASH_BYTES, LITERAL_CHUNK_SIZE, NON_ASCII_MARKER, RE_CI_BYTES_OPEN, RE_DOUBLE_CLOSE,
};
use crate::direct_match::concepts::compiler_screening::schema::{
    AltByteStorage, AltSliceList, BorrowedByteSlices, LiteralScreenBuf, ShapeScreenBuf,
};
use crate::direct_match::concepts::compiler_screening::types::{ChunkItem, ScreenRemap};
use crate::direct_match::concepts::compiler_shape::types::{
    ByteBox, CompilerBytes, CompilerStr, CompilerString, WordSlice,
};
use crate::direct_match::concepts::program_ir::schema::{CompiledEdge, CompiledShape};
use crate::direct_match::concepts::screen_ir::schema::{
    LiteralChunk, LiteralLane, LiteralScreen, RegexByteGuard, ScreenId,
};
use crate::direct_match::concepts::vm_ir::schema::{
    CompiledFactConst, CompiledFactTest, CompiledNeedle, CompiledRegex, OpSpellingFilter,
    RequiredNeedle,
};
use crate::direct_match::concepts::vm_search::schema::ByteNeedles;
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::CompiledClause;
use ryo_language::{Count, Flag, SyntaxProperty};
use ryo_plan::pattern_plan::types::Comparison;
use ryo_relations::description::types::{
    BindingTargetSource, EscapeIntroducers, ProviderCapabilities, RawNameNormalization,
    StringDecodedSource,
};
use std::{mem, slice, str};

/// Returns whether `bytes` contains at least one ASCII letter (`A-Z` or `a-z`).
fn has_ascii_alpha(bytes: CompilerBytes<'_>) -> Flag {
    for &byte in bytes.0 {
        if byte.is_ascii_alphabetic() {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Extracts the longest clean verbatim segment inside `bytes` (splitting on quotes/dots/whitespace).
fn pick_verbatim_segment(bytes: CompilerBytes<'_>) -> CompilerBytes<'_> {
    let mut best: &[u8] = &[];
    let mut seg_start = 0_usize;
    let mut ok = true;
    let mut hint = false;
    for idx in 0..=bytes.0.len() {
        let sep = match bytes.0.get(idx) {
            Some(&byte) => matches!(byte, b'\'' | b'"' | b'.' | b' ' | b'\t' | b'\r' | b'\n'),
            None => true,
        };
        if sep {
            let len = idx - seg_start;
            if ok
                && (len >= 5 || (len >= 4 && hint))
                && len > best.len()
                && let Some(seg) = bytes.0.get(seg_start..idx)
            {
                best = seg;
            }
            seg_start = idx + 1;
            ok = true;
            hint = false;
        } else if let Some(&byte) = bytes.0.get(idx) {
            if byte.is_ascii_uppercase() || matches!(byte, b'_' | b'$' | b'-') {
                hint = true;
            }
            if !byte.is_ascii_alphanumeric() && !matches!(byte, b'_' | b'$' | b'-' | b':' | b'/') {
                ok = false;
            }
        } else {
            // Unreachable when `idx == bytes.0.len()`.
        }
    }
    CompilerBytes(best)
}

/// Copies up to 4 `CompiledNeedle::Byte` entries into stack storage.
fn collect_alt_bytes(alts: &[CompiledNeedle]) -> AltByteStorage {
    let mut storage = AltByteStorage { bytes: [[0]; 4] };
    let mut bcount = 0_usize;
    for alt in alts {
        if let CompiledNeedle::Byte(b) = alt
            && let Some(slot) = storage.bytes.get_mut(bcount)
        {
            *slot = [*b];
            bcount += 1;
        }
    }
    storage
}

/// Resolves up to 4 `CompiledNeedle` alternatives into borrowed byte slices, returning `len = 0` if unsupported.
fn resolve_alt_slices<'a>(
    alts: &'a [CompiledNeedle],
    storage: &'a AltByteStorage,
) -> AltSliceList<'a> {
    let mut out = AltSliceList {
        items: [&[]; 4],
        len: Count(0),
    };
    if alts.is_empty() || alts.len() > 4 {
        return out;
    }
    let mut len = 0_usize;
    let mut bidx = 0_usize;
    for alt in alts {
        match alt {
            CompiledNeedle::Byte(_) => {
                if let Some(bs) = storage.bytes.get(bidx)
                    && let Some(slot) = out.items.get_mut(len)
                {
                    *slot = bs.as_slice();
                    len += 1;
                    bidx += 1;
                }
            }
            CompiledNeedle::Finder(b, _) => {
                if let Some(slot) = out.items.get_mut(len) {
                    *slot = b.as_ref();
                    len += 1;
                }
            }
            CompiledNeedle::Empty | CompiledNeedle::NonAscii => return out,
        }
    }
    if len == alts.len() {
        out.len = Count(len);
    }
    out
}

impl ShapeLiteralScreener<'_, '_> {
    /// Emits a verbatim literal screen group plus backslash and non-ASCII sentinels.
    fn screen_verbatim_fact(&mut self, ft: &CompiledFactTest) {
        let items: &[Box<[u8]>] = match (ft.operator, &ft.expected) {
            (Comparison::Equal, CompiledFactConst::Bytes(bytes)) => slice::from_ref(bytes),
            (Comparison::In, CompiledFactConst::ByteSet(set))
                if !set.is_empty() && set.len() <= 6 =>
            {
                set
            }
            _ => return,
        };
        let mut out: [&[u8]; 8] = [&[]; 8];
        let mut len = 0_usize;
        for item in items {
            let seg = pick_verbatim_segment(CompilerBytes(item));
            if seg.0.is_empty() {
                return;
            }
            if let Some(slot) = out.get_mut(len) {
                *slot = seg.0;
                len += 1;
            }
        }
        if let Some(slot) = out.get_mut(len) {
            *slot = BACKSLASH_BYTES;
            len += 1;
        }
        if let Some(slot) = out.get_mut(len) {
            *slot = NON_ASCII_MARKER;
            len += 1;
        }
        if let Some(slice) = out.get(..len) {
            let mut lit_buf = LiteralScreenBuf {
                needles: self.buf.needles,
                groups: self.buf.groups,
            };
            screening_policy::push_literal_slices(BorrowedByteSlices(slice), &mut lit_buf);
        }
    }

    /// Emits a sound `StaticName` screen under `VerbatimOrBackslashEscaped` (literal if case-invariant, CI byte regex if ASCII letters appear).
    fn screen_static_name_fact(&mut self, ft: &CompiledFactTest) {
        let items: &[Box<[u8]>] = match (ft.operator, &ft.expected) {
            (Comparison::Equal, CompiledFactConst::Bytes(bytes)) => slice::from_ref(bytes),
            (Comparison::In, CompiledFactConst::ByteSet(set))
                if !set.is_empty() && set.len() <= 6 =>
            {
                set
            }
            _ => return,
        };
        let mut segs: [&[u8]; 8] = [&[]; 8];
        let mut len = 0_usize;
        let mut any_alpha = Flag::Lowered;
        for item in items {
            let seg = pick_verbatim_segment(CompilerBytes(item));
            if seg.0.is_empty() {
                return;
            }
            if has_ascii_alpha(seg) == Flag::Raised {
                any_alpha = Flag::Raised;
            }
            if let Some(slot) = segs.get_mut(len) {
                *slot = seg.0;
                len += 1;
            }
        }
        if any_alpha == Flag::Lowered {
            if let Some(slot) = segs.get_mut(len) {
                *slot = BACKSLASH_BYTES;
                len += 1;
            }
            if let Some(slot) = segs.get_mut(len) {
                *slot = NON_ASCII_MARKER;
                len += 1;
            }
            if let Some(slice) = segs.get(..len) {
                let mut lit_buf = LiteralScreenBuf {
                    needles: self.buf.needles,
                    groups: self.buf.groups,
                };
                screening_policy::push_literal_slices(BorrowedByteSlices(slice), &mut lit_buf);
            }
            return;
        }
        self.pat_buf.0.clear();
        self.pat_buf.0.shrink_to(128);
        self.pat_buf.0.push_str(RE_CI_BYTES_OPEN);
        for (idx, seg) in segs.iter().take(len).enumerate() {
            if idx > 0 {
                self.pat_buf.0.push('|');
            }
            if let Ok(text) = str::from_utf8(seg) {
                regex_syntax::escape_into(text, &mut self.pat_buf.0);
            } else {
                return;
            }
        }
        self.pat_buf.0.push_str(RE_DOUBLE_CLOSE);
        screening_policy::intern_regex_pattern(
            CompilerStr(self.pat_buf.0.as_str()),
            RegexByteGuard::OrBackslashOrNonAscii,
            self.buf,
        );
    }

    /// Screens up to 4 borrowed decoded-string literals gated by `introducers` with zero allocations.
    fn push_decoded_slices(
        &mut self,
        items: BorrowedByteSlices<'_>,
        introducers: EscapeIntroducers,
    ) {
        if items.0.is_empty() || items.0.len() > 4 {
            return;
        }
        let mut safe_multi = matches!(
            introducers,
            EscapeIntroducers::UnicodeEscapeOnly | EscapeIntroducers::HexUnicodeOrLineJoin
        );
        if safe_multi {
            for &word in items.0 {
                if screening_policy::is_safe_decoded_multi(CompilerBytes(word)) == Flag::Lowered {
                    safe_multi = false;
                    break;
                }
            }
        }
        if safe_multi {
            let mut out: [&[u8]; 10] = [&[]; 10];
            let mut len = 0_usize;
            for &word in items.0 {
                if let Some(slot) = out.get_mut(len) {
                    *slot = word;
                    len += 1;
                }
            }
            for &sentinel in screening_policy::multi_escape_sentinels(introducers).0 {
                if let Some(slot) = out.get_mut(len) {
                    *slot = sentinel;
                    len += 1;
                }
            }
            if let Some(slice) = out.get(..len) {
                let mut lit_buf = LiteralScreenBuf {
                    needles: self.buf.needles,
                    groups: self.buf.groups,
                };
                screening_policy::push_literal_slices(BorrowedByteSlices(slice), &mut lit_buf);
            }
            return;
        }
        let mut rare_bytes: [[u8; 1]; 4] = [[0]; 4];
        let mut rare_len = 0_usize;
        let mut seen = [0_u64; 2];
        for &item in items.0 {
            let picked =
                screening_policy::pick_rare_decoded_byte(CompilerBytes(item), introducers).0;
            if picked == 0 {
                return;
            }
            let word_idx = usize::from(picked >> 6_u8);
            let bit = 1_u64 << (picked & 63_u8);
            if let Some(word) = seen.get_mut(word_idx)
                && (*word & bit) == 0
            {
                *word |= bit;
                if let Some(slot) = rare_bytes.get_mut(rare_len) {
                    *slot = [picked];
                    rare_len += 1;
                }
            }
        }
        let mut out: [&[u8]; 8] = [&[]; 8];
        let mut len = 0_usize;
        for rb in rare_bytes.iter().take(rare_len) {
            if let Some(slot) = out.get_mut(len) {
                *slot = rb.as_slice();
                len += 1;
            }
        }
        for &sentinel in screening_policy::rare_escape_sentinels(introducers).0 {
            if let Some(slot) = out.get_mut(len) {
                *slot = sentinel;
                len += 1;
            }
        }
        if let Some(slice) = out.get(..len) {
            let mut lit_buf = LiteralScreenBuf {
                needles: self.buf.needles,
                groups: self.buf.groups,
            };
            screening_policy::push_literal_slices(BorrowedByteSlices(slice), &mut lit_buf);
        }
    }

    /// Screens up to 4 boxed decoded-string literals gated by `introducers`.
    fn screen_decoded_boxes(&mut self, items: WordSlice<'_>, introducers: EscapeIntroducers) {
        if items.0.is_empty() || items.0.len() > 4 {
            return;
        }
        let mut slices: [&[u8]; 4] = [&[]; 4];
        let mut len = 0_usize;
        for item in items.0 {
            if let Some(slot) = slices.get_mut(len) {
                *slot = item.as_ref();
                len += 1;
            }
        }
        if let Some(sub) = slices.get(..len) {
            self.push_decoded_slices(BorrowedByteSlices(sub), introducers);
        }
    }

    /// Parses a `StringDecoded` regex pattern and screens every bounded required-needle alternation.
    fn screen_decoded_hir(&mut self, pat: CompilerStr<'_>, introducers: EscapeIntroducers) {
        let Ok(hir) = regex_syntax::parse(pat.0) else {
            return;
        };
        let mut needles = mem::take(&mut self.hir_needles);
        needles.clear();
        needles.shrink_to(16);
        regex_opt::extract_hir_needles(&hir, &mut needles);
        for RequiredNeedle::AnyOf(alts) in &needles {
            if alts.is_empty() || alts.len() > 4 {
                continue;
            }
            let storage = collect_alt_bytes(alts.as_ref());
            let resolved = resolve_alt_slices(alts.as_ref(), &storage);
            if resolved.len.0 > 0
                && let Some(sub) = resolved.items.get(..resolved.len.0)
            {
                self.push_decoded_slices(BorrowedByteSlices(sub), introducers);
            }
        }
        self.hir_needles = needles;
    }

    /// Extracts local pre-parse literal screens directly attached to `shape`.
    fn screen_shape(&mut self, shape: &CompiledShape, capabilities: ProviderCapabilities) {
        {
            let mut lit_buf = LiteralScreenBuf {
                needles: self.buf.needles,
                groups: self.buf.groups,
            };
            for set in &shape.source_one_of {
                screening_policy::screen_words(WordSlice(set), &mut lit_buf);
            }
            if let OpSpellingFilter::OneOf(set) = &shape.op_spellings {
                screening_policy::screen_words(WordSlice(set), &mut lit_buf);
            }
            for re in &shape.matches {
                match re {
                    CompiledRegex::StartsWith(a) | CompiledRegex::EndsWith(a) => {
                        screening_policy::screen_words(WordSlice(slice::from_ref(a)), &mut lit_buf);
                    }
                    CompiledRegex::ExactOneOf(alts) => {
                        screening_policy::screen_words(WordSlice(alts), &mut lit_buf);
                    }
                    CompiledRegex::StartsWithOneOf(d) => {
                        screening_policy::screen_words(WordSlice(&d.prefixes), &mut lit_buf);
                    }
                    CompiledRegex::PrefixAsciiClass(d) if !d.prefix.is_empty() => {
                        screening_policy::screen_words(
                            WordSlice(slice::from_ref(&d.prefix)),
                            &mut lit_buf,
                        );
                    }
                    CompiledRegex::AnyAsciiOrWords(d)
                        if d.mask == [0, 0] && !d.words.is_empty() =>
                    {
                        screening_policy::screen_words(WordSlice(&d.words), &mut lit_buf);
                    }
                    CompiledRegex::Full(d) => {
                        screening_policy::screen_pos_regex(
                            CompilerStr(d.regex.0.as_str()),
                            &mut lit_buf,
                        );
                    }
                    CompiledRegex::SingleByteClass(_)
                    | CompiledRegex::PrefixAsciiClass(_)
                    | CompiledRegex::AnyAsciiOrWords(_) => {}
                }
            }
        }
        let verbatim_names =
            capabilities.static_name_raw_bytes == RawNameNormalization::VerbatimOrBackslashEscaped;
        let local_decoded = capabilities.string_decoded_source == StringDecodedSource::LocalSpan;
        let introducers = capabilities.escape_introducers;
        for ft in &shape.fact_tests {
            if ft.property == SyntaxProperty::BindingTarget
                && verbatim_names
                && capabilities.binding_target_source == BindingTargetSource::Verbatim
            {
                self.screen_verbatim_fact(ft);
            } else if ft.property == SyntaxProperty::StaticName && verbatim_names {
                self.screen_static_name_fact(ft);
            } else if ft.property == SyntaxProperty::StringDecoded && local_decoded {
                match (ft.operator, &ft.expected) {
                    (Comparison::Equal, CompiledFactConst::Bytes(b)) => {
                        self.screen_decoded_boxes(WordSlice(slice::from_ref(b)), introducers);
                    }
                    (Comparison::In, CompiledFactConst::ByteSet(set)) => {
                        self.screen_decoded_boxes(WordSlice(set), introducers);
                    }
                    (Comparison::Matches, CompiledFactConst::Regex(re)) => match &**re {
                        CompiledRegex::StartsWith(a) | CompiledRegex::EndsWith(a) => {
                            self.screen_decoded_boxes(WordSlice(slice::from_ref(a)), introducers);
                        }
                        CompiledRegex::ExactOneOf(alts) => {
                            self.screen_decoded_boxes(WordSlice(alts), introducers);
                        }
                        CompiledRegex::AnyAsciiOrWords(d) if d.mask == [0, 0] => {
                            self.screen_decoded_boxes(WordSlice(&d.words), introducers);
                        }
                        CompiledRegex::Full(d) => {
                            self.screen_decoded_hir(CompilerStr(d.regex.0.as_str()), introducers);
                        }
                        CompiledRegex::SingleByteClass(_)
                        | CompiledRegex::PrefixAsciiClass(_)
                        | CompiledRegex::AnyAsciiOrWords(_)
                        | CompiledRegex::StartsWithOneOf(_) => {}
                    },
                    _ => {}
                }
            } else {
                // Synthesized or normalized facts cannot emit sound raw-source screens.
            }
        }
    }
}

/// Iteratively walks a compiled shape's positive edges and extracts pre-parse literal screens.
pub(super) fn screen_pushed_shape(
    root: &CompiledShape,
    capabilities: ProviderCapabilities,
    buf: &mut ShapeScreenBuf<'_>,
) {
    let mut screener = ShapeLiteralScreener {
        buf,
        hir_needles: Vec::with_capacity(8),
        pat_buf: CompilerString(String::with_capacity(64)),
    };
    screener.screen_shape(root, capabilities);
    if root.edges.is_empty() {
        return;
    }
    let mut stack: Vec<&[CompiledEdge]> = Vec::with_capacity(8);
    stack.push(&root.edges);
    while let Some(edges) = stack.pop() {
        let Some((edge, rest)) = edges.split_first() else {
            continue;
        };
        if !rest.is_empty() {
            stack.push(rest);
        }
        if classify::pos_seal(edge.seal) == Flag::Raised {
            screener.screen_shape(&edge.target, capabilities);
            if !edge.target.edges.is_empty() {
                stack.push(&edge.target.edges);
            }
        }
    }
}

impl LiteralLaneAssigner {
    /// Builds one SIMD Teddy chunk from `slice` and records its lane assignments.
    fn push_chunk(&mut self, slice: &[ChunkItem<'_>]) -> Result<(), DirectCompileError> {
        let Ok(cidx) = u16::try_from(self.chunks.len()) else {
            return Err(DirectCompileError::LiteralAutomaton);
        };
        let raw_pats: Vec<&[u8]> = slice.iter().map(|it| it.bytes.0).collect();
        let ids: Box<[ScreenId]> = slice.iter().map(|it| it.id).collect();
        let Ok(ac) = search_build::build_multi_needle(ByteNeedles(&raw_pats)) else {
            return Err(DirectCompileError::LiteralAutomaton);
        };
        for (local_idx, &id) in ids.iter().enumerate() {
            let Ok(local_u8) = u8::try_from(local_idx) else {
                return Err(DirectCompileError::LiteralAutomaton);
            };
            if let Some(lane) = self.lanes.get_mut(id.0) {
                *lane = LiteralLane::Chunk {
                    chunk: cidx,
                    local: local_u8,
                };
            }
        }
        self.chunks.push(LiteralChunk { ac, ids });
        Ok(())
    }
}

/// Builds the finalized `LiteralScreen::Automaton` from deduplicated kept needles.
fn compile_kept_literal_screen(kept: &[ByteBox]) -> Result<LiteralScreen, DirectCompileError> {
    let mut lanes = vec![LiteralLane::NonAscii; kept.len()];
    let mut multi: Vec<ChunkItem<'_>> = Vec::with_capacity(kept.len());
    for (idx, pat) in kept.iter().enumerate() {
        match pat.0.as_ref() {
            [] => {
                if let Some(lane) = lanes.get_mut(idx) {
                    *lane = LiteralLane::NonAscii;
                }
            }
            [only_byte] => {
                if let Some(lane) = lanes.get_mut(idx) {
                    *lane = LiteralLane::Byte(*only_byte);
                }
            }
            raw => multi.push(ChunkItem {
                bytes: CompilerBytes(raw),
                id: ScreenId(idx),
            }),
        }
    }
    multi.sort_unstable_by(|lhs, rhs| {
        rhs.bytes
            .0
            .len()
            .cmp(&lhs.bytes.0.len())
            .then_with(|| lhs.bytes.0.cmp(rhs.bytes.0))
            .then_with(|| lhs.id.0.cmp(&rhs.id.0))
    });
    let mut assigner = LiteralLaneAssigner {
        lanes,
        chunks: Vec::with_capacity(multi.len().div_ceil(LITERAL_CHUNK_SIZE)),
    };
    for slice in multi.chunks(LITERAL_CHUNK_SIZE) {
        assigner.push_chunk(slice)?;
    }
    Ok(LiteralScreen::Automaton {
        chunks: assigner.chunks.into_boxed_slice(),
        lanes: assigner.lanes.into_boxed_slice(),
        pattern_count: Count(kept.len()),
    })
}

/// Compacts live literal needles across clauses and builds single-level SIMD Teddy chunks.
pub(super) fn build_literal_screen(
    raw_needles: &[ByteBox],
    clauses: &mut [CompiledClause],
) -> Result<LiteralScreen, DirectCompileError> {
    if raw_needles.is_empty() {
        return Ok(LiteralScreen::Disabled);
    }
    let mut remap = vec![ScreenRemap::Unmapped; raw_needles.len()];
    let mut kept: Vec<ByteBox> = Vec::with_capacity(raw_needles.len());
    for id in clauses
        .iter_mut()
        .flat_map(|cl| cl.literal_groups.iter_mut())
        .flat_map(|grp| grp.iter_mut())
    {
        let Some(slot) = remap.get_mut(id.0) else {
            continue;
        };
        match *slot {
            ScreenRemap::Mapped(mapped) => *id = mapped,
            ScreenRemap::Unmapped => {
                if let Some(raw) = raw_needles.get(id.0) {
                    let nid = ScreenId(kept.len());
                    kept.push(ByteBox(Box::from(raw.0.as_ref())));
                    *slot = ScreenRemap::Mapped(nid);
                    *id = nid;
                }
            }
        }
    }
    if kept.is_empty() {
        return Ok(LiteralScreen::Disabled);
    }
    compile_kept_literal_screen(&kept)
}
