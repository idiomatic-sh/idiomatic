//! Nested-shape literal, regex, and syntax-fact pre-parse screening extractors.

use super::super::super::constants::{
    AMPERSAND_BYTES, BACKSLASH_BYTES, NON_ASCII_MARKER, TARGET_STRING, TARGET_TEMPLATE, WORD_MASK,
    WORD_SHIFT,
};
use super::super::super::types::{
    ByteBox, ByteSliceRef, CiAsciiWords, CompilerByte, CompilerStr, NeedleInterner, RarityScore,
    RegexScreenSpec, WordSlice,
};
use super::super::{classify, regex_opt, screening_policy};
use super::{is_high_value_screen_word, is_rare_decoded_byte, push_screen_group, screen_words};
use crate::direct_match::concepts::vm_ir::schema::{
    CompiledFactConst, CompiledFactTest, CompiledNeedle, CompiledRegex, RequiredNeedle,
};
use crate::direct_match::schema::internal::ScreenId;
use rustc_hash::FxHashSet;
use ryo_language::Flag;
use ryo_plan::pattern_plan::types::Comparison;
use std::slice;

/// Returns whether `bytes` looks like a selective identifier literal.
fn ok_ident(bytes: ByteSliceRef<'_>) -> Flag {
    let ok = (bytes.0.len() >= 6
        || (bytes.0.len() >= 4 && bytes.0.iter().any(u8::is_ascii_uppercase)))
        && bytes.0.iter().any(|byte| !byte.is_ascii_digit())
        && bytes
            .0
            .iter()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'$'));
    if ok { Flag::Raised } else { Flag::Lowered }
}

/// Returns whether `bytes` is a selective binding-target identifier (excluding generic placeholders).
fn ok_target(bytes: ByteSliceRef<'_>) -> Flag {
    if ok_ident(bytes) == Flag::Raised && bytes.0 != TARGET_STRING && bytes.0 != TARGET_TEMPLATE {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Interns a case-insensitive ASCII-plus-escape screen spec for static name checks.
fn intern_ci_static_name(
    words: Vec<ByteBox>,
    regexes: &mut Vec<RegexScreenSpec>,
    regex_ids: &mut Vec<ScreenId>,
) {
    let spec = RegexScreenSpec::CiAsciiEscape(words.into_boxed_slice());
    let id = regexes
        .iter()
        .position(|existing| *existing == spec)
        .map_or_else(
            || {
                regexes.push(spec);
                ScreenId(regexes.len() - 1)
            },
            ScreenId,
        );
    if !regex_ids.contains(&id) {
        regex_ids.push(id);
    }
}

/// Extracts literal screen groups from a `BindingTarget` fact test.
///
/// Callers MUST invoke this ONLY when `static_name_raw_bytes == RawNameNormalization::VerbatimOrBackslashEscaped`.
pub(super) fn screen_binding_target_fact(
    ft: &CompiledFactTest,
    needles: &mut NeedleInterner,
    groups: &mut Vec<Box<[ScreenId]>>,
) {
    match (ft.operator, &ft.expected) {
        (Comparison::Equal, CompiledFactConst::Bytes(bytes))
            if ok_target(ByteSliceRef(bytes)) == Flag::Raised =>
        {
            let words: [Box<[u8]>; 3] = [
                bytes.clone(),
                BACKSLASH_BYTES.into(),
                NON_ASCII_MARKER.into(),
            ];
            push_screen_group(WordSlice(&words), needles, groups);
        }
        (Comparison::In, CompiledFactConst::ByteSet(byte_set))
            if !byte_set.is_empty()
                && byte_set.len() <= 6
                && byte_set
                    .iter()
                    .all(|bytes| ok_target(ByteSliceRef(bytes)) == Flag::Raised) =>
        {
            let mut words: Vec<Box<[u8]>> = byte_set.to_vec();
            words.push(BACKSLASH_BYTES.into());
            words.push(NON_ASCII_MARKER.into());
            push_screen_group(WordSlice(&words), needles, groups);
        }
        _ => {}
    }
}

/// Returns [`Flag::Raised`] if `byte` may not appear verbatim in raw source under
/// `VerbatimOrBackslashEscaped` (YAML `'' -> '` escapes, folded block whitespace, or
/// TOML/Python whitespace/quotes around `.` in dotted names).
const fn is_non_verbatim_static_byte(byte: u8) -> Flag {
    if matches!(byte, b'\'' | b'"' | b'.' | b' ' | b'\t' | b'\r' | b'\n') {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Safe verbatim segment extracted from a `StaticName` literal for pre-parse screening.
enum StaticScreenSegment<'a> {
    /// No safe high-value contiguous ASCII segment exists.
    Skip,
    /// Contiguous ASCII segment free of quotes, dots, and ASCII whitespace.
    Word(&'a [u8]),
}

/// Safe deduplicated segment list extracted from a `StaticName` byte-set literal.
enum SafeStaticSegmentSet {
    /// At least one alternative lacked a safe segment, or the set was empty/oversized.
    Skip,
    /// Safe contiguous ASCII segments covering every alternative in the set.
    Words(Vec<ByteBox>),
}

/// Returns whether `bytes` is a safe, selective `StaticName` segment free of non-verbatim bytes.
fn static_ident_like(bytes: &[u8]) -> Flag {
    let ok = (bytes.len() >= 5
        || (bytes.len() >= 4
            && bytes
                .iter()
                .any(|byte| byte.is_ascii_uppercase() || matches!(byte, b'_' | b'$' | b'-'))))
        && bytes
            .first()
            .is_some_and(|byte| byte.is_ascii_alphabetic() || matches!(byte, b'_' | b'$'))
        && bytes
            .iter()
            .all(|&byte| is_non_verbatim_static_byte(byte) == Flag::Lowered)
        && is_high_value_screen_word(ByteSliceRef(bytes)) == Flag::Raised;
    if ok { Flag::Raised } else { Flag::Lowered }
}

/// Splits `bytes` on `[.'" \t\r\n]` and selects the highest-value safe `StaticName` segment.
fn safe_static_name_segment(bytes: &[u8]) -> StaticScreenSegment<'_> {
    let max_rarity = |seg: &[u8]| {
        seg.iter()
            .copied()
            .map(|byte| classify::byte_rarity(CompilerByte(byte)))
            .max()
            .unwrap_or(RarityScore(0))
    };
    let mut best = StaticScreenSegment::Skip;
    for seg in bytes.split(|&byte| is_non_verbatim_static_byte(byte) == Flag::Raised) {
        if static_ident_like(seg) != Flag::Raised {
            continue;
        }
        best = match best {
            StaticScreenSegment::Skip => StaticScreenSegment::Word(seg),
            StaticScreenSegment::Word(prev)
                if (seg.len(), max_rarity(seg)) > (prev.len(), max_rarity(prev)) =>
            {
                StaticScreenSegment::Word(seg)
            }
            StaticScreenSegment::Word(prev) => StaticScreenSegment::Word(prev),
        };
    }
    best
}

/// Extracts one safe verbatim segment per entry of `byte_set` (`1..=6` entries).
fn collect_safe_static_segments(byte_set: &[Box<[u8]>]) -> SafeStaticSegmentSet {
    if byte_set.is_empty() || byte_set.len() > 6 {
        return SafeStaticSegmentSet::Skip;
    }
    let mut words: Vec<ByteBox> = Vec::with_capacity(byte_set.len());
    let mut seen: FxHashSet<&[u8]> = FxHashSet::default();
    for bytes in byte_set {
        let StaticScreenSegment::Word(seg) = safe_static_name_segment(bytes) else {
            return SafeStaticSegmentSet::Skip;
        };
        if seen.insert(seg) {
            words.push(ByteBox(seg.into()));
        }
    }
    if words.is_empty() {
        SafeStaticSegmentSet::Skip
    } else {
        SafeStaticSegmentSet::Words(words)
    }
}

/// Emits either a CI-escape regex screen or an exact-plus-escape literal group for safe segments.
fn emit_static_name_segments(
    words: Vec<ByteBox>,
    needles: &mut NeedleInterner,
    groups: &mut Vec<Box<[ScreenId]>>,
    regexes: &mut Vec<RegexScreenSpec>,
    regex_ids: &mut Vec<ScreenId>,
) {
    let has_ascii_alpha = words
        .iter()
        .flat_map(|word| word.0.iter())
        .any(u8::is_ascii_alphabetic);
    if has_ascii_alpha {
        intern_ci_static_name(words, regexes, regex_ids);
    } else {
        let mut raw_words: Vec<Box<[u8]>> = words.into_iter().map(|word| word.0).collect();
        raw_words.push(BACKSLASH_BYTES.into());
        raw_words.push(NON_ASCII_MARKER.into());
        push_screen_group(WordSlice(&raw_words), needles, groups);
    }
}

/// Extracts literal or case-insensitive screen entries from a `StaticName` fact test.
///
/// Callers MUST invoke this ONLY when `static_name_raw_bytes == RawNameNormalization::VerbatimOrBackslashEscaped`.
pub(super) fn screen_static_name_fact(
    ft: &CompiledFactTest,
    needles: &mut NeedleInterner,
    groups: &mut Vec<Box<[ScreenId]>>,
    regexes: &mut Vec<RegexScreenSpec>,
    regex_ids: &mut Vec<ScreenId>,
) {
    match (ft.operator, &ft.expected) {
        (Comparison::Equal, CompiledFactConst::Bytes(bytes)) => {
            if let StaticScreenSegment::Word(seg) = safe_static_name_segment(bytes) {
                emit_static_name_segments(
                    vec![ByteBox(seg.into())],
                    needles,
                    groups,
                    regexes,
                    regex_ids,
                );
            }
        }
        (Comparison::Equal, CompiledFactConst::BytesCi(bytes)) => {
            if let StaticScreenSegment::Word(seg) = safe_static_name_segment(bytes) {
                intern_ci_static_name(vec![ByteBox(seg.into())], regexes, regex_ids);
            }
        }
        (Comparison::In, CompiledFactConst::ByteSet(byte_set)) => {
            if let SafeStaticSegmentSet::Words(words) = collect_safe_static_segments(byte_set) {
                emit_static_name_segments(words, needles, groups, regexes, regex_ids);
            }
        }
        (Comparison::In, CompiledFactConst::ByteSetCi(byte_set)) => {
            if let SafeStaticSegmentSet::Words(words) = collect_safe_static_segments(byte_set) {
                intern_ci_static_name(words, regexes, regex_ids);
            }
        }
        (Comparison::Matches, CompiledFactConst::Regex(re)) => match &**re {
            CompiledRegex::StartsWith(affix) | CompiledRegex::EndsWith(affix) => {
                if !affix.is_empty()
                    && affix.len() >= 2
                    && affix.iter().all(|&byte| {
                        byte.is_ascii()
                            && !byte.is_ascii_alphabetic()
                            && is_non_verbatim_static_byte(byte) == Flag::Lowered
                    })
                    && affix.iter().any(|byte| matches!(byte, b'_' | b'$' | b'-'))
                {
                    let words: [Box<[u8]>; 3] = [
                        affix.clone(),
                        BACKSLASH_BYTES.into(),
                        NON_ASCII_MARKER.into(),
                    ];
                    push_screen_group(WordSlice(&words), needles, groups);
                } else if let StaticScreenSegment::Word(seg) = safe_static_name_segment(affix) {
                    intern_ci_static_name(vec![ByteBox(seg.into())], regexes, regex_ids);
                } else {
                    // Affix is not selective enough or contains only non-verbatim bytes.
                }
            }
            CompiledRegex::Full(data) => {
                if let Ok(hir) = regex_syntax::parse(data.regex.as_str())
                    && let CiAsciiWords::Words(words) = regex_opt::extract_ci_ascii_words(&hir)
                    && !words.is_empty()
                    && words.len() <= 6
                {
                    let raw: Vec<Box<[u8]>> = words.into_iter().map(|word| word.0).collect();
                    if let SafeStaticSegmentSet::Words(safe) = collect_safe_static_segments(&raw) {
                        intern_ci_static_name(safe, regexes, regex_ids);
                    }
                }
            }
            CompiledRegex::ExactOneOf(_)
            | CompiledRegex::SingleByteClass(_)
            | CompiledRegex::PrefixAsciiClass(_)
            | CompiledRegex::AnyAsciiOrWords(_)
            | CompiledRegex::StartsWithOneOf(_) => {}
        },
        _ => {}
    }
}

/// Picks the rarest sound single punctuation byte from a `StringDecoded` literal, or `0`.
fn pick_rare_decoded_byte(bytes: &[u8]) -> CompilerByte {
    bytes
        .iter()
        .copied()
        .filter(|&byte| is_rare_decoded_byte(byte) == Flag::Raised)
        .max_by_key(|&byte| classify::byte_rarity(CompilerByte(byte)))
        .map_or(CompilerByte(0), CompilerByte)
}

/// Pushes a single-byte rare punctuation screen group alongside `\` and `&` escape sentinels.
fn push_decoded_screen_bytes(
    bytes: &[u8],
    needles: &mut NeedleInterner,
    groups: &mut Vec<Box<[ScreenId]>>,
) {
    if bytes.is_empty() || bytes.len() > 4 {
        return;
    }
    let mut words: Vec<Box<[u8]>> = Vec::with_capacity(bytes.len() + 2);
    for &byte in bytes {
        words.push(Box::new([byte]));
    }
    words.push(BACKSLASH_BYTES.into());
    words.push(AMPERSAND_BYTES.into());
    push_screen_group(WordSlice(&words), needles, groups);
}

/// Records an ASCII byte in `out` if not yet present in `seen_mask`.
#[inline]
fn record_unique_ascii_byte(byte: u8, seen_mask: &mut [u64; 2], out: &mut Vec<u8>) {
    let word_idx = usize::from(byte >> WORD_SHIFT);
    let bit = 1_u64 << (byte & WORD_MASK);
    if let Some(word) = seen_mask.get_mut(word_idx)
        && (*word & bit) == 0
    {
        *word |= bit;
        out.push(byte);
    }
}

/// Collects a deduplicated slice of rare decoded bytes across `slices`, returning `Flag::Lowered` on any miss.
fn collect_rare_decoded_set(slices: &[Box<[u8]>], out: &mut Vec<u8>) -> Flag {
    if slices.is_empty() || slices.len() > 4 {
        return Flag::Lowered;
    }
    let mut seen_mask = [0_u64; 2];
    for bytes in slices {
        let rare = pick_rare_decoded_byte(bytes);
        if rare.0 == 0 {
            return Flag::Lowered;
        }
        record_unique_ascii_byte(rare.0, &mut seen_mask, out);
    }
    Flag::Raised
}

/// Extracts deduplicated rare decoded bytes from one HIR needle disjunction into `rares`.
fn collect_rare_decoded_alts(alts: &[CompiledNeedle], rares: &mut Vec<u8>) -> Flag {
    rares.clear();
    let mut seen_mask = [0_u64; 2];
    for alt in alts {
        let rare = match alt {
            CompiledNeedle::Byte(byte) => pick_rare_decoded_byte(&[*byte]),
            CompiledNeedle::Finder(bytes, _) => pick_rare_decoded_byte(bytes),
            CompiledNeedle::Empty | CompiledNeedle::NonAscii => CompilerByte(0),
        };
        if rare.0 == 0 {
            return Flag::Lowered;
        }
        record_unique_ascii_byte(rare.0, &mut seen_mask, rares);
    }
    Flag::Raised
}

/// Extracts sound single-rare-byte file-level screen groups from a `StringDecoded` fact test.
///
/// Callers MUST invoke this ONLY when `string_decoded_source == StringDecodedSource::LocalSpan`.
/// Single non-alphanumeric ASCII punctuation bytes paired with `\\` and `&` remain sound even
/// under adjacent string concatenation, backslash escapes, and HTML/Markdown character references.
pub(super) fn screen_string_decoded_fact(
    ft: &CompiledFactTest,
    needles: &mut NeedleInterner,
    groups: &mut Vec<Box<[ScreenId]>>,
) {
    match (ft.operator, &ft.expected) {
        (Comparison::Equal, CompiledFactConst::Bytes(bytes)) => {
            let rare = pick_rare_decoded_byte(bytes);
            if rare.0 != 0 {
                push_decoded_screen_bytes(&[rare.0], needles, groups);
            }
        }
        (Comparison::In, CompiledFactConst::ByteSet(byte_set)) => {
            let mut rares = Vec::with_capacity(byte_set.len());
            if collect_rare_decoded_set(byte_set, &mut rares) == Flag::Raised {
                push_decoded_screen_bytes(&rares, needles, groups);
            }
        }
        (Comparison::Matches, CompiledFactConst::Regex(re)) => match &**re {
            CompiledRegex::StartsWith(prefix) | CompiledRegex::EndsWith(prefix) => {
                let rare = pick_rare_decoded_byte(prefix);
                if rare.0 != 0 {
                    push_decoded_screen_bytes(&[rare.0], needles, groups);
                }
            }
            CompiledRegex::ExactOneOf(alts) => {
                let mut rares = Vec::with_capacity(alts.len());
                if collect_rare_decoded_set(alts, &mut rares) == Flag::Raised {
                    push_decoded_screen_bytes(&rares, needles, groups);
                }
            }
            CompiledRegex::AnyAsciiOrWords(data) if data.mask == [0, 0] => {
                let mut rares = Vec::with_capacity(data.words.len());
                if collect_rare_decoded_set(&data.words, &mut rares) == Flag::Raised {
                    push_decoded_screen_bytes(&rares, needles, groups);
                }
            }
            CompiledRegex::Full(data) => {
                if let Ok(hir) = regex_syntax::parse(data.regex.as_str()) {
                    let mut tmp = Vec::new();
                    regex_opt::extract_hir_needles(&hir, &mut tmp);
                    let mut rares = Vec::new();
                    for RequiredNeedle::AnyOf(alts) in &tmp {
                        if alts.is_empty() || alts.len() > 4 {
                            continue;
                        }
                        if collect_rare_decoded_alts(alts, &mut rares) == Flag::Raised {
                            push_decoded_screen_bytes(&rares, needles, groups);
                        }
                    }
                }
            }
            CompiledRegex::SingleByteClass(_)
            | CompiledRegex::PrefixAsciiClass(_)
            | CompiledRegex::AnyAsciiOrWords(_)
            | CompiledRegex::StartsWithOneOf(_) => {}
        },
        _ => {}
    }
}

/// Extracts raw-source literal and case-insensitive screen entries from pushed `Text` regexes.
pub(super) fn screen_shape_matches(
    matches: &[CompiledRegex],
    needles: &mut NeedleInterner,
    groups: &mut Vec<Box<[ScreenId]>>,
    regexes: &mut Vec<RegexScreenSpec>,
    regex_ids: &mut Vec<ScreenId>,
) {
    for re in matches {
        match re {
            CompiledRegex::StartsWith(affix) | CompiledRegex::EndsWith(affix) => {
                screen_words(WordSlice(slice::from_ref(affix)), needles, groups);
            }
            CompiledRegex::ExactOneOf(alts) => {
                screen_words(WordSlice(alts), needles, groups);
            }
            CompiledRegex::StartsWithOneOf(data) => {
                screen_words(WordSlice(&data.prefixes), needles, groups);
            }
            CompiledRegex::PrefixAsciiClass(data) if !data.prefix.is_empty() => {
                screen_words(WordSlice(slice::from_ref(&data.prefix)), needles, groups);
            }
            CompiledRegex::AnyAsciiOrWords(data)
                if data.mask == [0, 0] && !data.words.is_empty() =>
            {
                screen_words(WordSlice(&data.words), needles, groups);
            }
            CompiledRegex::Full(data) => {
                screening_policy::screen_pos_regex_with_ci(
                    CompilerStr(data.regex.as_str()),
                    needles,
                    groups,
                    regexes,
                    regex_ids,
                );
            }
            CompiledRegex::SingleByteClass(_)
            | CompiledRegex::PrefixAsciiClass(_)
            | CompiledRegex::AnyAsciiOrWords(_) => {}
        }
    }
}
