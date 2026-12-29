//! Nested-shape literal, regex, and syntax-fact pre-parse screening extractors.

use super::super::super::constants::{BACKSLASH_BYTES, NON_ASCII_MARKER, WORD_MASK, WORD_SHIFT};
use super::super::super::types::{
    ByteBox, ByteSliceRef, CiAsciiWords, CompilerByte, CompilerStr, RarityScore, RegexScreenSpec,
    WordSlice,
};
use super::super::{classify, regex_opt, screening_policy};
use super::{LiteralScreenSink, ShapeScreenSink, is_rare_decoded_byte};
use crate::direct_match::concepts::vm_ir::schema::{
    CompiledFactConst, CompiledFactTest, CompiledNeedle, CompiledRegex, RequiredNeedle,
};
use rustc_hash::FxHashSet;
use ryo_language::Flag;
use ryo_plan::pattern_plan::types::Comparison;
use ryo_relations::description::types::EscapeIntroducers;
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

/// Extracts literal screen groups from a `BindingTarget` fact test.
///
/// Callers MUST invoke this ONLY when `capabilities.binding_target_source == BindingTargetSource::Verbatim`
/// and `capabilities.static_name_raw_bytes == RawNameNormalization::VerbatimOrBackslashEscaped`.
pub(super) fn screen_binding_target_fact(ft: &CompiledFactTest, sink: &mut LiteralScreenSink<'_>) {
    match (ft.operator, &ft.expected) {
        (Comparison::Equal, CompiledFactConst::Bytes(bytes))
            if ok_ident(ByteSliceRef(bytes)) == Flag::Raised =>
        {
            let words: [Box<[u8]>; 3] = [
                bytes.clone(),
                BACKSLASH_BYTES.into(),
                NON_ASCII_MARKER.into(),
            ];
            sink.push_group(WordSlice(&words));
        }
        (Comparison::In, CompiledFactConst::ByteSet(byte_set))
            if !byte_set.is_empty()
                && byte_set.len() <= 6
                && byte_set
                    .iter()
                    .all(|bytes| ok_ident(ByteSliceRef(bytes)) == Flag::Raised) =>
        {
            let mut words: Vec<Box<[u8]>> = byte_set.to_vec();
            words.push(BACKSLASH_BYTES.into());
            words.push(NON_ASCII_MARKER.into());
            sink.push_group(WordSlice(&words));
        }
        _ => {}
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

/// Single-pass scan splitting `bytes` on `[.'" \t\r\n]` and picking the highest-value safe segment.
fn safe_static_name_segment(bytes: &[u8]) -> StaticScreenSegment<'_> {
    let mut best = StaticScreenSegment::Skip;
    let mut best_score = (0_usize, RarityScore(0));
    let mut seg_start = 0_usize;
    let mut first_ok = false;
    let mut ok_chars = true;
    let mut has_ident_hint = false;
    let mut seg_rarity = RarityScore(0);
    for idx in 0..=bytes.len() {
        let sep = match bytes.get(idx) {
            Some(&byte) => matches!(byte, b'\'' | b'"' | b'.' | b' ' | b'\t' | b'\r' | b'\n'),
            None => true,
        };
        if sep {
            let seg_len = idx - seg_start;
            let len_ok = seg_len >= 5 || (seg_len >= 4 && has_ident_hint);
            if first_ok && ok_chars && len_ok {
                let score = (seg_len, seg_rarity);
                let replace = match best {
                    StaticScreenSegment::Skip => true,
                    StaticScreenSegment::Word(_) => score > best_score,
                };
                if replace && let Some(seg) = bytes.get(seg_start..idx) {
                    best = StaticScreenSegment::Word(seg);
                    best_score = score;
                }
            }
            seg_start = idx + 1;
            first_ok = false;
            ok_chars = true;
            has_ident_hint = false;
            seg_rarity = RarityScore(0);
        } else if let Some(&byte) = bytes.get(idx) {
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
            // Unreachable: `sep` is true whenever `idx == bytes.len()`.
        }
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

/// Returns the maximum byte rarity score across `bytes`.
pub(super) fn max_byte_rarity(bytes: &[u8]) -> RarityScore {
    let mut best = RarityScore(0);
    for &byte in bytes {
        let rarity = classify::byte_rarity(CompilerByte(byte));
        if rarity > best {
            best = rarity;
        }
    }
    best
}

/// Stateful helper emitting static-name screen segments into a `ShapeScreenSink`.
struct StaticNameEmitter<'a, 'b> {
    /// Target literal-and-regex screen sink.
    sink: &'a mut ShapeScreenSink<'b>,
}

impl StaticNameEmitter<'_, '_> {
    /// Emits either a CI-escape regex screen or an exact-plus-escape literal group for safe segments.
    fn emit(&mut self, words: Vec<ByteBox>) {
        let has_ascii_alpha = words
            .iter()
            .flat_map(|word| word.0.iter())
            .any(u8::is_ascii_alphabetic);
        if has_ascii_alpha {
            self.sink
                .intern_regex_spec(RegexScreenSpec::CiAsciiEscape(words.into_boxed_slice()));
        } else {
            let mut raw_words: Vec<Box<[u8]>> = words.into_iter().map(|word| word.0).collect();
            raw_words.push(BACKSLASH_BYTES.into());
            raw_words.push(NON_ASCII_MARKER.into());
            self.sink.literals().push_group(WordSlice(&raw_words));
        }
    }
}

/// Extracts literal or case-insensitive screen entries from a `StaticName` fact test.
///
/// Callers MUST invoke this ONLY when `static_name_raw_bytes == RawNameNormalization::VerbatimOrBackslashEscaped`.
pub(super) fn screen_static_name_fact(ft: &CompiledFactTest, sink: &mut ShapeScreenSink<'_>) {
    match (ft.operator, &ft.expected) {
        (Comparison::Equal, CompiledFactConst::Bytes(bytes)) => {
            if let StaticScreenSegment::Word(seg) = safe_static_name_segment(bytes) {
                StaticNameEmitter { sink }.emit(vec![ByteBox(seg.into())]);
            }
        }
        (Comparison::Equal, CompiledFactConst::BytesCi(bytes)) => {
            if let StaticScreenSegment::Word(seg) = safe_static_name_segment(bytes) {
                sink.intern_regex_spec(RegexScreenSpec::CiAsciiEscape(Box::new([ByteBox(
                    seg.into(),
                )])));
            }
        }
        (Comparison::In, CompiledFactConst::ByteSet(byte_set)) => {
            if let SafeStaticSegmentSet::Words(words) = collect_safe_static_segments(byte_set) {
                StaticNameEmitter { sink }.emit(words);
            }
        }
        (Comparison::In, CompiledFactConst::ByteSetCi(byte_set)) => {
            if let SafeStaticSegmentSet::Words(words) = collect_safe_static_segments(byte_set) {
                sink.intern_regex_spec(RegexScreenSpec::CiAsciiEscape(words.into_boxed_slice()));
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
                        affix.clone(),
                        BACKSLASH_BYTES.into(),
                        NON_ASCII_MARKER.into(),
                    ];
                    sink.literals().push_group(WordSlice(&words));
                } else if let StaticScreenSegment::Word(seg) = safe_static_name_segment(affix) {
                    sink.intern_regex_spec(RegexScreenSpec::CiAsciiEscape(Box::new([ByteBox(
                        seg.into(),
                    )])));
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
                        sink.intern_regex_spec(RegexScreenSpec::CiAsciiEscape(
                            safe.into_boxed_slice(),
                        ));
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
    let mut best = 0_u8;
    let mut best_rarity = RarityScore(0);
    for &byte in bytes {
        if is_rare_decoded_byte(byte) == Flag::Raised {
            let rarity = classify::byte_rarity(CompilerByte(byte));
            if best == 0 || rarity > best_rarity {
                best = byte;
                best_rarity = rarity;
            }
        }
    }
    CompilerByte(best)
}

/// Reusable accumulator deduplicating rare punctuation bytes for `StringDecoded` screening.
struct RareDecodedCollector {
    /// 128-bit ASCII deduplication bitmask.
    seen_mask: [u64; 2],
    /// Collected deduplicated rare punctuation bytes.
    rares: Vec<u8>,
}

/// Returns [`Flag::Raised`] if `bytes` is a safe multi-byte printable ASCII literal whose bytes
/// cannot be produced by single-character escapes (`\n`, `\"`, `\/`, `\\`, `''`, or folded space).
fn is_safe_decoded_multi_word(bytes: &[u8]) -> Flag {
    if bytes.len() < 3 {
        return Flag::Lowered;
    }
    for &byte in bytes {
        if !(0x21..=0x7E).contains(&byte) || matches!(byte, b'"' | b'\'' | b'\\' | b'/') {
            return Flag::Lowered;
        }
    }
    Flag::Raised
}

/// Appends capability-derived multi-byte escape sentinels for `UnicodeEscapeOnly` / `HexUnicodeOrLineJoin`.
fn push_typed_decoded_sentinels(introducers: EscapeIntroducers, words: &mut Vec<Box<[u8]>>) {
    match introducers {
        EscapeIntroducers::UnicodeEscapeOnly => {
            words.push(Box::new(*b"\\u"));
        }
        EscapeIntroducers::HexUnicodeOrLineJoin => {
            words.push(Box::new(*b"\\x"));
            words.push(Box::new(*b"\\u"));
            words.push(Box::new(*b"\\U"));
            words.push(Box::new(*b"\\\n"));
            words.push(Box::new(*b"\\\r"));
        }
        EscapeIntroducers::None
        | EscapeIntroducers::Backslash
        | EscapeIntroducers::BackslashAndAmpersand
        | EscapeIntroducers::DoubledQuote => {}
    }
}

/// Emits a full multi-byte decoded-string screen group under typed escape grammars when every
/// alternative is a safe printable ASCII literal, returning [`Flag::Raised`] if emitted.
fn try_push_typed_decoded_words(
    slices: &[&[u8]],
    introducers: EscapeIntroducers,
    sink: &mut LiteralScreenSink<'_>,
) -> Flag {
    if !matches!(
        introducers,
        EscapeIntroducers::UnicodeEscapeOnly | EscapeIntroducers::HexUnicodeOrLineJoin
    ) || slices.is_empty()
        || slices.len() > 4
    {
        return Flag::Lowered;
    }
    if slices
        .iter()
        .any(|word| is_safe_decoded_multi_word(word) == Flag::Lowered)
    {
        return Flag::Lowered;
    }
    let mut words: Vec<Box<[u8]>> = Vec::with_capacity(slices.len() + 5);
    for &word in slices {
        words.push(Box::from(word));
    }
    push_typed_decoded_sentinels(introducers, &mut words);
    sink.push_group(WordSlice(&words));
    Flag::Raised
}

/// Emits a full multi-byte decoded-string screen group from one HIR disjunction under typed escape grammars.
fn try_push_typed_decoded_alts(
    alts: &[CompiledNeedle],
    introducers: EscapeIntroducers,
    sink: &mut LiteralScreenSink<'_>,
) -> Flag {
    if !matches!(
        introducers,
        EscapeIntroducers::UnicodeEscapeOnly | EscapeIntroducers::HexUnicodeOrLineJoin
    ) || alts.is_empty()
        || alts.len() > 4
    {
        return Flag::Lowered;
    }
    let mut slices: Vec<&[u8]> = Vec::with_capacity(alts.len());
    for alt in alts {
        match alt {
            CompiledNeedle::Finder(bytes, _)
                if is_safe_decoded_multi_word(bytes) == Flag::Raised =>
            {
                slices.push(bytes.as_ref());
            }
            CompiledNeedle::Finder(_, _)
            | CompiledNeedle::Byte(_)
            | CompiledNeedle::Empty
            | CompiledNeedle::NonAscii => return Flag::Lowered,
        }
    }
    try_push_typed_decoded_words(&slices, introducers, sink)
}

impl RareDecodedCollector {
    /// Creates an empty collector sized for up to 4 decoded byte alternatives.
    fn new() -> Self {
        Self {
            seen_mask: [0_u64; 2],
            rares: Vec::with_capacity(4),
        }
    }

    /// Resets the deduplication mask and byte buffer for the next disjunction.
    fn reset(&mut self) {
        const RETAIN_CAP: usize = 16;
        self.seen_mask = [0_u64; 2];
        self.rares.clear();
        if self.rares.capacity() > RETAIN_CAP {
            self.rares.shrink_to(RETAIN_CAP);
        }
    }

    /// Records an ASCII byte if not yet present in `self.seen_mask`.
    fn record_unique(&mut self, byte: u8) {
        let word_idx = usize::from(byte >> WORD_SHIFT);
        let bit = 1_u64 << (byte & WORD_MASK);
        if let Some(word) = self.seen_mask.get_mut(word_idx)
            && (*word & bit) == 0
        {
            *word |= bit;
            self.rares.push(byte);
        }
    }

    /// Collects deduplicated rare decoded bytes across `slices`, returning `Flag::Lowered` on any miss.
    fn collect_set(&mut self, slices: &[Box<[u8]>]) -> Flag {
        if slices.is_empty() || slices.len() > 4 {
            return Flag::Lowered;
        }
        self.reset();
        for bytes in slices {
            let rare = pick_rare_decoded_byte(bytes);
            if rare.0 == 0 {
                return Flag::Lowered;
            }
            self.record_unique(rare.0);
        }
        Flag::Raised
    }

    /// Collects deduplicated rare decoded bytes from one HIR needle disjunction.
    fn collect_alts(&mut self, alts: &[CompiledNeedle]) -> Flag {
        self.reset();
        for alt in alts {
            let rare = match alt {
                CompiledNeedle::Byte(byte) => pick_rare_decoded_byte(&[*byte]),
                CompiledNeedle::Finder(bytes, _) => pick_rare_decoded_byte(bytes),
                CompiledNeedle::Empty | CompiledNeedle::NonAscii => CompilerByte(0),
            };
            if rare.0 == 0 {
                return Flag::Lowered;
            }
            self.record_unique(rare.0);
        }
        Flag::Raised
    }

    /// Pushes the collected rare bytes alongside capability-derived escape sentinels into `sink`.
    fn push_into(&self, introducers: EscapeIntroducers, sink: &mut LiteralScreenSink<'_>) {
        if self.rares.is_empty() || self.rares.len() > 4 {
            return;
        }
        if introducers == EscapeIntroducers::DoubledQuote
            && self.rares.iter().any(|&byte| matches!(byte, b'\'' | b'"'))
        {
            return;
        }
        let mut words: Vec<Box<[u8]>> = Vec::with_capacity(self.rares.len() + 3);
        for &byte in &self.rares {
            words.push(Box::new([byte]));
        }
        match introducers {
            EscapeIntroducers::None => {}
            EscapeIntroducers::UnicodeEscapeOnly => {
                words.push(Box::new(*b"\\u"));
            }
            EscapeIntroducers::HexUnicodeOrLineJoin => {
                words.push(Box::new(*b"\\x"));
                words.push(Box::new(*b"\\u"));
                words.push(Box::new(*b"\\U"));
            }
            EscapeIntroducers::Backslash | EscapeIntroducers::DoubledQuote => {
                words.push(BACKSLASH_BYTES.into());
            }
            EscapeIntroducers::BackslashAndAmpersand => {
                words.push(BACKSLASH_BYTES.into());
                words.push(Box::new(*b"&"));
            }
        }
        sink.push_group(WordSlice(&words));
    }
}

/// Extracts sound file-level screen groups from a `StringDecoded` fact test.
///
/// Callers MUST invoke this ONLY when `string_decoded_source == StringDecodedSource::LocalSpan`.
/// Escape sentinels are derived purely from `introducers`.
pub(super) fn screen_string_decoded_fact(
    ft: &CompiledFactTest,
    introducers: EscapeIntroducers,
    sink: &mut LiteralScreenSink<'_>,
) {
    let mut collector = RareDecodedCollector::new();
    match (ft.operator, &ft.expected) {
        (Comparison::Equal, CompiledFactConst::Bytes(bytes)) => {
            if try_push_typed_decoded_words(&[bytes.as_ref()], introducers, sink) == Flag::Lowered {
                let rare = pick_rare_decoded_byte(bytes);
                if rare.0 != 0 {
                    collector.record_unique(rare.0);
                    collector.push_into(introducers, sink);
                }
            }
        }
        (Comparison::In, CompiledFactConst::ByteSet(byte_set)) => {
            let refs: Vec<&[u8]> = byte_set.iter().map(Box::as_ref).collect();
            if try_push_typed_decoded_words(&refs, introducers, sink) == Flag::Lowered
                && collector.collect_set(byte_set) == Flag::Raised
            {
                collector.push_into(introducers, sink);
            }
        }
        (Comparison::Matches, CompiledFactConst::Regex(re)) => match &**re {
            CompiledRegex::StartsWith(prefix) | CompiledRegex::EndsWith(prefix) => {
                if try_push_typed_decoded_words(&[prefix.as_ref()], introducers, sink)
                    == Flag::Lowered
                {
                    let rare = pick_rare_decoded_byte(prefix);
                    if rare.0 != 0 {
                        collector.record_unique(rare.0);
                        collector.push_into(introducers, sink);
                    }
                }
            }
            CompiledRegex::ExactOneOf(alts) => {
                let refs: Vec<&[u8]> = alts.iter().map(Box::as_ref).collect();
                if try_push_typed_decoded_words(&refs, introducers, sink) == Flag::Lowered
                    && collector.collect_set(alts) == Flag::Raised
                {
                    collector.push_into(introducers, sink);
                }
            }
            CompiledRegex::AnyAsciiOrWords(data) if data.mask == [0, 0] => {
                let refs: Vec<&[u8]> = data.words.iter().map(Box::as_ref).collect();
                if try_push_typed_decoded_words(&refs, introducers, sink) == Flag::Lowered
                    && collector.collect_set(&data.words) == Flag::Raised
                {
                    collector.push_into(introducers, sink);
                }
            }
            CompiledRegex::Full(data) => {
                if let Ok(hir) = regex_syntax::parse(data.regex.as_str()) {
                    let mut tmp = Vec::new();
                    regex_opt::extract_hir_needles(&hir, &mut tmp);
                    for RequiredNeedle::AnyOf(alts) in &tmp {
                        if alts.is_empty() || alts.len() > 4 {
                            continue;
                        }
                        if try_push_typed_decoded_alts(alts, introducers, sink) == Flag::Lowered
                            && collector.collect_alts(alts) == Flag::Raised
                        {
                            collector.push_into(introducers, sink);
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
pub(super) fn screen_shape_matches(matches: &[CompiledRegex], sink: &mut ShapeScreenSink<'_>) {
    for re in matches {
        match re {
            CompiledRegex::StartsWith(affix) | CompiledRegex::EndsWith(affix) => {
                sink.literals()
                    .screen_words(WordSlice(slice::from_ref(affix)));
            }
            CompiledRegex::ExactOneOf(alts) => {
                sink.literals().screen_words(WordSlice(alts));
            }
            CompiledRegex::StartsWithOneOf(data) => {
                sink.literals().screen_words(WordSlice(&data.prefixes));
            }
            CompiledRegex::PrefixAsciiClass(data) if !data.prefix.is_empty() => {
                sink.literals()
                    .screen_words(WordSlice(slice::from_ref(&data.prefix)));
            }
            CompiledRegex::AnyAsciiOrWords(data)
                if data.mask == [0, 0] && !data.words.is_empty() =>
            {
                sink.literals().screen_words(WordSlice(&data.words));
            }
            CompiledRegex::Full(data) => {
                screening_policy::screen_pos_regex_with_ci(CompilerStr(data.regex.as_str()), sink);
            }
            CompiledRegex::SingleByteClass(_)
            | CompiledRegex::PrefixAsciiClass(_)
            | CompiledRegex::AnyAsciiOrWords(_) => {}
        }
    }
}
