//! SWAR byte, char-class, and regex-screen matchers for `ScreenerService`.

use crate::direct_match::schema::{BitWord, ByteVal, RegexScreenEntry, SourceBytes};
use ryo_language::Flag;
use std::str;

pub(super) fn has_non_ascii_bytes(src: SourceBytes<'_>) -> Flag {
    let chunks = src.0.chunks_exact(8);
    let rem = chunks.remainder();
    for chunk in chunks {
        let word = u64::from_ne_bytes([
            chunk[0], chunk[1], chunk[2], chunk[3], chunk[4], chunk[5], chunk[6], chunk[7],
        ]);
        if (word & 0x8080_8080_8080_8080) != 0 {
            return Flag::Raised;
        }
    }
    if rem.iter().any(|&b| b >= 0x80) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

#[inline]
const fn swar_has_byte(word: BitWord, byte: ByteVal) -> Flag {
    let x = word.0 ^ u64::from_ne_bytes([byte.0; 8]);
    if (x.wrapping_sub(0x0101_0101_0101_0101) & !x & 0x8080_8080_8080_8080) != 0 {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

#[inline]
fn unicode_lead_matches(tail: SourceBytes<'_>, entry: &RegexScreenEntry) -> Flag {
    let RegexScreenEntry::CharClass {
        unicode_lead_mask,
        unicode_ranges,
        ..
    } = entry
    else {
        return Flag::Lowered;
    };
    let Some(&b) = tail.0.first() else {
        return Flag::Lowered;
    };
    if b < 0x80 {
        return Flag::Lowered;
    }
    let idx = b - 0x80;
    if (unicode_lead_mask[usize::from(idx >> 6)] & (1_u64 << (idx & 63))) == 0 {
        return Flag::Lowered;
    }
    let window = &tail.0[..tail.0.len().min(4)];
    if let Ok(s) = str::from_utf8(window)
        && let Some(ch) = s.chars().next()
        && unicode_ranges.iter().any(|&(lo, hi)| ch >= lo && ch <= hi)
    {
        return Flag::Raised;
    }
    Flag::Lowered
}

fn char_class_matches(entry: &RegexScreenEntry, src: SourceBytes<'_>) -> Flag {
    let RegexScreenEntry::CharClass {
        control_bytes,
        unicode_ranges,
        ..
    } = entry
    else {
        return Flag::Lowered;
    };
    let (c0, c1, use_swar_ctrl) = match control_bytes.as_ref() {
        [] => (0_u8, 0_u8, false),
        [a] => (*a, *a, true),
        [a, b] => (*a, *b, true),
        _ => {
            if control_bytes
                .iter()
                .any(|&b| memchr::memchr(b, src.0).is_some())
            {
                return Flag::Raised;
            }
            (0_u8, 0_u8, false)
        }
    };
    let check_uni = !unicode_ranges.is_empty();
    let mut i = 0_usize;
    let len = src.0.len();
    while i + 8 <= len {
        let word = BitWord(u64::from_ne_bytes([
            src.0[i],
            src.0[i + 1],
            src.0[i + 2],
            src.0[i + 3],
            src.0[i + 4],
            src.0[i + 5],
            src.0[i + 6],
            src.0[i + 7],
        ]));
        if use_swar_ctrl
            && (swar_has_byte(word, ByteVal(c0)) == Flag::Raised
                || (c1 != c0 && swar_has_byte(word, ByteVal(c1)) == Flag::Raised))
        {
            return Flag::Raised;
        }
        if check_uni && (word.0 & 0x8080_8080_8080_8080) != 0 {
            for k in 0..8 {
                if unicode_lead_matches(SourceBytes(&src.0[i + k..]), entry) == Flag::Raised {
                    return Flag::Raised;
                }
            }
        }
        i += 8;
    }
    while i < len {
        let b = src.0[i];
        if use_swar_ctrl && (b == c0 || b == c1) {
            return Flag::Raised;
        }
        if check_uni && unicode_lead_matches(SourceBytes(&src.0[i..]), entry) == Flag::Raised {
            return Flag::Raised;
        }
        i += 1;
    }
    Flag::Lowered
}

pub(super) fn regex_screen_matches(entry: &RegexScreenEntry, src: SourceBytes<'_>) -> Flag {
    let matched = match entry {
        RegexScreenEntry::General(re) => re.is_match(src.0),
        RegexScreenEntry::AsciiCaseInsensitive(ac) => ac.find(src.0).is_some(),
        RegexScreenEntry::AsciiCaseInsensitiveEscape(ac) => {
            has_non_ascii_bytes(src) == Flag::Raised || ac.find(src.0).is_some()
        }
        RegexScreenEntry::CharClass { .. } => {
            return char_class_matches(entry, src);
        }
        RegexScreenEntry::NonPrintable {
            control_bytes,
            needs_non_ascii,
            regex,
        } => {
            let may_hit = (*needs_non_ascii == Flag::Raised
                && has_non_ascii_bytes(src) == Flag::Raised)
                || match control_bytes.as_ref() {
                    [] => false,
                    [a] => memchr::memchr(*a, src.0).is_some(),
                    [a, b] => memchr::memchr2(*a, *b, src.0).is_some(),
                    [a, b, c] => memchr::memchr3(*a, *b, *c, src.0).is_some(),
                    bs => bs.iter().any(|&b| memchr::memchr(b, src.0).is_some()),
                };
            may_hit && regex.is_match(src.0)
        }
    };
    if matched { Flag::Raised } else { Flag::Lowered }
}
