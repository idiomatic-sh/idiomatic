//! Nested-shape literal, regex, and syntax-fact pre-parse screening extractors.

use super::{classify, regex_opt, screening_policy};
use crate::direct_match::concepts::compiler_screening::constants::{
    BACKSLASH_BYTES, ESCAPE_AMPERSAND, ESCAPE_CR, ESCAPE_LOWER_U, ESCAPE_LOWER_X, ESCAPE_NEWLINE,
    ESCAPE_UPPER_U, NON_ASCII_MARKER,
};
use crate::direct_match::concepts::compiler_screening::schema::{
    DecodedWordBuf, LiteralScreenBuf, RareDecodedBuf, SafeStaticSegmentSet, ShapeScreenBuf,
    StaticScreenSegment, StaticSegKey, StaticSegScore,
};
use crate::direct_match::concepts::compiler_screening::types::{CiAsciiWords, RegexScreenSpec};
use crate::direct_match::concepts::compiler_shape::constants::{WORD_MASK, WORD_SHIFT};
use crate::direct_match::concepts::compiler_shape::types::{
    ByteBox, CompilerByte, CompilerBytes, CompilerStr, FirstByteMask, RarityScore, WordSlice,
};
use crate::direct_match::concepts::vm_ir::schema::{
    CompiledFactConst, CompiledFactTest, CompiledNeedle, CompiledRegex, RequiredNeedle,
};
use rustc_hash::{FxBuildHasher, FxHashSet};
use ryo_language::{Count, Flag};
use ryo_plan::pattern_plan::types::Comparison;
use ryo_relations::description::types::EscapeIntroducers;
use std::slice;

/// Returns whether `bytes` looks like a selective identifier literal.
fn ok_ident(bytes: CompilerBytes<'_>) -> Flag {
    let ok = (bytes.0.len() >= 6
        || (bytes.0.len() >= 4 && bytes.0.iter().any(u8::is_ascii_uppercase)))
        && bytes.0.iter().any(|byte| !byte.is_ascii_digit())
        && bytes
            .0
            .iter()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'$'));
    if ok { Flag::Raised } else { Flag::Lowered }
}

/// Extracts literal screen groups from a `BindingTarget` fact test.
///
/// Callers MUST invoke this ONLY when `capabilities.binding_target_source == BindingTargetSource::Verbatim`
/// and `capabilities.static_name_raw_bytes == RawNameNormalization::VerbatimOrBackslashEscaped`.
pub(super) fn screen_binding_target_fact(ft: &CompiledFactTest, buf: &mut LiteralScreenBuf<'_>) {
    match (ft.operator, &ft.expected) {
        (Comparison::Equal, CompiledFactConst::Bytes(bytes))
            if ok_ident(CompilerBytes(bytes)) == Flag::Raised =>
        {
            let words: [Box<[u8]>; 3] = [
                Box::from(bytes.as_ref()),
                BACKSLASH_BYTES.into(),
                NON_ASCII_MARKER.into(),
            ];
            screening_policy::push_literal_group(WordSlice(&words), buf);
        }
        (Comparison::In, CompiledFactConst::ByteSet(byte_set))
            if !byte_set.is_empty()
                && byte_set.len() <= 6
                && byte_set
                    .iter()
                    .all(|bytes| ok_ident(CompilerBytes(bytes)) == Flag::Raised) =>
        {
            let mut words: Vec<Box<[u8]>> = Vec::with_capacity(byte_set.len() + 2);
            for item in byte_set.iter() {
                words.push(Box::from(item.as_ref()));
            }
            words.push(BACKSLASH_BYTES.into());
            words.push(NON_ASCII_MARKER.into());
            screening_policy::push_literal_group(WordSlice(&words), buf);
        }
        _ => {}
    }
}

/// Single-pass scan splitting `bytes` on `[.'" \t\r\n]` and picking the highest-value safe segment.
fn safe_static_name_segment(bytes: CompilerBytes<'_>) -> StaticScreenSegment<'_> {
    let mut best = StaticScreenSegment::Skip;
    let mut best_score = StaticSegScore {
        len: Count(0),
        rarity: RarityScore(0),
    };
    let mut seg_start = 0_usize;
    let mut first_ok = false;
    let mut ok_chars = true;
    let mut has_ident_hint = false;
    let mut seg_rarity = RarityScore(0);
    for idx in 0..=bytes.0.len() {
        let sep = match bytes.0.get(idx) {
            Some(&byte) => matches!(byte, b'\'' | b'"' | b'.' | b' ' | b'\t' | b'\r' | b'\n'),
            None => true,
        };
        if sep {
            let seg_len = idx - seg_start;
            let len_ok = seg_len >= 5 || (seg_len >= 4 && has_ident_hint);
            if first_ok && ok_chars && len_ok {
                let score = StaticSegScore {
                    len: Count(seg_len),
                    rarity: seg_rarity,
                };
                let replace = match best {
                    StaticScreenSegment::Skip => true,
                    StaticScreenSegment::Word(_) => score > best_score,
                };
                if replace && let Some(seg) = bytes.0.get(seg_start..idx) {
                    best = StaticScreenSegment::Word(CompilerBytes(seg));
                    best_score = score;
                }
            }
            seg_start = idx + 1;
            first_ok = false;
            ok_chars = true;
            has_ident_hint = false;
            seg_rarity = RarityScore(0);
        } else if let Some(&byte) = bytes.0.get(idx) {
            if idx == seg_start {
                first_ok = byte.is_ascii_alphabetic() || matches!(byte, b'_' | b'$');
            }
            if byte.is_ascii_uppercase() || matches!(byte, b'_' | b'$' | b'-') {
                has_ident_hint = true;
            }
            if !byte.is_ascii_alphanumeric()
                && !matches!(
                    byte,
                    b'_' | b'$' | b'<' | b'/' | b'\\' | b':' | b'-' | b'(' | b')' | b'@'
                )
            {
                ok_chars = false;
            }
            let rarity = classify::byte_rarity(CompilerByte(byte));
            if rarity > seg_rarity {
                seg_rarity = rarity;
            }
        } else {
            // Unreachable: `sep` is true whenever `idx == bytes.0.len()`.
        }
    }
    best
}

/// Extracts one safe verbatim segment per entry of `byte_set` (`1..=6` entries).
fn collect_safe_static_segments(byte_set: WordSlice<'_>) -> SafeStaticSegmentSet {
    if byte_set.0.is_empty() || byte_set.0.len() > 6 {
        return SafeStaticSegmentSet::Skip;
    }
    let mut words: Vec<ByteBox> = Vec::with_capacity(byte_set.0.len());
    let mut seen: FxHashSet<StaticSegKey<'_>> = FxHashSet::with_hasher(FxBuildHasher);
    for bytes in byte_set.0 {
        let StaticScreenSegment::Word(seg) = safe_static_name_segment(CompilerBytes(bytes)) else {
            return SafeStaticSegmentSet::Skip;
        };
        if seen.insert(StaticSegKey(seg.0)) {
            words.push(ByteBox(Box::from(seg.0)));
        }
    }
    if words.is_empty() {
        SafeStaticSegmentSet::Skip
    } else {
        SafeStaticSegmentSet::Words(words)
    }
}

/// Returns the maximum byte rarity score across `bytes`.
pub(super) fn max_byte_rarity(bytes: CompilerBytes<'_>) -> RarityScore {
    let mut best = RarityScore(0);
    for &byte in bytes.0 {
        let rarity = classify::byte_rarity(CompilerByte(byte));
        if rarity > best {
            best = rarity;
        }
    }
    best
}

/// Emits either a CI-escape regex screen or an exact-plus-escape literal group for safe segments.
pub(super) fn emit_static_name_segments(words: Vec<ByteBox>, buf: &mut ShapeScreenBuf<'_>) {
    let has_ascii_alpha = words
        .iter()
        .flat_map(|word| word.0.iter())
        .any(u8::is_ascii_alphabetic);
    if has_ascii_alpha {
        screening_policy::intern_regex_spec(
            RegexScreenSpec::CiAsciiEscape(words.into_boxed_slice()),
            buf,
        );
    } else {
        let raw_words: Box<[Box<[u8]>]> = words
            .into_iter()
            .map(|word| word.0)
            .chain([BACKSLASH_BYTES.into(), NON_ASCII_MARKER.into()])
            .collect();
        let mut lit_buf = LiteralScreenBuf {
            needles: buf.needles,
            groups: buf.groups,
        };
        screening_policy::push_literal_group(WordSlice(&raw_words), &mut lit_buf);
    }
}

/// Extracts literal or case-insensitive screen entries from a `StaticName` fact test.
///
/// Callers MUST invoke this ONLY when `static_name_raw_bytes == RawNameNormalization::VerbatimOrBackslashEscaped`.
pub(super) fn screen_static_name_fact(ft: &CompiledFactTest, buf: &mut ShapeScreenBuf<'_>) {
    match (ft.operator, &ft.expected) {
        (Comparison::Equal, CompiledFactConst::Bytes(bytes)) => {
            if let StaticScreenSegment::Word(seg) = safe_static_name_segment(CompilerBytes(bytes)) {
                emit_static_name_segments(vec![ByteBox(Box::from(seg.0))], buf);
            }
        }
        (Comparison::Equal, CompiledFactConst::BytesCi(bytes)) => {
            if let StaticScreenSegment::Word(seg) = safe_static_name_segment(CompilerBytes(bytes)) {
                screening_policy::intern_regex_spec(
                    RegexScreenSpec::CiAsciiEscape(Box::new([ByteBox(Box::from(seg.0))])),
                    buf,
                );
            }
        }
        (Comparison::In, CompiledFactConst::ByteSet(byte_set)) => {
            if let SafeStaticSegmentSet::Words(words) =
                collect_safe_static_segments(WordSlice(byte_set))
            {
                emit_static_name_segments(words, buf);
            }
        }
        (Comparison::In, CompiledFactConst::ByteSetCi(byte_set)) => {
            if let SafeStaticSegmentSet::Words(words) =
                collect_safe_static_segments(WordSlice(byte_set))
            {
                screening_policy::intern_regex_spec(
                    RegexScreenSpec::CiAsciiEscape(words.into_boxed_slice()),
                    buf,
                );
            }
        }
        (Comparison::Matches, CompiledFactConst::Regex(re)) => match &**re {
            CompiledRegex::StartsWith(affix) | CompiledRegex::EndsWith(affix) => {
                if !affix.is_empty()
                    && affix.len() >= 2
                    && affix.iter().all(|&byte| {
                        byte.is_ascii()
                            && !byte.is_ascii_alphabetic()
                            && !matches!(byte, b'\'' | b'"' | b'.' | b' ' | b'\t' | b'\r' | b'\n')
                    })
                    && affix.iter().any(|byte| matches!(byte, b'_' | b'$' | b'-'))
                {
                    let words: [Box<[u8]>; 3] = [
                        Box::from(affix.as_ref()),
                        BACKSLASH_BYTES.into(),
                        NON_ASCII_MARKER.into(),
                    ];
                    let mut lit_buf = LiteralScreenBuf {
                        needles: buf.needles,
                        groups: buf.groups,
                    };
                    screening_policy::push_literal_group(WordSlice(&words), &mut lit_buf);
                } else if let StaticScreenSegment::Word(seg) =
                    safe_static_name_segment(CompilerBytes(affix))
                {
                    screening_policy::intern_regex_spec(
                        RegexScreenSpec::CiAsciiEscape(Box::new([ByteBox(Box::from(seg.0))])),
                        buf,
                    );
                } else {
                    // Affix is not selective enough or contains only non-verbatim bytes.
                }
            }
            CompiledRegex::Full(data) => match regex_syntax::parse(data.regex.0.as_str()) {
                Ok(hir) => {
                    if let CiAsciiWords::Words(words) = regex_opt::extract_ci_ascii_words(&hir)
                        && !words.is_empty()
                        && words.len() <= 6
                    {
                        let raw: Vec<Box<[u8]>> = words.into_iter().map(|word| word.0).collect();
                        if let SafeStaticSegmentSet::Words(safe) =
                            collect_safe_static_segments(WordSlice(&raw))
                        {
                            screening_policy::intern_regex_spec(
                                RegexScreenSpec::CiAsciiEscape(safe.into_boxed_slice()),
                                buf,
                            );
                        }
                    }
                }
                Err(..) => {}
            },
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
fn pick_rare_decoded_byte(bytes: CompilerBytes<'_>) -> CompilerByte {
    let mut best = 0_u8;
    let mut best_rarity = RarityScore(0);
    for &byte in bytes.0 {
        if screening_policy::is_rare_decoded_byte(CompilerByte(byte)) == Flag::Raised {
            let rarity = classify::byte_rarity(CompilerByte(byte));
            if best == 0 || rarity > best_rarity {
                best = byte;
                best_rarity = rarity;
            }
        }
    }
    CompilerByte(best)
}

/// Returns [`Flag::Raised`] if `bytes` is a safe multi-byte printable ASCII literal whose bytes
/// cannot be produced by single-character escapes (`\n`, `\"`, `\/`, `\\`, `''`, or folded space).
fn is_safe_decoded_multi_word(bytes: CompilerBytes<'_>) -> Flag {
    if bytes.0.len() < 3 {
        return Flag::Lowered;
    }
    for &byte in bytes.0 {
        if !(0x21..=0x7E).contains(&byte) || matches!(byte, b'"' | b'\'' | b'\\' | b'/') {
            return Flag::Lowered;
        }
    }
    Flag::Raised
}

/// Resets `collector.words` with bounded capacity retention and appends typed escape sentinels.
pub(super) fn append_typed_decoded_sentinels(
    introducers: EscapeIntroducers,
    words: &mut DecodedWordBuf,
) {
    match introducers {
        EscapeIntroducers::UnicodeEscapeOnly => {
            words.0.push(Box::new(ESCAPE_LOWER_U));
        }
        EscapeIntroducers::HexUnicodeOrLineJoin => {
            words.0.push(Box::new(ESCAPE_LOWER_X));
            words.0.push(Box::new(ESCAPE_LOWER_U));
            words.0.push(Box::new(ESCAPE_UPPER_U));
            words.0.push(Box::new(ESCAPE_NEWLINE));
            words.0.push(Box::new(ESCAPE_CR));
        }
        EscapeIntroducers::None
        | EscapeIntroducers::Backslash
        | EscapeIntroducers::BackslashAndAmpersand
        | EscapeIntroducers::DoubledQuote => {}
    }
}

/// Populates `collector.words` with a typed decoded-string word group when all words are safe.
pub(super) fn try_fill_typed_decoded_words(
    words_in: WordSlice<'_>,
    introducers: EscapeIntroducers,
    collector: &mut RareDecodedBuf,
) -> Flag {
    const RETAIN_CAP: usize = 16;
    if !matches!(
        introducers,
        EscapeIntroducers::UnicodeEscapeOnly | EscapeIntroducers::HexUnicodeOrLineJoin
    ) || words_in.0.is_empty()
        || words_in.0.len() > 4
    {
        return Flag::Lowered;
    }
    for word in words_in.0 {
        if is_safe_decoded_multi_word(CompilerBytes(word)) == Flag::Lowered {
            return Flag::Lowered;
        }
    }
    collector.words.0.clear();
    if collector.words.0.capacity() > RETAIN_CAP {
        collector.words.0.shrink_to(RETAIN_CAP);
    }
    for word in words_in.0 {
        collector.words.0.push(Box::from(word.as_ref()));
    }
    append_typed_decoded_sentinels(introducers, &mut collector.words);
    Flag::Raised
}

/// Populates `collector.words` from one HIR needle disjunction under typed escape grammars.
pub(super) fn try_fill_typed_decoded_alts(
    alts: &[CompiledNeedle],
    introducers: EscapeIntroducers,
    collector: &mut RareDecodedBuf,
) -> Flag {
    const RETAIN_CAP: usize = 16;
    if !matches!(
        introducers,
        EscapeIntroducers::UnicodeEscapeOnly | EscapeIntroducers::HexUnicodeOrLineJoin
    ) || alts.is_empty()
        || alts.len() > 4
    {
        return Flag::Lowered;
    }
    collector.words.0.clear();
    if collector.words.0.capacity() > RETAIN_CAP {
        collector.words.0.shrink_to(RETAIN_CAP);
    }
    for alt in alts {
        match alt {
            CompiledNeedle::Finder(bytes, _)
                if is_safe_decoded_multi_word(CompilerBytes(bytes)) == Flag::Raised =>
            {
                collector.words.0.push(Box::from(bytes.as_ref()));
            }
            CompiledNeedle::Finder(_, _)
            | CompiledNeedle::Byte(_)
            | CompiledNeedle::Empty
            | CompiledNeedle::NonAscii => return Flag::Lowered,
        }
    }
    append_typed_decoded_sentinels(introducers, &mut collector.words);
    Flag::Raised
}

/// Resets the deduplication mask and rare byte buffer for the next disjunction.
pub(super) fn reset_rare_decoded(collector: &mut RareDecodedBuf) {
    const RETAIN_CAP: usize = 16;
    collector.seen_mask = FirstByteMask([0_u64; 2]);
    collector.rares.clear();
    if collector.rares.capacity() > RETAIN_CAP {
        collector.rares.shrink_to(RETAIN_CAP);
    }
}

/// Records an ASCII byte into `collector` if not yet present in `collector.seen_mask`.
pub(super) fn record_rare_decoded_unique(byte: CompilerByte, collector: &mut RareDecodedBuf) {
    let word_idx = usize::from(byte.0 >> WORD_SHIFT);
    let bit = 1_u64 << (byte.0 & WORD_MASK);
    if let Some(word) = collector.seen_mask.0.get_mut(word_idx)
        && (*word & bit) == 0
    {
        *word |= bit;
        collector.rares.push(byte);
    }
}

/// Collects deduplicated rare decoded bytes across `slices`, returning `Flag::Lowered` on any miss.
pub(super) fn collect_rare_decoded_set(
    slices: WordSlice<'_>,
    collector: &mut RareDecodedBuf,
) -> Flag {
    if slices.0.is_empty() || slices.0.len() > 4 {
        return Flag::Lowered;
    }
    reset_rare_decoded(collector);
    for bytes in slices.0 {
        let rare = pick_rare_decoded_byte(CompilerBytes(bytes));
        if rare.0 == 0 {
            return Flag::Lowered;
        }
        record_rare_decoded_unique(rare, collector);
    }
    Flag::Raised
}

/// Collects deduplicated rare decoded bytes from one HIR needle disjunction.
pub(super) fn collect_rare_decoded_alts(
    alts: &[CompiledNeedle],
    collector: &mut RareDecodedBuf,
) -> Flag {
    reset_rare_decoded(collector);
    for alt in alts {
        let rare = match alt {
            CompiledNeedle::Byte(byte) => pick_rare_decoded_byte(CompilerBytes(&[*byte])),
            CompiledNeedle::Finder(bytes, _) => pick_rare_decoded_byte(CompilerBytes(bytes)),
            CompiledNeedle::Empty | CompiledNeedle::NonAscii => CompilerByte(0),
        };
        if rare.0 == 0 {
            return Flag::Lowered;
        }
        record_rare_decoded_unique(rare, collector);
    }
    Flag::Raised
}

/// Populates `collector.words` with collected rare bytes and capability-derived escape sentinels.
pub(super) fn fill_rare_decoded_words(
    introducers: EscapeIntroducers,
    collector: &mut RareDecodedBuf,
) -> Flag {
    const RETAIN_CAP: usize = 16;
    if collector.rares.is_empty() || collector.rares.len() > 4 {
        return Flag::Lowered;
    }
    if introducers == EscapeIntroducers::DoubledQuote {
        for &byte in &collector.rares {
            if matches!(byte.0, b'\'' | b'"') {
                return Flag::Lowered;
            }
        }
    }
    collector.words.0.clear();
    if collector.words.0.capacity() > RETAIN_CAP {
        collector.words.0.shrink_to(RETAIN_CAP);
    }
    for &byte in &collector.rares {
        collector.words.0.push(Box::new([byte.0]));
    }
    match introducers {
        EscapeIntroducers::None => {}
        EscapeIntroducers::UnicodeEscapeOnly => {
            collector.words.0.push(Box::new(ESCAPE_LOWER_U));
        }
        EscapeIntroducers::HexUnicodeOrLineJoin => {
            collector.words.0.push(Box::new(ESCAPE_LOWER_X));
            collector.words.0.push(Box::new(ESCAPE_LOWER_U));
            collector.words.0.push(Box::new(ESCAPE_UPPER_U));
        }
        EscapeIntroducers::Backslash | EscapeIntroducers::DoubledQuote => {
            collector.words.0.push(BACKSLASH_BYTES.into());
        }
        EscapeIntroducers::BackslashAndAmpersand => {
            collector.words.0.push(BACKSLASH_BYTES.into());
            collector.words.0.push(Box::new(ESCAPE_AMPERSAND));
        }
    }
    Flag::Raised
}

/// Extracts sound file-level screen groups from a `StringDecoded` fact test.
///
/// Callers MUST invoke this ONLY when `string_decoded_source == StringDecodedSource::LocalSpan`.
/// Escape sentinels are derived purely from `introducers`.
pub(super) fn screen_string_decoded_fact(
    ft: &CompiledFactTest,
    introducers: EscapeIntroducers,
    buf: &mut LiteralScreenBuf<'_>,
) {
    let mut collector = RareDecodedBuf {
        seen_mask: FirstByteMask([0_u64; 2]),
        rares: Vec::with_capacity(4),
        words: DecodedWordBuf(Vec::with_capacity(9)),
    };
    match (ft.operator, &ft.expected) {
        (Comparison::Equal, CompiledFactConst::Bytes(bytes)) => {
            if try_fill_typed_decoded_words(
                WordSlice(slice::from_ref(bytes)),
                introducers,
                &mut collector,
            ) == Flag::Raised
            {
                screening_policy::push_literal_group(WordSlice(&collector.words.0), buf);
            } else {
                let rare = pick_rare_decoded_byte(CompilerBytes(bytes));
                if rare.0 != 0 {
                    record_rare_decoded_unique(rare, &mut collector);
                    if fill_rare_decoded_words(introducers, &mut collector) == Flag::Raised {
                        screening_policy::push_literal_group(WordSlice(&collector.words.0), buf);
                    }
                }
            }
        }
        (Comparison::In, CompiledFactConst::ByteSet(byte_set)) => {
            if try_fill_typed_decoded_words(WordSlice(byte_set), introducers, &mut collector)
                == Flag::Raised
                || (collect_rare_decoded_set(WordSlice(byte_set), &mut collector) == Flag::Raised
                    && fill_rare_decoded_words(introducers, &mut collector) == Flag::Raised)
            {
                screening_policy::push_literal_group(WordSlice(&collector.words.0), buf);
            }
        }
        (Comparison::Matches, CompiledFactConst::Regex(re)) => match &**re {
            CompiledRegex::StartsWith(prefix) | CompiledRegex::EndsWith(prefix) => {
                if try_fill_typed_decoded_words(
                    WordSlice(slice::from_ref(prefix)),
                    introducers,
                    &mut collector,
                ) == Flag::Raised
                {
                    screening_policy::push_literal_group(WordSlice(&collector.words.0), buf);
                } else {
                    let rare = pick_rare_decoded_byte(CompilerBytes(prefix));
                    if rare.0 != 0 {
                        record_rare_decoded_unique(rare, &mut collector);
                        if fill_rare_decoded_words(introducers, &mut collector) == Flag::Raised {
                            screening_policy::push_literal_group(
                                WordSlice(&collector.words.0),
                                buf,
                            );
                        }
                    }
                }
            }
            CompiledRegex::ExactOneOf(alts) => {
                if try_fill_typed_decoded_words(WordSlice(alts), introducers, &mut collector)
                    == Flag::Raised
                    || (collect_rare_decoded_set(WordSlice(alts), &mut collector) == Flag::Raised
                        && fill_rare_decoded_words(introducers, &mut collector) == Flag::Raised)
                {
                    screening_policy::push_literal_group(WordSlice(&collector.words.0), buf);
                }
            }
            CompiledRegex::AnyAsciiOrWords(data) if data.mask == [0, 0] => {
                if try_fill_typed_decoded_words(WordSlice(&data.words), introducers, &mut collector)
                    == Flag::Raised
                    || (collect_rare_decoded_set(WordSlice(&data.words), &mut collector)
                        == Flag::Raised
                        && fill_rare_decoded_words(introducers, &mut collector) == Flag::Raised)
                {
                    screening_policy::push_literal_group(WordSlice(&collector.words.0), buf);
                }
            }
            CompiledRegex::Full(data) => match regex_syntax::parse(data.regex.0.as_str()) {
                Ok(hir) => {
                    let mut tmp = Vec::new();
                    regex_opt::extract_hir_needles(&hir, &mut tmp);
                    for RequiredNeedle::AnyOf(alts) in &tmp {
                        if alts.is_empty() || alts.len() > 4 {
                            continue;
                        }
                        if try_fill_typed_decoded_alts(alts, introducers, &mut collector)
                            == Flag::Raised
                            || (collect_rare_decoded_alts(alts, &mut collector) == Flag::Raised
                                && fill_rare_decoded_words(introducers, &mut collector)
                                    == Flag::Raised)
                        {
                            screening_policy::push_literal_group(
                                WordSlice(&collector.words.0),
                                buf,
                            );
                        }
                    }
                }
                Err(..) => {}
            },
            CompiledRegex::SingleByteClass(_)
            | CompiledRegex::PrefixAsciiClass(_)
            | CompiledRegex::AnyAsciiOrWords(_)
            | CompiledRegex::StartsWithOneOf(_) => {}
        },
        _ => {}
    }
}

/// Extracts raw-source literal and case-insensitive screen entries from pushed `Text` regexes.
pub(super) fn screen_shape_matches(matches: &[CompiledRegex], buf: &mut ShapeScreenBuf<'_>) {
    for re in matches {
        match re {
            CompiledRegex::StartsWith(affix) | CompiledRegex::EndsWith(affix) => {
                let mut lit_buf = LiteralScreenBuf {
                    needles: buf.needles,
                    groups: buf.groups,
                };
                screening_policy::screen_words(WordSlice(slice::from_ref(affix)), &mut lit_buf);
            }
            CompiledRegex::ExactOneOf(alts) => {
                let mut lit_buf = LiteralScreenBuf {
                    needles: buf.needles,
                    groups: buf.groups,
                };
                screening_policy::screen_words(WordSlice(alts), &mut lit_buf);
            }
            CompiledRegex::StartsWithOneOf(data) => {
                let mut lit_buf = LiteralScreenBuf {
                    needles: buf.needles,
                    groups: buf.groups,
                };
                screening_policy::screen_words(WordSlice(&data.prefixes), &mut lit_buf);
            }
            CompiledRegex::PrefixAsciiClass(data) if !data.prefix.is_empty() => {
                let mut lit_buf = LiteralScreenBuf {
                    needles: buf.needles,
                    groups: buf.groups,
                };
                screening_policy::screen_words(
                    WordSlice(slice::from_ref(&data.prefix)),
                    &mut lit_buf,
                );
            }
            CompiledRegex::AnyAsciiOrWords(data)
                if data.mask == [0, 0] && !data.words.is_empty() =>
            {
                let mut lit_buf = LiteralScreenBuf {
                    needles: buf.needles,
                    groups: buf.groups,
                };
                screening_policy::screen_words(WordSlice(&data.words), &mut lit_buf);
            }
            CompiledRegex::Full(data) => {
                screening_policy::screen_pos_regex_with_ci(CompilerStr(data.regex.0.as_str()), buf);
            }
            CompiledRegex::SingleByteClass(_)
            | CompiledRegex::PrefixAsciiClass(_)
            | CompiledRegex::AnyAsciiOrWords(_) => {}
        }
    }
}
