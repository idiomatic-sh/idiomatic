//! Fact-based required substring needle extraction (`StaticName` and `StringDecoded`).

use super::super::super::super::constants::{ASCII_LIMIT, BACKSLASH_BYTES, WORD_MASK, WORD_SHIFT};
use super::super::super::super::types::CompilerByte;
use super::super::super::{classify, regex_opt};
use crate::direct_match::concepts::vm_ir::schema::{
    CompiledFactConst, CompiledFactTest, CompiledNeedle, CompiledRegex, RequiredNeedle,
};
use ryo_language::{Flag, SyntaxProperty};
use ryo_plan::pattern_plan::types::Comparison;
use ryo_relations::description::types::{
    EscapeIntroducers, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
};

/// Retained scratch capacity cap for reusable needle vectors.
const MAX_FACT_SCRATCH: usize = 16;

/// Returns [`Flag::Raised`] if `byte` may not appear verbatim in raw source under
/// `VerbatimOrBackslashEscaped` (YAML `'' -> '` escapes, folded block whitespace, or
/// TOML/Python dotted-name whitespace/quotes).
const fn is_non_verbatim_static_byte(byte: u8) -> Flag {
    if matches!(byte, b'\'' | b'"' | b'.' | b' ' | b'\t' | b'\r' | b'\n') {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Checks whether a static-name literal is ASCII, non-alphabetic, verbatim, and starts with `_` or `$`.
fn is_case_invariant_static(bytes: &[u8]) -> Flag {
    let Some(&first) = bytes.first() else {
        return Flag::Lowered;
    };
    if !matches!(first, b'_' | b'$') {
        return Flag::Lowered;
    }
    for &byte in bytes {
        if !byte.is_ascii()
            || byte.is_ascii_alphabetic()
            || is_non_verbatim_static_byte(byte) == Flag::Raised
        {
            return Flag::Lowered;
        }
    }
    Flag::Raised
}

/// Checks whether a static-name affix is non-empty, ASCII, non-alphabetic, verbatim, and contains `_`/`$`/`-`.
fn is_case_invariant_affix(bytes: &[u8]) -> Flag {
    if bytes.is_empty() {
        return Flag::Lowered;
    }
    let mut has_delim = Flag::Lowered;
    for &byte in bytes {
        if !byte.is_ascii()
            || byte.is_ascii_alphabetic()
            || is_non_verbatim_static_byte(byte) == Flag::Raised
        {
            return Flag::Lowered;
        }
        if matches!(byte, b'_' | b'$' | b'-') {
            has_delim = Flag::Raised;
        }
    }
    has_delim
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

/// Appends multi-byte escape sentinel needles for typed decoded-string multi-word checks.
fn push_typed_multi_sentinels(introducers: EscapeIntroducers, out: &mut Vec<CompiledNeedle>) {
    match introducers {
        EscapeIntroducers::UnicodeEscapeOnly => {
            out.push(CompiledNeedle::from(Box::<[u8]>::from(*b"\\u")));
        }
        EscapeIntroducers::HexUnicodeOrLineJoin => {
            out.push(CompiledNeedle::from(Box::<[u8]>::from(*b"\\x")));
            out.push(CompiledNeedle::from(Box::<[u8]>::from(*b"\\u")));
            out.push(CompiledNeedle::from(Box::<[u8]>::from(*b"\\U")));
            out.push(CompiledNeedle::from(Box::<[u8]>::from(*b"\\\n")));
            out.push(CompiledNeedle::from(Box::<[u8]>::from(*b"\\\r")));
        }
        EscapeIntroducers::None
        | EscapeIntroducers::Backslash
        | EscapeIntroducers::BackslashAndAmpersand
        | EscapeIntroducers::DoubledQuote => {}
    }
}

/// Appends capability-derived single-byte escape sentinel needles for `StringDecoded` screening.
fn push_escape_sentinels(introducers: EscapeIntroducers, out: &mut Vec<CompiledNeedle>) {
    match introducers {
        EscapeIntroducers::None => {}
        EscapeIntroducers::UnicodeEscapeOnly => {
            out.push(CompiledNeedle::from(Box::<[u8]>::from(*b"\\u")));
        }
        EscapeIntroducers::HexUnicodeOrLineJoin => {
            out.push(CompiledNeedle::from(Box::<[u8]>::from(*b"\\x")));
            out.push(CompiledNeedle::from(Box::<[u8]>::from(*b"\\u")));
            out.push(CompiledNeedle::from(Box::<[u8]>::from(*b"\\U")));
        }
        EscapeIntroducers::Backslash | EscapeIntroducers::DoubledQuote => {
            out.push(CompiledNeedle::Byte(b'\\'));
        }
        EscapeIntroducers::BackslashAndAmpersand => {
            out.push(CompiledNeedle::Byte(b'\\'));
            out.push(CompiledNeedle::Byte(b'&'));
        }
    }
}

/// Picks the rarest unescaped ASCII content byte from a decoded string literal under `introducers`.
fn pick_decoded_rare_byte(bytes: &[u8], introducers: EscapeIntroducers) -> CompilerByte {
    let mut best = 0_u8;
    let mut best_rar = 0_u8;
    let mut found = Flag::Lowered;
    for &byte in bytes {
        let excluded_escape = match introducers {
            EscapeIntroducers::None => false,
            EscapeIntroducers::UnicodeEscapeOnly
            | EscapeIntroducers::HexUnicodeOrLineJoin
            | EscapeIntroducers::Backslash
            | EscapeIntroducers::DoubledQuote => byte == b'\\',
            EscapeIntroducers::BackslashAndAmpersand => matches!(byte, b'\\' | b'&'),
        };
        if byte < ASCII_LIMIT
            && !excluded_escape
            && !matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | b'\'' | b'"')
        {
            let rar = classify::byte_rarity(CompilerByte(byte)).0;
            if found == Flag::Lowered || rar >= best_rar {
                best = byte;
                best_rar = rar;
                found = Flag::Raised;
            }
        }
    }
    if found == Flag::Raised {
        CompilerByte(best)
    } else {
        CompilerByte(0)
    }
}

/// Reusable scratch buffers for fact-test needle extraction.
pub(super) struct FactNeedleScratch {
    /// Reusable buffer for building needle disjunction slices.
    alts: Vec<CompiledNeedle>,
    /// Reusable buffer for deduplicated rare decoded bytes.
    rares: Vec<u8>,
    /// Reusable buffer for HIR literal extraction on decoded regexes.
    hir_needles: Vec<RequiredNeedle>,
}

impl FactNeedleScratch {
    /// Creates reusable scratch buffers for fact-test needle extraction.
    pub(super) fn with_capacity() -> Self {
        Self {
            alts: Vec::with_capacity(8),
            rares: Vec::with_capacity(8),
            hir_needles: Vec::with_capacity(8),
        }
    }

    /// Extracts required needles from all `StaticName` and `StringDecoded` fact tests on a shape.
    pub(super) fn collect_fact_tests(
        &mut self,
        fact_tests: &[CompiledFactTest],
        capabilities: ProviderCapabilities,
        out: &mut Vec<RequiredNeedle>,
    ) {
        let mut sink = FactNeedleSink {
            out,
            scratch: self,
            escape_introducers: capabilities.escape_introducers,
        };
        for ft in fact_tests {
            if ft.property == SyntaxProperty::StaticName
                && capabilities.static_name_raw_bytes
                    == RawNameNormalization::VerbatimOrBackslashEscaped
            {
                sink.collect_static_name(ft);
            } else if ft.property == SyntaxProperty::StringDecoded
                && capabilities.string_decoded_source == StringDecodedSource::LocalSpan
            {
                sink.collect_string_decoded(ft);
            } else {
                // Other syntax properties do not yield sound raw-byte needles.
            }
        }
    }
}

/// Scoped sink collecting fact-test needles into `out` while reusing `FactNeedleScratch`.
struct FactNeedleSink<'a> {
    /// Destination required-needle pool.
    out: &'a mut Vec<RequiredNeedle>,
    /// Reusable scratch buffers owned by the caller's lifter.
    scratch: &'a mut FactNeedleScratch,
    /// Sound escape introducer bytes advertised by the language provider.
    escape_introducers: EscapeIntroducers,
}

impl FactNeedleSink<'_> {
    /// Pushes a decoded-string needle disjunction alongside capability-derived escape sentinels.
    fn push_decoded_bytes(&mut self, bytes: &[u8]) {
        if bytes.is_empty() || bytes.len() > 5 {
            return;
        }
        if self.escape_introducers == EscapeIntroducers::DoubledQuote
            && bytes.iter().any(|&byte| matches!(byte, b'\'' | b'"'))
        {
            return;
        }
        self.scratch.alts.clear();
        self.scratch.alts.shrink_to(MAX_FACT_SCRATCH);
        for &byte in bytes {
            self.scratch.alts.push(CompiledNeedle::Byte(byte));
        }
        push_escape_sentinels(self.escape_introducers, &mut self.scratch.alts);
        let boxed: Box<[CompiledNeedle]> = self.scratch.alts.drain(..).collect();
        classify::add_needle(self.out, RequiredNeedle::AnyOf(boxed));
    }

    /// Collects rare decoded bytes across `slices` and pushes them as a needle group when all match.
    fn push_decoded_slice_set(&mut self, slices: &[Box<[u8]>]) {
        if slices.is_empty() || slices.len() > 5 {
            return;
        }
        self.scratch.rares.clear();
        self.scratch.rares.shrink_to(MAX_FACT_SCRATCH);
        let mut seen_mask = [0_u64; 2];
        for bytes in slices {
            let rare = pick_decoded_rare_byte(bytes, self.escape_introducers);
            if rare.0 == 0 {
                return;
            }
            let word_idx = usize::from(rare.0 >> WORD_SHIFT);
            let bit = 1_u64 << (rare.0 & WORD_MASK);
            if let Some(word) = seen_mask.get_mut(word_idx)
                && (*word & bit) == 0
            {
                *word |= bit;
                self.scratch.rares.push(rare.0);
            }
        }
        if !self.scratch.rares.is_empty() && self.scratch.rares.len() <= 5 {
            self.scratch.alts.clear();
            self.scratch.alts.shrink_to(MAX_FACT_SCRATCH);
            for &byte in &self.scratch.rares {
                self.scratch.alts.push(CompiledNeedle::Byte(byte));
            }
            push_escape_sentinels(self.escape_introducers, &mut self.scratch.alts);
            let boxed: Box<[CompiledNeedle]> = self.scratch.alts.drain(..).collect();
            classify::add_needle(self.out, RequiredNeedle::AnyOf(boxed));
        }
    }

    /// Extracts required decoded-string needles from a full regex pattern via HIR literal extraction.
    fn collect_decoded_regex_hir(&mut self, pat_str: &str) {
        let Ok(hir) = regex_syntax::parse(pat_str) else {
            return;
        };
        self.scratch.hir_needles.clear();
        self.scratch.hir_needles.shrink_to(MAX_FACT_SCRATCH);
        regex_opt::extract_hir_needles(&hir, &mut self.scratch.hir_needles);
        let mut group_idx = 0_usize;
        let mut alt_idx = 0_usize;
        let mut seen_mask = [0_u64; 2];
        self.scratch.rares.clear();
        self.scratch.rares.shrink_to(MAX_FACT_SCRATCH);
        while let Some(RequiredNeedle::AnyOf(alts)) = self.scratch.hir_needles.get(group_idx) {
            if alts.is_empty() || alts.len() > 5 {
                group_idx += 1;
                alt_idx = 0;
                seen_mask = [0_u64; 2];
                self.scratch.rares.clear();
                self.scratch.rares.shrink_to(MAX_FACT_SCRATCH);
                continue;
            }
            if alt_idx == 0
                && matches!(
                    self.escape_introducers,
                    EscapeIntroducers::UnicodeEscapeOnly | EscapeIntroducers::HexUnicodeOrLineJoin
                )
                && alts.iter().all(|alt| {
                    matches!(
                        alt,
                        CompiledNeedle::Finder(bytes, _)
                            if is_safe_decoded_multi_word(bytes) == Flag::Raised
                    )
                })
            {
                self.scratch.alts.clear();
                self.scratch.alts.shrink_to(MAX_FACT_SCRATCH);
                for alt in alts {
                    if let CompiledNeedle::Finder(bytes, _) = alt {
                        self.scratch.alts.push(CompiledNeedle::from(bytes.clone()));
                    }
                }
                push_typed_multi_sentinels(self.escape_introducers, &mut self.scratch.alts);
                let group: Box<[CompiledNeedle]> = self.scratch.alts.drain(..).collect();
                classify::add_needle(self.out, RequiredNeedle::AnyOf(group));
                group_idx += 1;
                continue;
            }
            if let Some(alt) = alts.get(alt_idx) {
                let rare = match alt {
                    CompiledNeedle::Byte(byte) => {
                        pick_decoded_rare_byte(&[*byte], self.escape_introducers)
                    }
                    CompiledNeedle::Finder(bytes, _) => {
                        pick_decoded_rare_byte(bytes, self.escape_introducers)
                    }
                    CompiledNeedle::Empty | CompiledNeedle::NonAscii => CompilerByte(0),
                };
                if rare.0 == 0 {
                    group_idx += 1;
                    alt_idx = 0;
                    seen_mask = [0_u64; 2];
                    self.scratch.rares.clear();
                    self.scratch.rares.shrink_to(MAX_FACT_SCRATCH);
                } else {
                    let word_idx = usize::from(rare.0 >> WORD_SHIFT);
                    let bit = 1_u64 << (rare.0 & WORD_MASK);
                    if let Some(word) = seen_mask.get_mut(word_idx)
                        && (*word & bit) == 0
                    {
                        *word |= bit;
                        self.scratch.rares.push(rare.0);
                    }
                    alt_idx += 1;
                }
            } else {
                if !self.scratch.rares.is_empty() && self.scratch.rares.len() <= 5 {
                    self.scratch.alts.clear();
                    self.scratch.alts.shrink_to(MAX_FACT_SCRATCH);
                    for &byte in &self.scratch.rares {
                        self.scratch.alts.push(CompiledNeedle::Byte(byte));
                    }
                    push_escape_sentinels(self.escape_introducers, &mut self.scratch.alts);
                    let group: Box<[CompiledNeedle]> = self.scratch.alts.drain(..).collect();
                    classify::add_needle(self.out, RequiredNeedle::AnyOf(group));
                }
                group_idx += 1;
                alt_idx = 0;
                seen_mask = [0_u64; 2];
                self.scratch.rares.clear();
                self.scratch.rares.shrink_to(MAX_FACT_SCRATCH);
            }
        }
    }

    /// Extracts required needles from a `StaticName` fact test.
    fn collect_static_name(&mut self, ft: &CompiledFactTest) {
        match (ft.operator, &ft.expected) {
            (Comparison::Equal, CompiledFactConst::Bytes(bytes))
                if is_case_invariant_static(bytes) == Flag::Raised =>
            {
                let alts = [
                    CompiledNeedle::from(bytes.clone()),
                    CompiledNeedle::from(Box::<[u8]>::from(BACKSLASH_BYTES)),
                    CompiledNeedle::NonAscii,
                ];
                classify::add_needle(self.out, RequiredNeedle::AnyOf(alts.into()));
            }
            (Comparison::In, CompiledFactConst::ByteSet(byte_set))
                if !byte_set.is_empty() && byte_set.len() <= 5 =>
            {
                self.scratch.alts.clear();
                self.scratch.alts.shrink_to(MAX_FACT_SCRATCH);
                for bytes in byte_set {
                    if is_case_invariant_static(bytes) == Flag::Lowered {
                        return;
                    }
                    self.scratch
                        .alts
                        .push(CompiledNeedle::from(Box::<[u8]>::from(bytes.as_ref())));
                }
                self.scratch
                    .alts
                    .push(CompiledNeedle::from(Box::<[u8]>::from(BACKSLASH_BYTES)));
                self.scratch.alts.push(CompiledNeedle::NonAscii);
                let boxed: Box<[CompiledNeedle]> = self.scratch.alts.drain(..).collect();
                classify::add_needle(self.out, RequiredNeedle::AnyOf(boxed));
            }
            (Comparison::Matches, CompiledFactConst::Regex(re)) => {
                if let CompiledRegex::StartsWith(affix) | CompiledRegex::EndsWith(affix) = &**re
                    && is_case_invariant_affix(affix) == Flag::Raised
                {
                    let alts = [
                        CompiledNeedle::from(affix.clone()),
                        CompiledNeedle::from(Box::<[u8]>::from(BACKSLASH_BYTES)),
                        CompiledNeedle::NonAscii,
                    ];
                    classify::add_needle(self.out, RequiredNeedle::AnyOf(alts.into()));
                }
            }
            _ => {}
        }
    }

    /// Extracts required needles from a `StringDecoded` fact test.
    fn collect_string_decoded(&mut self, ft: &CompiledFactTest) {
        match (ft.operator, &ft.expected) {
            (Comparison::Equal, CompiledFactConst::Bytes(bytes)) => {
                let rare = pick_decoded_rare_byte(bytes, self.escape_introducers);
                if rare.0 != 0 {
                    self.push_decoded_bytes(&[rare.0]);
                }
            }
            (Comparison::In, CompiledFactConst::ByteSet(byte_set)) => {
                self.push_decoded_slice_set(byte_set);
            }
            (Comparison::Matches, CompiledFactConst::Regex(re)) => match &**re {
                CompiledRegex::StartsWith(prefix) | CompiledRegex::EndsWith(prefix) => {
                    let rare = pick_decoded_rare_byte(prefix, self.escape_introducers);
                    if rare.0 != 0 {
                        self.push_decoded_bytes(&[rare.0]);
                    }
                }
                CompiledRegex::ExactOneOf(alts) => self.push_decoded_slice_set(alts),
                CompiledRegex::AnyAsciiOrWords(data) if data.mask == [0, 0] => {
                    self.push_decoded_slice_set(&data.words);
                }
                CompiledRegex::Full(data) => {
                    self.collect_decoded_regex_hir(data.regex.as_str());
                }
                CompiledRegex::SingleByteClass(_)
                | CompiledRegex::PrefixAsciiClass(_)
                | CompiledRegex::AnyAsciiOrWords(_)
                | CompiledRegex::StartsWithOneOf(_) => {}
            },
            _ => {}
        }
    }
}
