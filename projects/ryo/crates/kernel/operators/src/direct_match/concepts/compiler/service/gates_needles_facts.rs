//! Fact-based required substring needle extraction (`StaticName` and `StringDecoded`).

use super::{classify, regex_opt_screen, search_build};
use crate::direct_match::concepts::compiler_screening::constants::{
    BACKSLASH_BYTES, ESCAPE_CR, ESCAPE_LOWER_U, ESCAPE_LOWER_X, ESCAPE_NEWLINE, ESCAPE_UPPER_U,
};
use crate::direct_match::concepts::compiler_screening::types::NeedleLifter;
use crate::direct_match::concepts::compiler_shape::constants::{
    ASCII_LIMIT, WORD_MASK, WORD_SHIFT,
};
use crate::direct_match::concepts::compiler_shape::types::{
    CompilerByte, CompilerBytes, CompilerStr, WordSlice,
};
use crate::direct_match::concepts::vm_ir::schema::{
    CompiledFactConst, CompiledFactTest, CompiledNeedle, CompiledRegex, RequiredNeedle,
};
use crate::direct_match::concepts::vm_search::schema::SingleNeedleBytes;
use ryo_language::{Flag, SyntaxProperty};
use ryo_plan::pattern_plan::types::Comparison;
use ryo_relations::description::types::{
    EscapeIntroducers, RawNameNormalization, StringDecodedSource,
};
use std::mem;

/// Retained scratch capacity cap for reusable needle vectors.
const MAX_FACT_SCRATCH: usize = 16;

/// Checks whether a static-name literal is ASCII, non-alphabetic, verbatim, and starts with `_` or `$`.
fn is_case_invariant_static(bytes: CompilerBytes<'_>) -> Flag {
    let Some(&first) = bytes.0.first() else {
        return Flag::Lowered;
    };
    if !matches!(first, b'_' | b'$') {
        return Flag::Lowered;
    }
    for &byte in bytes.0 {
        if !byte.is_ascii()
            || byte.is_ascii_alphabetic()
            || matches!(byte, b'\'' | b'"' | b'.' | b' ' | b'\t' | b'\r' | b'\n')
        {
            return Flag::Lowered;
        }
    }
    Flag::Raised
}

/// Checks whether a static-name affix is non-empty, ASCII, non-alphabetic, verbatim, and contains `_`/`$`/`-`.
fn is_case_invariant_affix(bytes: CompilerBytes<'_>) -> Flag {
    if bytes.0.is_empty() {
        return Flag::Lowered;
    }
    let mut has_delim = Flag::Lowered;
    for &byte in bytes.0 {
        if !byte.is_ascii()
            || byte.is_ascii_alphabetic()
            || matches!(byte, b'\'' | b'"' | b'.' | b' ' | b'\t' | b'\r' | b'\n')
        {
            return Flag::Lowered;
        }
        if matches!(byte, b'_' | b'$' | b'-') {
            has_delim = Flag::Raised;
        }
    }
    has_delim
}

/// Checks whether every alternative in `alts` is a safe multi-byte printable ASCII decoded word.
fn all_safe_decoded_multi(alts: &[CompiledNeedle]) -> Flag {
    for alt in alts {
        let CompiledNeedle::Finder(bytes, _) = alt else {
            return Flag::Lowered;
        };
        if bytes.len() < 3 {
            return Flag::Lowered;
        }
        let ok = bytes.iter().fold(Flag::Raised, |acc, &byte| {
            if acc == Flag::Raised
                && (0x21..=0x7E).contains(&byte)
                && !matches!(byte, b'"' | b'\'' | b'\\' | b'/')
            {
                Flag::Raised
            } else {
                Flag::Lowered
            }
        });
        if ok == Flag::Lowered {
            return Flag::Lowered;
        }
    }
    Flag::Raised
}

/// Appends multi-byte escape sentinel needles for typed decoded-string multi-word checks.
fn push_typed_multi_sentinels(
    introducers: EscapeIntroducers,
    mut out: Vec<CompiledNeedle>,
) -> Vec<CompiledNeedle> {
    match introducers {
        EscapeIntroducers::UnicodeEscapeOnly => {
            out.push(search_build::build_compiled_needle(SingleNeedleBytes(
                &ESCAPE_LOWER_U,
            )));
        }
        EscapeIntroducers::HexUnicodeOrLineJoin => {
            out.push(search_build::build_compiled_needle(SingleNeedleBytes(
                &ESCAPE_LOWER_X,
            )));
            out.push(search_build::build_compiled_needle(SingleNeedleBytes(
                &ESCAPE_LOWER_U,
            )));
            out.push(search_build::build_compiled_needle(SingleNeedleBytes(
                &ESCAPE_UPPER_U,
            )));
            out.push(search_build::build_compiled_needle(SingleNeedleBytes(
                &ESCAPE_NEWLINE,
            )));
            out.push(search_build::build_compiled_needle(SingleNeedleBytes(
                &ESCAPE_CR,
            )));
        }
        EscapeIntroducers::None
        | EscapeIntroducers::Backslash
        | EscapeIntroducers::BackslashAndAmpersand
        | EscapeIntroducers::DoubledQuote => {}
    }
    out
}

/// Appends capability-derived single-byte escape sentinel needles for `StringDecoded` screening.
fn push_escape_sentinels(
    introducers: EscapeIntroducers,
    mut out: Vec<CompiledNeedle>,
) -> Vec<CompiledNeedle> {
    match introducers {
        EscapeIntroducers::None => {}
        EscapeIntroducers::UnicodeEscapeOnly => {
            out.push(search_build::build_compiled_needle(SingleNeedleBytes(
                &ESCAPE_LOWER_U,
            )));
        }
        EscapeIntroducers::HexUnicodeOrLineJoin => {
            out.push(search_build::build_compiled_needle(SingleNeedleBytes(
                &ESCAPE_LOWER_X,
            )));
            out.push(search_build::build_compiled_needle(SingleNeedleBytes(
                &ESCAPE_LOWER_U,
            )));
            out.push(search_build::build_compiled_needle(SingleNeedleBytes(
                &ESCAPE_UPPER_U,
            )));
        }
        EscapeIntroducers::Backslash | EscapeIntroducers::DoubledQuote => {
            out.push(CompiledNeedle::Byte(b'\\'));
        }
        EscapeIntroducers::BackslashAndAmpersand => {
            out.push(CompiledNeedle::Byte(b'\\'));
            out.push(CompiledNeedle::Byte(b'&'));
        }
    }
    out
}

/// Picks the rarest unescaped ASCII content byte from a decoded string literal under `introducers`.
fn pick_decoded_rare_byte(
    bytes: CompilerBytes<'_>,
    introducers: EscapeIntroducers,
) -> CompilerByte {
    let mut best = 0_u8;
    let mut best_rar = 0_u8;
    let mut found = Flag::Lowered;
    for &byte in bytes.0 {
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

/// Pushes a decoded-string needle disjunction alongside capability-derived escape sentinels.
fn push_decoded_bytes(mut lifter: NeedleLifter, bytes: CompilerBytes<'_>) -> NeedleLifter {
    let introducers = lifter.capabilities.escape_introducers;
    if bytes.0.is_empty() || bytes.0.len() > 5 {
        return lifter;
    }
    if introducers == EscapeIntroducers::DoubledQuote {
        for &byte in bytes.0 {
            if matches!(byte, b'\'' | b'"') {
                return lifter;
            }
        }
    }
    lifter.fact_alts.clear();
    lifter.fact_alts.shrink_to(MAX_FACT_SCRATCH);
    for &byte in bytes.0 {
        lifter.fact_alts.push(CompiledNeedle::Byte(byte));
    }
    lifter.fact_alts = push_escape_sentinels(introducers, lifter.fact_alts);
    let boxed: Box<[CompiledNeedle]> = lifter.fact_alts.drain(..).collect();
    classify::add_needle(&mut lifter.active_local, RequiredNeedle::AnyOf(boxed));
    lifter
}

/// Collects rare decoded bytes across `slices` and pushes them as a needle group when all match.
fn push_decoded_slice_set(mut lifter: NeedleLifter, slices: WordSlice<'_>) -> NeedleLifter {
    let introducers = lifter.capabilities.escape_introducers;
    if slices.0.is_empty() || slices.0.len() > 5 {
        return lifter;
    }
    lifter.fact_rares.0.clear();
    lifter.fact_rares.0.shrink_to(MAX_FACT_SCRATCH);
    let mut seen_mask = [0_u64; 2];
    for bytes in slices.0 {
        let rare = pick_decoded_rare_byte(CompilerBytes(bytes), introducers);
        if rare.0 == 0 {
            return lifter;
        }
        let word_idx = usize::from(rare.0 >> WORD_SHIFT);
        let bit = 1_u64 << (rare.0 & WORD_MASK);
        if let Some(word) = seen_mask.get_mut(word_idx)
            && (*word & bit) == 0
        {
            *word |= bit;
            lifter.fact_rares.0.push(rare.0);
        }
    }
    if !lifter.fact_rares.0.is_empty() && lifter.fact_rares.0.len() <= 5 {
        lifter.fact_alts.clear();
        lifter.fact_alts.shrink_to(MAX_FACT_SCRATCH);
        for &byte in &lifter.fact_rares.0 {
            lifter.fact_alts.push(CompiledNeedle::Byte(byte));
        }
        lifter.fact_alts = push_escape_sentinels(introducers, lifter.fact_alts);
        let group: Box<[CompiledNeedle]> = lifter.fact_alts.drain(..).collect();
        classify::add_needle(&mut lifter.active_local, RequiredNeedle::AnyOf(group));
    }
    lifter
}

/// Extracts required decoded-string needles from a full regex pattern via HIR literal extraction.
fn collect_decoded_regex_hir(mut lifter: NeedleLifter, pat_str: CompilerStr<'_>) -> NeedleLifter {
    let Ok(hir) = regex_syntax::parse(pat_str.0) else {
        return lifter;
    };
    lifter.fact_hir_needles.clear();
    lifter.fact_hir_needles.shrink_to(MAX_FACT_SCRATCH);
    regex_opt_screen::extract_hir_needles(&hir, &mut lifter.fact_hir_needles);
    let introducers = lifter.capabilities.escape_introducers;
    let hir_needles = mem::take(&mut lifter.fact_hir_needles);
    let mut group_idx = 0_usize;
    let mut alt_idx = 0_usize;
    let mut seen_mask = [0_u64; 2];
    let mut multi_mode = Flag::Lowered;
    lifter.fact_rares.0.clear();
    lifter.fact_rares.0.shrink_to(MAX_FACT_SCRATCH);
    while let Some(RequiredNeedle::AnyOf(alts)) = hir_needles.get(group_idx) {
        if alts.is_empty() || alts.len() > 5 {
            group_idx += 1;
            alt_idx = 0;
            seen_mask = [0_u64; 2];
            multi_mode = Flag::Lowered;
            lifter.fact_rares.0.clear();
            continue;
        }
        if alt_idx == 0
            && multi_mode == Flag::Lowered
            && matches!(
                introducers,
                EscapeIntroducers::UnicodeEscapeOnly | EscapeIntroducers::HexUnicodeOrLineJoin
            )
            && all_safe_decoded_multi(alts) == Flag::Raised
        {
            lifter.fact_alts.clear();
            lifter.fact_alts.shrink_to(MAX_FACT_SCRATCH);
            multi_mode = Flag::Raised;
        }
        if multi_mode == Flag::Raised {
            if let Some(alt) = alts.get(alt_idx) {
                if let CompiledNeedle::Finder(bytes, _) = alt {
                    lifter
                        .fact_alts
                        .push(search_build::build_compiled_needle(SingleNeedleBytes(
                            bytes.as_ref(),
                        )));
                }
                alt_idx += 1;
            } else {
                lifter.fact_alts = push_typed_multi_sentinels(introducers, lifter.fact_alts);
                let group: Box<[CompiledNeedle]> = lifter.fact_alts.drain(..).collect();
                classify::add_needle(&mut lifter.active_local, RequiredNeedle::AnyOf(group));
                group_idx += 1;
                alt_idx = 0;
                multi_mode = Flag::Lowered;
            }
            continue;
        }
        if let Some(alt) = alts.get(alt_idx) {
            let rare = match alt {
                CompiledNeedle::Byte(byte) => {
                    pick_decoded_rare_byte(CompilerBytes(&[*byte]), introducers)
                }
                CompiledNeedle::Finder(bytes, _) => {
                    pick_decoded_rare_byte(CompilerBytes(bytes), introducers)
                }
                CompiledNeedle::Empty | CompiledNeedle::NonAscii => CompilerByte(0),
            };
            if rare.0 == 0 {
                group_idx += 1;
                alt_idx = 0;
                seen_mask = [0_u64; 2];
                lifter.fact_rares.0.clear();
            } else {
                let word_idx = usize::from(rare.0 >> WORD_SHIFT);
                let bit = 1_u64 << (rare.0 & WORD_MASK);
                if let Some(word) = seen_mask.get_mut(word_idx)
                    && (*word & bit) == 0
                {
                    *word |= bit;
                    lifter.fact_rares.0.push(rare.0);
                }
                alt_idx += 1;
            }
        } else {
            if !lifter.fact_rares.0.is_empty() && lifter.fact_rares.0.len() <= 5 {
                lifter.fact_alts.clear();
                lifter.fact_alts.shrink_to(MAX_FACT_SCRATCH);
                lifter.fact_alts.extend(
                    lifter
                        .fact_rares
                        .0
                        .iter()
                        .copied()
                        .map(CompiledNeedle::Byte),
                );
                lifter.fact_alts = push_escape_sentinels(introducers, lifter.fact_alts);
                let group: Box<[CompiledNeedle]> = lifter.fact_alts.drain(..).collect();
                classify::add_needle(&mut lifter.active_local, RequiredNeedle::AnyOf(group));
            }
            group_idx += 1;
            alt_idx = 0;
            seen_mask = [0_u64; 2];
            lifter.fact_rares.0.clear();
        }
    }
    lifter.fact_rares.0.shrink_to(MAX_FACT_SCRATCH);
    lifter.fact_hir_needles = hir_needles;
    lifter
}

/// Extracts required needles from a `StaticName` fact test.
fn collect_static_name(mut lifter: NeedleLifter, ft: &CompiledFactTest) -> NeedleLifter {
    match (ft.operator, &ft.expected) {
        (Comparison::Equal, CompiledFactConst::Bytes(bytes))
            if is_case_invariant_static(CompilerBytes(bytes)) == Flag::Raised =>
        {
            let alts = [
                search_build::build_compiled_needle(SingleNeedleBytes(bytes.as_ref())),
                search_build::build_compiled_needle(SingleNeedleBytes(BACKSLASH_BYTES)),
                CompiledNeedle::NonAscii,
            ];
            classify::add_needle(&mut lifter.active_local, RequiredNeedle::AnyOf(alts.into()));
        }
        (Comparison::In, CompiledFactConst::ByteSet(byte_set))
            if !byte_set.is_empty() && byte_set.len() <= 5 =>
        {
            lifter.fact_alts.clear();
            lifter.fact_alts.shrink_to(MAX_FACT_SCRATCH);
            for bytes in byte_set {
                if is_case_invariant_static(CompilerBytes(bytes)) == Flag::Lowered {
                    return lifter;
                }
                lifter
                    .fact_alts
                    .push(search_build::build_compiled_needle(SingleNeedleBytes(
                        bytes.as_ref(),
                    )));
            }
            lifter
                .fact_alts
                .push(search_build::build_compiled_needle(SingleNeedleBytes(
                    BACKSLASH_BYTES,
                )));
            lifter.fact_alts.push(CompiledNeedle::NonAscii);
            let boxed: Box<[CompiledNeedle]> = lifter.fact_alts.drain(..).collect();
            classify::add_needle(&mut lifter.active_local, RequiredNeedle::AnyOf(boxed));
        }
        (Comparison::Matches, CompiledFactConst::Regex(re)) => {
            if let CompiledRegex::StartsWith(affix) | CompiledRegex::EndsWith(affix) = &**re
                && is_case_invariant_affix(CompilerBytes(affix)) == Flag::Raised
            {
                let alts = [
                    search_build::build_compiled_needle(SingleNeedleBytes(affix.as_ref())),
                    search_build::build_compiled_needle(SingleNeedleBytes(BACKSLASH_BYTES)),
                    CompiledNeedle::NonAscii,
                ];
                classify::add_needle(&mut lifter.active_local, RequiredNeedle::AnyOf(alts.into()));
            }
        }
        _ => {}
    }
    lifter
}

/// Extracts required needles from all `StaticName` and `StringDecoded` fact tests on a shape.
pub(super) fn collect_fact_tests(
    mut lifter: NeedleLifter,
    fact_tests: &[CompiledFactTest],
) -> NeedleLifter {
    let capabilities = lifter.capabilities;
    let introducers = capabilities.escape_introducers;
    for ft in fact_tests {
        if ft.property == SyntaxProperty::StaticName
            && capabilities.static_name_raw_bytes
                == RawNameNormalization::VerbatimOrBackslashEscaped
        {
            lifter = collect_static_name(lifter, ft);
        } else if ft.property == SyntaxProperty::StringDecoded
            && capabilities.string_decoded_source == StringDecodedSource::LocalSpan
        {
            match (ft.operator, &ft.expected) {
                (Comparison::Equal, CompiledFactConst::Bytes(bytes)) => {
                    let rare = pick_decoded_rare_byte(CompilerBytes(bytes), introducers);
                    if rare.0 != 0 {
                        lifter = push_decoded_bytes(lifter, CompilerBytes(&[rare.0]));
                    }
                }
                (Comparison::In, CompiledFactConst::ByteSet(byte_set)) => {
                    lifter = push_decoded_slice_set(lifter, WordSlice(byte_set));
                }
                (Comparison::Matches, CompiledFactConst::Regex(re)) => match &**re {
                    CompiledRegex::StartsWith(prefix) | CompiledRegex::EndsWith(prefix) => {
                        let rare = pick_decoded_rare_byte(CompilerBytes(prefix), introducers);
                        if rare.0 != 0 {
                            lifter = push_decoded_bytes(lifter, CompilerBytes(&[rare.0]));
                        }
                    }
                    CompiledRegex::ExactOneOf(alts) => {
                        lifter = push_decoded_slice_set(lifter, WordSlice(alts));
                    }
                    CompiledRegex::AnyAsciiOrWords(data) if data.mask == [0, 0] => {
                        lifter = push_decoded_slice_set(lifter, WordSlice(&data.words));
                    }
                    CompiledRegex::Full(data) => {
                        lifter =
                            collect_decoded_regex_hir(lifter, CompilerStr(data.regex.0.as_str()));
                    }
                    CompiledRegex::SingleByteClass(_)
                    | CompiledRegex::PrefixAsciiClass(_)
                    | CompiledRegex::AnyAsciiOrWords(_)
                    | CompiledRegex::StartsWithOneOf(_) => {}
                },
                _ => {}
            }
        } else {
            // Other syntax properties do not yield sound raw-byte needles.
        }
    }
    lifter
}
