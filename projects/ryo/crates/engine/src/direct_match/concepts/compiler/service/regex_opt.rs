//! HIR-based regex lowering into fast prefix/suffix/class/escape-pair matchers and screen entries.

use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::{
    CapturePattern, CompiledNeedle, CompiledRegex, RegexScreenEntry, RequiredNeedle,
};
use regex::bytes::Regex;
use regex_syntax::Parser as HirParser;
use regex_syntax::hir::literal::Extractor;
use regex_syntax::hir::{Class, Hir, HirKind, Look};
use ryo_language::Flag;

use super::screening::add_needle;

pub(super) fn extract_hir_needles(hir: &Hir, out: &mut Vec<RequiredNeedle>) {
    let parts: &[Hir] = match hir.kind() {
        HirKind::Concat(s) => s,
        _ => std::slice::from_ref(hir),
    };
    for sub in parts {
        let seq = Extractor::new().extract(sub);
        let Some(lits) = seq.literals() else { continue };
        if let Some(p) = seq.longest_common_prefix().filter(|p| !p.is_empty()) {
            add_needle(
                out,
                RequiredNeedle::AnyOf(Box::new([CompiledNeedle::from_bytes(p.into())])),
            );
        } else if let Some(s) = seq.longest_common_suffix().filter(|s| !s.is_empty()) {
            add_needle(
                out,
                RequiredNeedle::AnyOf(Box::new([CompiledNeedle::from_bytes(s.into())])),
            );
        } else if !lits.is_empty()
            && lits.len() <= 6
            && lits.iter().all(|l| !l.as_bytes().is_empty())
        {
            add_needle(
                out,
                RequiredNeedle::AnyOf(
                    lits.iter()
                        .map(|l| CompiledNeedle::from_bytes(l.as_bytes().into()))
                        .collect(),
                ),
            );
        }
    }
}

pub(super) fn compile_regex_screen_entry(pat: &str) -> Result<RegexScreenEntry, DirectCompileError> {
    let regex = Regex::new(pat).map_err(|_e| DirectCompileError::InvalidRegex)?;
    let Ok(hir) = regex_syntax::parse(pat) else {
        return Ok(RegexScreenEntry::General(regex));
    };
    fn unwrap_char_class(mut h: &Hir) -> Option<&regex_syntax::hir::ClassUnicode> {
        loop {
            match h.kind() {
                HirKind::Capture(c) => h = &c.sub,
                HirKind::Repetition(r) if r.min >= 1 => h = &r.sub,
                HirKind::Class(Class::Unicode(cu)) => return Some(cu),
                _ => return None,
            }
        }
    }
    if let Some(cu) = unwrap_char_class(&hir) {
        let mut ascii_mask = [0_u64; 2];
        let mut unicode_lead_mask = [0_u64; 2];
        let mut unicode_ranges: Vec<(char, char)> = Vec::new();
        for r in cu.ranges() {
            let (lo, hi) = (r.start(), r.end());
            if lo <= '\x7f' {
                let b_lo = u8::try_from(u32::from(lo)).unwrap_or(0);
                let b_hi = u8::try_from(u32::from(hi.min('\x7f'))).unwrap_or(127);
                for b in b_lo..=b_hi {
                    ascii_mask[usize::from(b >> 6)] |= 1_u64 << (b & 63);
                }
            }
            if hi > '\x7f' {
                let u_lo = if lo <= '\x7f' { '\u{80}' } else { lo };
                unicode_ranges.push((u_lo, hi));
                let (mut buf_lo, mut buf_hi) = ([0_u8; 4], [0_u8; 4]);
                let lead_lo = u_lo.encode_utf8(&mut buf_lo).as_bytes()[0];
                let lead_hi = hi.encode_utf8(&mut buf_hi).as_bytes()[0];
                for lb in lead_lo..=lead_hi {
                    if lb >= 128 {
                        let idx = lb - 128;
                        unicode_lead_mask[usize::from(idx >> 6)] |= 1_u64 << (idx & 63);
                    }
                }
            }
        }
        let common_low: u64 = (1_u64 << b'\t') | (1_u64 << b'\n') | (1_u64 << b'\r') | (!0_u64 << 32);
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
    fn collect_first_bytes(hir: &Hir, mask: &mut [u64; 4]) -> bool {
        match hir.kind() {
            HirKind::Empty | HirKind::Look(_) => false,
            HirKind::Literal(lit) => lit.0.first().is_some_and(|&b| {
                mask[usize::from(b >> 6)] |= 1_u64 << (b & 63);
                true
            }),
            HirKind::Class(Class::Bytes(cb)) => {
                for r in cb.ranges() {
                    for b in r.start()..=r.end() {
                        mask[usize::from(b >> 6)] |= 1_u64 << (b & 63);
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
                            mask[usize::from(b >> 6)] |= 1_u64 << (b & 63);
                        }
                    }
                    if r.end() > '\x7f' {
                        mask[2] |= 1;
                    }
                }
                true
            }
            HirKind::Capture(c) => collect_first_bytes(&c.sub, mask),
            HirKind::Repetition(r) if r.min >= 1 => collect_first_bytes(&r.sub, mask),
            HirKind::Concat(parts) => parts.iter().any(|p| collect_first_bytes(p, mask)),
            HirKind::Alternation(alts) => {
                !alts.is_empty() && alts.iter().all(|a| collect_first_bytes(a, mask))
            }
            _ => false,
        }
    }
    let mut mask = [0_u64; 4];
    if collect_first_bytes(&hir, &mut mask) {
        let common_low: u64 = (1_u64 << b'\t') | (1_u64 << b'\n') | (1_u64 << b'\r') | (!0_u64 << 32);
        if (mask[0] & common_low) == 0 && mask[1] == 0 {
            let ctrl: Vec<u8> = (0_u8..32_u8)
                .filter(|&b| (mask[0] & (1_u64 << b)) != 0)
                .collect();
            let needs_non_ascii = if (mask[2] | mask[3]) != 0 {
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

pub(super) fn compile_compiled_regex(pat: &str) -> Result<CompiledRegex, DirectCompileError> {
    fn unwrap_cap(mut h: &Hir) -> &Hir {
        while let HirKind::Capture(c) = h.kind() {
            h = &c.sub;
        }
        h
    }
    fn extract_lit_alts(h: &Hir) -> Option<Vec<Box<[u8]>>> {
        let h = unwrap_cap(h);
        match h.kind() {
            HirKind::Literal(l) => Some(vec![l.0.clone()]),
            HirKind::Alternation(alts) if !alts.is_empty() && alts.len() <= 16 => {
                let mut out = Vec::with_capacity(alts.len());
                for a in alts {
                    if let HirKind::Literal(l) = unwrap_cap(a).kind() {
                        out.push(l.0.clone());
                    } else {
                        return None;
                    }
                }
                Some(out)
            }
            _ => None,
        }
    }
    if let Ok(hir) = regex_syntax::parse(pat) {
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
                    let inner = unwrap_cap(mid);
                    if let Some(alts) = extract_lit_alts(inner) {
                        return Ok(CompiledRegex::ExactOneOf(alts.into_boxed_slice()));
                    }
                    match inner.kind() {
                        HirKind::Class(Class::Bytes(cb))
                            if cb.ranges().iter().all(|r| r.end() < 128) =>
                        {
                            let mut mask = [0_u64; 2];
                            for r in cb.ranges() {
                                for byte in r.start()..=r.end() {
                                    mask[usize::from(byte >> 6)] |= 1_u64 << (byte & 63);
                                }
                            }
                            return Ok(CompiledRegex::SingleByteClass(mask));
                        }
                        HirKind::Class(Class::Unicode(cu))
                            if cu.ranges().iter().all(|r| r.end() <= '\x7f') =>
                        {
                            let mut mask = [0_u64; 2];
                            for r in cu.ranges() {
                                let lo = u8::try_from(u32::from(r.start())).unwrap_or(0);
                                let hi = u8::try_from(u32::from(r.end())).unwrap_or(127);
                                for byte in lo..=hi {
                                    mask[usize::from(byte >> 6)] |= 1_u64 << (byte & 63);
                                }
                            }
                            return Ok(CompiledRegex::SingleByteClass(mask));
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        let regex = Regex::new(pat).map_err(|_e| DirectCompileError::InvalidRegex)?;
        return Ok(CompiledRegex::Full { regex, min_len });
    }
    let regex = Regex::new(pat).map_err(|_e| DirectCompileError::InvalidRegex)?;
    Ok(CompiledRegex::Full { regex, min_len: 0 })
}

pub(super) fn compile_capture_pattern(pat: &str, re: Regex) -> CapturePattern {
    fn extract_class(h: &Hir) -> Option<([u64; 2], Vec<(char, char)>)> {
        let (mut ascii, mut uni) = ([0_u64; 2], Vec::new());
        match h.kind() {
            HirKind::Literal(l) => {
                let s = std::str::from_utf8(&l.0).ok()?;
                let mut chars = s.chars();
                let ch = chars.next()?;
                if chars.next().is_some() {
                    return None;
                }
                if ch.is_ascii() {
                    let b = u8::try_from(u32::from(ch)).ok()?;
                    ascii[usize::from(b >> 6)] |= 1_u64 << (b & 63);
                } else {
                    uni.push((ch, ch));
                }
                Some((ascii, uni))
            }
            HirKind::Class(Class::Unicode(cu)) => {
                for r in cu.ranges() {
                    let (lo, hi) = (r.start(), r.end());
                    if lo <= '\x7f' {
                        let b_lo = u8::try_from(u32::from(lo)).ok()?;
                        let b_hi = u8::try_from(u32::from(hi.min('\x7f'))).ok()?;
                        for b in b_lo..=b_hi {
                            ascii[usize::from(b >> 6)] |= 1_u64 << (b & 63);
                        }
                    }
                    if hi > '\x7f' {
                        uni.push((if lo <= '\x7f' { '\u{80}' } else { lo }, hi));
                    }
                }
                Some((ascii, uni))
            }
            HirKind::Class(Class::Bytes(cb)) => {
                for r in cb.ranges() {
                    if r.end() >= 128 {
                        return None;
                    }
                    for b in r.start()..=r.end() {
                        ascii[usize::from(b >> 6)] |= 1_u64 << (b & 63);
                    }
                }
                Some((ascii, uni))
            }
            _ => None,
        }
    }
    fn extract_lead_and_class(h: &Hir) -> Option<(u8, [u64; 2], Vec<(char, char)>)> {
        let HirKind::Concat(parts) = h.kind() else {
            return None;
        };
        let [a, b] = parts.as_slice() else {
            return None;
        };
        let HirKind::Literal(lit) = a.kind() else {
            return None;
        };
        if lit.0.len() != 1 || lit.0[0] >= 128 {
            return None;
        }
        let (ascii, uni) = extract_class(b)?;
        Some((lit.0[0], ascii, uni))
    }
    if let Ok(hir) = regex_syntax::parse(pat)
        && let HirKind::Alternation(alts) = hir.kind()
        && let [skip_branch, cap_branch] = alts.as_slice()
        && let HirKind::Capture(cap) = cap_branch.kind()
        && cap.index == 1
        && let Some((lead_a, skip_ascii, skip_uni)) = extract_lead_and_class(skip_branch)
        && let Some((lead_b, cap_ascii, cap_uni)) = extract_lead_and_class(&cap.sub)
        && lead_a == lead_b
    {
        return CapturePattern::EscapePair {
            lead: lead_a,
            skip_ascii,
            cap_ascii,
            skip_unicode: skip_uni.into_boxed_slice(),
            cap_unicode: cap_uni.into_boxed_slice(),
        };
    }
    CapturePattern::Group(Box::new(re))
}

pub(super) fn is_unanchored_regex(pat: &str) -> Flag {
    fn has_anchor(h: &Hir) -> bool {
        match h.kind() {
            HirKind::Look(
                Look::Start
                | Look::End
                | Look::StartLF
                | Look::EndLF
                | Look::StartCRLF
                | Look::EndCRLF,
            ) => true,
            HirKind::Capture(c) => has_anchor(&c.sub),
            HirKind::Repetition(r) => has_anchor(&r.sub),
            HirKind::Concat(xs) | HirKind::Alternation(xs) => xs.iter().any(has_anchor),
            _ => false,
        }
    }
    match HirParser::new().parse(pat) {
        Ok(hir) if !has_anchor(&hir) => Flag::Raised,
        _ => Flag::Lowered,
    }
}
