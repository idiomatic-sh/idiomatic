//! HIR-based regex lowering into fast prefix/suffix/class matchers and screen entries.

use super::super::constants::{ASCII_LIMIT, WORD_MASK, WORD_SHIFT};
use super::super::types::{
    ByteBox, ByteBuf, CiAsciiWord, CompilerByte, CompilerStr, ExactRegexPick, FirstByteMask,
    FirstByteStep, FourWordMask, LitAlts, RegexScreenSpec, UnicodeClass,
};
use super::classify;
use crate::direct_match::concepts::vm_ir::schema::{
    CompiledNeedle, CompiledRegex, RequiredNeedle,
};
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::RegexScreenEntry;
use aho_corasick::{AhoCorasick, MatchKind};
use regex::bytes::Regex;
use regex_syntax::Parser as HirParser;
use regex_syntax::hir::literal::Extractor;
use regex_syntax::hir::{Class, ClassBytes, ClassUnicode, Hir, HirKind, Look};
use ryo_language::Flag;
use std::slice;

pub(super) fn extract_hir_needles(hir: &Hir, out: &mut Vec<RequiredNeedle>) {
    let parts: &[Hir] = match hir.kind() {
        HirKind::Concat(s) => s,
        _ => slice::from_ref(hir),
    };
    for sub in parts {
        let seq = Extractor::new().extract(sub);
        let Some(lits) = seq.literals() else { continue };
        if let Some(p) = seq.longest_common_prefix().filter(|p| !p.is_empty()) {
            classify::add_needle(
                out,
                RequiredNeedle::AnyOf(Box::new([CompiledNeedle::from(Box::<[u8]>::from(p))])),
            );
        } else if let Some(s) = seq.longest_common_suffix().filter(|s| !s.is_empty()) {
            classify::add_needle(
                out,
                RequiredNeedle::AnyOf(Box::new([CompiledNeedle::from(Box::<[u8]>::from(s))])),
            );
        } else if !lits.is_empty()
            && lits.len() <= 6
            && lits.iter().all(|l| !l.as_bytes().is_empty())
        {
            classify::add_needle(
                out,
                RequiredNeedle::AnyOf(
                    lits.iter()
                        .map(|l| CompiledNeedle::from(Box::<[u8]>::from(l.as_bytes())))
                        .collect(),
                ),
            );
        }
    }
}

fn ci_byte(h: &Hir) -> CompilerByte {
    match h.kind() {
        HirKind::Literal(l) if l.0.len() == 1 && l.0[0].is_ascii_graphic() => {
            CompilerByte(l.0[0].to_ascii_lowercase())
        }
        HirKind::Class(Class::Bytes(cb)) => {
            let mut found = 0_u8;
            for r in cb.ranges() {
                for b in r.start()..=r.end() {
                    if !b.is_ascii_alphabetic() {
                        return CompilerByte(0);
                    }
                    let lo = b.to_ascii_lowercase();
                    if found == 0 {
                        found = lo;
                    } else if found != lo {
                        return CompilerByte(0);
                    }
                }
            }
            CompilerByte(found)
        }
        HirKind::Class(Class::Unicode(cu)) => {
            let mut found = 0_u8;
            for r in cu.ranges() {
                if r.end() > '\x7f' {
                    return CompilerByte(0);
                }
                let lo_b = u8::try_from(u32::from(r.start())).unwrap_or(0);
                let hi_b = u8::try_from(u32::from(r.end())).unwrap_or(0);
                for b in lo_b..=hi_b {
                    if !b.is_ascii_alphabetic() {
                        return CompilerByte(0);
                    }
                    let lo = b.to_ascii_lowercase();
                    if found == 0 {
                        found = lo;
                    } else if found != lo {
                        return CompilerByte(0);
                    }
                }
            }
            CompilerByte(found)
        }
        _ => CompilerByte(0),
    }
}

fn scan_ci_word(h: &Hir, best: &mut ByteBuf) {
    match h.kind() {
        HirKind::Capture(c) => scan_ci_word(&c.sub, best),
        HirKind::Repetition(r) if r.min >= 1 => scan_ci_word(&r.sub, best),
        HirKind::Concat(parts) => {
            let mut cur: Vec<u8> = Vec::new();
            for p in parts {
                match p.kind() {
                    HirKind::Literal(l) if l.0.iter().all(u8::is_ascii_graphic) => {
                        cur.extend(l.0.iter().map(u8::to_ascii_lowercase));
                    }
                    _ => {
                        let b = ci_byte(p);
                        if b.0 != 0 {
                            cur.push(b.0);
                        } else {
                            if cur.len() > best.0.len() && cur.iter().any(u8::is_ascii_alphabetic) {
                                best.0.clone_from(&cur);
                            }
                            cur.clear();
                            scan_ci_word(p, best);
                        }
                    }
                }
            }
            if cur.len() > best.0.len() && cur.iter().any(u8::is_ascii_alphabetic) {
                best.0 = cur;
            }
        }
        _ => {}
    }
}

pub(super) fn extract_ci_ascii_word(hir: &Hir) -> CiAsciiWord {
    let mut best = ByteBuf(Vec::new());
    scan_ci_word(hir, &mut best);
    if best.0.len() >= 4
        && best
            .0
            .iter()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-' | b':'))
    {
        CiAsciiWord::Word(ByteBox(best.0.into_boxed_slice()))
    } else {
        CiAsciiWord::Absent
    }
}

fn unwrap_char_class(mut h: &Hir) -> UnicodeClass<'_> {
    loop {
        match h.kind() {
            HirKind::Capture(c) => h = &c.sub,
            HirKind::Repetition(r) if r.min >= 1 => h = &r.sub,
            HirKind::Class(Class::Unicode(cu)) => return UnicodeClass::Found(cu),
            _ => return UnicodeClass::Absent,
        }
    }
}

fn collect_first_bytes(hir: &Hir, mask: &mut FourWordMask) -> Flag {
    let hit = match hir.kind() {
        HirKind::Empty | HirKind::Look(_) => false,
        HirKind::Literal(lit) => lit.0.first().is_some_and(|&b| {
            mask.0[usize::from(b >> WORD_SHIFT)] |= 1_u64 << (b & WORD_MASK);
            true
        }),
        HirKind::Class(Class::Bytes(cb)) => {
            for r in cb.ranges() {
                for b in r.start()..=r.end() {
                    mask.0[usize::from(b >> WORD_SHIFT)] |= 1_u64 << (b & WORD_MASK);
                }
            }
            true
        }
        HirKind::Class(Class::Unicode(cu)) => {
            for r in cu.ranges() {
                if r.start() <= '\x7f' {
                    let hi = u8::try_from(u32::from(r.end()).min(0x7f)).unwrap_or(0x7f);
                    let lo = u8::try_from(u32::from(r.start())).unwrap_or(0);
                    for b in lo..=hi {
                        mask.0[usize::from(b >> WORD_SHIFT)] |= 1_u64 << (b & WORD_MASK);
                    }
                }
                if r.end() > '\x7f' {
                    mask.0[2] |= 1;
                }
            }
            true
        }
        HirKind::Capture(c) => collect_first_bytes(&c.sub, mask) == Flag::Raised,
        HirKind::Repetition(r) if r.min >= 1 => collect_first_bytes(&r.sub, mask) == Flag::Raised,
        HirKind::Concat(parts) => parts
            .iter()
            .any(|p| collect_first_bytes(p, mask) == Flag::Raised),
        HirKind::Alternation(alts) => {
            !alts.is_empty()
                && alts
                    .iter()
                    .all(|a| collect_first_bytes(a, mask) == Flag::Raised)
        }
        _ => false,
    };
    if hit { Flag::Raised } else { Flag::Lowered }
}

pub(super) fn compile_regex_screen_entry(
    spec: &RegexScreenSpec,
) -> Result<RegexScreenEntry, DirectCompileError> {
    let pat = match spec {
        RegexScreenSpec::AsciiCaseInsensitive(word) => {
            let ac = AhoCorasick::builder()
                .ascii_case_insensitive(true)
                .match_kind(MatchKind::LeftmostFirst)
                .build([word.0.as_ref()])
                .map_err(|_| DirectCompileError::LiteralAutomaton)?;
            return Ok(RegexScreenEntry::AsciiCaseInsensitive(ac));
        }
        RegexScreenSpec::AsciiCaseInsensitiveStaticName(words) => {
            let pats: Vec<&[u8]> = words.iter().map(|w| w.0.as_ref()).collect();
            let ac = AhoCorasick::builder()
                .ascii_case_insensitive(true)
                .match_kind(MatchKind::LeftmostFirst)
                .build(&pats)
                .map_err(|_| DirectCompileError::LiteralAutomaton)?;
            return Ok(RegexScreenEntry::AsciiCaseInsensitiveEscape(ac));
        }
        RegexScreenSpec::Pattern(p) => p.0.as_ref(),
    };
    let regex = Regex::new(pat).map_err(|_| DirectCompileError::InvalidRegex)?;
    let Ok(hir) = regex_syntax::parse(pat) else {
        return Ok(RegexScreenEntry::General(regex));
    };
    if let UnicodeClass::Found(cu) = unwrap_char_class(&hir) {
        let mut ascii_mask = [0_u64; 2];
        let mut unicode_lead_mask = [0_u64; 2];
        let mut unicode_ranges: Vec<(char, char)> = Vec::new();
        for r in cu.ranges() {
            let (lo, hi) = (r.start(), r.end());
            if lo <= '\x7f' {
                let b_lo = u8::try_from(u32::from(lo)).unwrap_or(0);
                let b_hi = u8::try_from(u32::from(hi.min('\x7f'))).unwrap_or(127);
                for b in b_lo..=b_hi {
                    ascii_mask[usize::from(b >> WORD_SHIFT)] |= 1_u64 << (b & WORD_MASK);
                }
            }
            if hi > '\x7f' {
                let u_lo = if lo <= '\x7f' { '\u{80}' } else { lo };
                unicode_ranges.push((u_lo, hi));
                let (mut buf_lo, mut buf_hi) = ([0_u8; 4], [0_u8; 4]);
                let lead_lo = u_lo.encode_utf8(&mut buf_lo).as_bytes()[0];
                let lead_hi = hi.encode_utf8(&mut buf_hi).as_bytes()[0];
                for lb in lead_lo..=lead_hi {
                    if lb >= ASCII_LIMIT {
                        let idx = lb - ASCII_LIMIT;
                        unicode_lead_mask[usize::from(idx >> WORD_SHIFT)] |=
                            1_u64 << (idx & WORD_MASK);
                    }
                }
            }
        }
        let common_low: u64 =
            (1_u64 << b'\t') | (1_u64 << b'\n') | (1_u64 << b'\r') | (!0_u64 << 32);
        if (ascii_mask[0] & common_low) == 0 && ascii_mask[1] == 0 {
            let ctrl: Vec<u8> = (0_u8..32_u8)
                .filter(|&b| (ascii_mask[0] & (1_u64 << b)) != 0)
                .collect();
            return Ok(RegexScreenEntry::CharClass {
                control_bytes: ctrl.into_boxed_slice(),
                unicode_lead_mask,
                unicode_ranges: unicode_ranges.into_boxed_slice(),
            });
        }
    }
    let mut mask = FourWordMask([0_u64; 4]);
    if collect_first_bytes(&hir, &mut mask) == Flag::Raised {
        let common_low: u64 =
            (1_u64 << b'\t') | (1_u64 << b'\n') | (1_u64 << b'\r') | (!0_u64 << 32);
        if (mask.0[0] & common_low) == 0 && mask.0[1] == 0 {
            let ctrl: Vec<u8> = (0_u8..32_u8)
                .filter(|&b| (mask.0[0] & (1_u64 << b)) != 0)
                .collect();
            let needs_non_ascii = if (mask.0[2] | mask.0[3]) != 0 {
                Flag::Raised
            } else {
                Flag::Lowered
            };
            return Ok(RegexScreenEntry::NonPrintable {
                control_bytes: ctrl.into_boxed_slice(),
                needs_non_ascii,
                regex,
            });
        }
    }
    Ok(RegexScreenEntry::General(regex))
}

fn unwrap_cap(mut h: &Hir) -> &Hir {
    while let HirKind::Capture(c) = h.kind() {
        h = &c.sub;
    }
    h
}

fn extract_lit_alts(h: &Hir) -> LitAlts {
    let h = unwrap_cap(h);
    match h.kind() {
        HirKind::Literal(l) => LitAlts::Alts(vec![ByteBox(l.0.clone())]),
        HirKind::Alternation(alts) if !alts.is_empty() && alts.len() <= 16 => {
            let mut out = Vec::with_capacity(alts.len());
            for a in alts {
                if let HirKind::Literal(l) = unwrap_cap(a).kind() {
                    out.push(ByteBox(l.0.clone()));
                } else {
                    return LitAlts::Absent;
                }
            }
            LitAlts::Alts(out)
        }
        _ => LitAlts::Absent,
    }
}

fn byte_class_mask(cb: &ClassBytes) -> FirstByteMask {
    let mut mask = [0_u64; 2];
    for r in cb.ranges() {
        for byte in r.start()..=r.end() {
            mask[usize::from(byte >> WORD_SHIFT)] |= 1_u64 << (byte & WORD_MASK);
        }
    }
    FirstByteMask(mask)
}

fn unicode_ascii_mask(cu: &ClassUnicode) -> FirstByteMask {
    let mut mask = [0_u64; 2];
    for r in cu.ranges() {
        let lo = u8::try_from(u32::from(r.start())).unwrap_or(0);
        let hi = u8::try_from(u32::from(r.end())).unwrap_or(127);
        for byte in lo..=hi {
            mask[usize::from(byte >> WORD_SHIFT)] |= 1_u64 << (byte & WORD_MASK);
        }
    }
    FirstByteMask(mask)
}

fn compile_exact_anchored(inner: &Hir) -> ExactRegexPick {
    if let LitAlts::Alts(alts) = extract_lit_alts(inner) {
        let raw: Box<[Box<[u8]>]> = alts.into_iter().map(|b| b.0).collect();
        return ExactRegexPick::Fast(CompiledRegex::ExactOneOf(raw));
    }
    match inner.kind() {
        HirKind::Class(Class::Bytes(cb))
            if cb.ranges().iter().all(|r| r.end() < ASCII_LIMIT) =>
        {
            ExactRegexPick::Fast(CompiledRegex::SingleByteClass(byte_class_mask(cb).0))
        }
        HirKind::Class(Class::Unicode(cu)) if cu.ranges().iter().all(|r| r.end() <= '\x7f') => {
            ExactRegexPick::Fast(CompiledRegex::SingleByteClass(unicode_ascii_mask(cu).0))
        }
        _ => ExactRegexPick::Absent,
    }
}

pub(super) fn compile_compiled_regex(
    pat: CompilerStr<'_>,
) -> Result<CompiledRegex, DirectCompileError> {
    if let Ok(hir) = regex_syntax::parse(pat.0) {
        let min_len = hir.properties().minimum_len().unwrap_or(0);
        if let HirKind::Concat(parts) = hir.kind() {
            match parts.as_slice() {
                [a, b] if matches!(a.kind(), HirKind::Look(Look::Start)) => {
                    if let HirKind::Literal(l) = unwrap_cap(b).kind() {
                        return Ok(CompiledRegex::StartsWith(l.0.clone()));
                    }
                }
                [a, b] if matches!(b.kind(), HirKind::Look(Look::End)) => {
                    if let HirKind::Literal(l) = unwrap_cap(a).kind() {
                        return Ok(CompiledRegex::EndsWith(l.0.clone()));
                    }
                }
                [a, mid, c]
                    if matches!(a.kind(), HirKind::Look(Look::Start))
                        && matches!(c.kind(), HirKind::Look(Look::End)) =>
                {
                    if let ExactRegexPick::Fast(fast) = compile_exact_anchored(unwrap_cap(mid)) {
                        return Ok(fast);
                    }
                }
                _ => {}
            }
        }
        let regex = Regex::new(pat.0).map_err(|_| DirectCompileError::InvalidRegex)?;
        return Ok(CompiledRegex::Full { regex, min_len });
    }
    let regex = Regex::new(pat.0).map_err(|_| DirectCompileError::InvalidRegex)?;
    Ok(CompiledRegex::Full { regex, min_len: 0 })
}

fn walk_first_bytes(h: &Hir) -> FirstByteStep {
    match h.kind() {
        HirKind::Empty => FirstByteStep::Exact {
            mask: FirstByteMask([0, 0]),
            nullable: Flag::Raised,
        },
        HirKind::Look(
            Look::Start
            | Look::StartLF
            | Look::StartCRLF
            | Look::WordAscii
            | Look::WordAsciiNegate
            | Look::WordUnicode
            | Look::WordUnicodeNegate
            | Look::WordStartAscii
            | Look::WordStartUnicode
            | Look::WordStartHalfAscii
            | Look::WordStartHalfUnicode,
        ) => FirstByteStep::Exact {
            mask: FirstByteMask([0, 0]),
            nullable: Flag::Raised,
        },
        HirKind::Look(_) => FirstByteStep::Unbounded,
        HirKind::Literal(lit) => match lit.0.first().copied() {
            Some(b) if b < ASCII_LIMIT => {
                let mut mask = [0_u64; 2];
                mask[usize::from(b >> WORD_SHIFT)] |= 1_u64 << (b & WORD_MASK);
                FirstByteStep::Exact {
                    mask: FirstByteMask(mask),
                    nullable: Flag::Lowered,
                }
            }
            _ => FirstByteStep::Unbounded,
        },
        HirKind::Class(Class::Bytes(cb)) => {
            if cb.ranges().iter().any(|r| r.end() >= ASCII_LIMIT) {
                return FirstByteStep::Unbounded;
            }
            FirstByteStep::Exact {
                mask: byte_class_mask(cb),
                nullable: Flag::Lowered,
            }
        }
        HirKind::Class(Class::Unicode(cu)) => {
            if cu.ranges().iter().any(|r| r.end() > '\x7f') {
                return FirstByteStep::Unbounded;
            }
            FirstByteStep::Exact {
                mask: unicode_ascii_mask(cu),
                nullable: Flag::Lowered,
            }
        }
        HirKind::Capture(c) => walk_first_bytes(&c.sub),
        HirKind::Repetition(r) => match walk_first_bytes(&r.sub) {
            FirstByteStep::Unbounded => FirstByteStep::Unbounded,
            FirstByteStep::Exact { mask, nullable } => FirstByteStep::Exact {
                mask,
                nullable: if r.min == 0 || nullable == Flag::Raised {
                    Flag::Raised
                } else {
                    Flag::Lowered
                },
            },
        },
        HirKind::Concat(parts) => {
            let mut mask = [0_u64; 2];
            for p in parts {
                match walk_first_bytes(p) {
                    FirstByteStep::Unbounded => return FirstByteStep::Unbounded,
                    FirstByteStep::Exact {
                        mask: sub,
                        nullable,
                    } => {
                        mask[0] |= sub.0[0];
                        mask[1] |= sub.0[1];
                        if nullable == Flag::Lowered {
                            return FirstByteStep::Exact {
                                mask: FirstByteMask(mask),
                                nullable: Flag::Lowered,
                            };
                        }
                    }
                }
            }
            FirstByteStep::Exact {
                mask: FirstByteMask(mask),
                nullable: Flag::Raised,
            }
        }
        HirKind::Alternation(alts) => {
            if alts.is_empty() {
                return FirstByteStep::Unbounded;
            }
            let mut mask = [0_u64; 2];
            let mut nullable = Flag::Lowered;
            for a in alts {
                match walk_first_bytes(a) {
                    FirstByteStep::Unbounded => return FirstByteStep::Unbounded,
                    FirstByteStep::Exact {
                        mask: sub,
                        nullable: sn,
                    } => {
                        mask[0] |= sub.0[0];
                        mask[1] |= sub.0[1];
                        if sn == Flag::Raised {
                            nullable = Flag::Raised;
                        }
                    }
                }
            }
            FirstByteStep::Exact {
                mask: FirstByteMask(mask),
                nullable,
            }
        }
    }
}

pub(super) fn anchored_first_bytes(pat: CompilerStr<'_>) -> FirstByteMask {
    let Ok(hir) = regex_syntax::parse(pat.0) else {
        return FirstByteMask([u64::MAX; 2]);
    };
    let HirKind::Concat(parts) = hir.kind() else {
        return FirstByteMask([u64::MAX; 2]);
    };
    let Some(first) = parts.first() else {
        return FirstByteMask([u64::MAX; 2]);
    };
    if !matches!(first.kind(), HirKind::Look(Look::Start)) {
        return FirstByteMask([u64::MAX; 2]);
    }
    let mut mask = [0_u64; 2];
    for p in &parts[1..] {
        match walk_first_bytes(p) {
            FirstByteStep::Unbounded => return FirstByteMask([u64::MAX; 2]),
            FirstByteStep::Exact {
                mask: sub,
                nullable,
            } => {
                mask[0] |= sub.0[0];
                mask[1] |= sub.0[1];
                if nullable == Flag::Lowered {
                    return FirstByteMask(mask);
                }
            }
        }
    }
    FirstByteMask([u64::MAX; 2])
}

fn hir_has_anchor(h: &Hir) -> Flag {
    let hit = match h.kind() {
        HirKind::Look(
            Look::Start
            | Look::End
            | Look::StartLF
            | Look::EndLF
            | Look::StartCRLF
            | Look::EndCRLF,
        ) => true,
        HirKind::Capture(c) => hir_has_anchor(&c.sub) == Flag::Raised,
        HirKind::Repetition(r) => hir_has_anchor(&r.sub) == Flag::Raised,
        HirKind::Concat(xs) | HirKind::Alternation(xs) => {
            xs.iter().any(|x| hir_has_anchor(x) == Flag::Raised)
        }
        _ => false,
    };
    if hit { Flag::Raised } else { Flag::Lowered }
}

pub(super) fn is_unanchored_regex(pat: CompilerStr<'_>) -> Flag {
    match HirParser::new().parse(pat.0) {
        Ok(hir) if hir_has_anchor(&hir) == Flag::Lowered => Flag::Raised,
        _ => Flag::Lowered,
    }
}
