//! Pure fast-gate and token-root predicate evaluation helpers.

use crate::direct_match::concepts::vm_ir::schema::{
    ClauseFastGate, CompiledNeedle, CompiledRegex, RequiredNeedle,
};
use crate::direct_match::schema::internal::{
    FG_HAS_FIRST_BYTE, FG_HAS_MAX_END, FG_HAS_NEEDLES, TokenRootPresence,
};
use crate::direct_match::schema::{ClauseId, DirectProgram, SourceBytes};
use ryo_language::walk::concepts::syntax_tree::schema::SyntaxToken;
use ryo_language::{Flag, Offset};

/// Test whether an ASCII byte is present in a 128-bit ASCII bitset.
#[inline]
fn ascii_mask_contains(mask: &[u64; 2], byte: u8) -> Flag {
    if byte < 128 {
        let word_idx = usize::from(byte >> 6_u8);
        if let Some(&word) = mask.get(word_idx)
            && (word & (1_u64 << (byte & 63_u8))) != 0
        {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Test whether any compiled literal pattern in a disjunction appears in `hay`.
#[inline]
fn any_needle_matches(patterns: &[CompiledNeedle], hay: SourceBytes<'_>) -> Flag {
    for pattern in patterns {
        let matched = match pattern {
            CompiledNeedle::Empty => true,
            CompiledNeedle::Byte(byte) => memchr::memchr(*byte, hay.0).is_some(),
            CompiledNeedle::NonAscii => !hay.0.is_ascii(),
            CompiledNeedle::Finder(_, finder) => finder.is_match(hay.0) == Flag::Raised,
        };
        if matched {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Test whether every required needle disjunction is satisfied by `hay`.
#[inline]
fn needles_ok(needles: &[RequiredNeedle], hay: SourceBytes<'_>) -> Flag {
    for RequiredNeedle::AnyOf(patterns) in needles {
        if any_needle_matches(patterns, hay) == Flag::Lowered {
            return Flag::Lowered;
        }
    }
    Flag::Raised
}

/// Evaluate a compiled token regex against `hay`.
#[inline]
fn token_regex_matches(regex: &CompiledRegex, hay: SourceBytes<'_>) -> Flag {
    let matched = match regex {
        CompiledRegex::StartsWith(prefix) => hay.0.starts_with(prefix),
        CompiledRegex::EndsWith(suffix) => hay.0.ends_with(suffix),
        CompiledRegex::ExactOneOf(set) => set.iter().any(|word| word.as_ref() == hay.0),
        CompiledRegex::SingleByteClass(mask) => {
            hay.0.len() == 1
                && hay
                    .0
                    .first()
                    .is_some_and(|&byte| ascii_mask_contains(mask, byte) == Flag::Raised)
        }
        CompiledRegex::PrefixAsciiClass(detail) => {
            hay.0.starts_with(&detail.prefix)
                && hay.0.len() >= detail.prefix.len() + usize::from(detail.min_rep)
                && hay.0.get(detail.prefix.len()..).is_some_and(|tail| {
                    tail.iter()
                        .all(|&byte| ascii_mask_contains(&detail.class, byte) == Flag::Raised)
                })
        }
        CompiledRegex::AnyAsciiOrWords(detail) => {
            hay.0
                .iter()
                .any(|&byte| ascii_mask_contains(&detail.mask, byte) == Flag::Raised)
                || detail
                    .words
                    .iter()
                    .any(|word| memchr::memmem::find(hay.0, word).is_some())
        }
        CompiledRegex::StartsWithOneOf(detail) => {
            if hay.0.len() < detail.min_len {
                false
            } else if detail.has_first_byte == Flag::Raised
                && let Some(&byte) = hay.0.first()
                && ascii_mask_contains(&detail.first_byte, byte) == Flag::Lowered
            {
                false
            } else {
                detail
                    .prefixes
                    .iter()
                    .any(|prefix| hay.0.starts_with(prefix))
            }
        }
        CompiledRegex::Full(detail) => {
            if hay.0.len() < detail.min_len {
                false
            } else if detail.has_first_byte == Flag::Raised
                && let Some(&byte) = hay.0.first()
                && ascii_mask_contains(&detail.first_byte, byte) == Flag::Lowered
            {
                false
            } else {
                detail.regex.is_match(hay.0) == Flag::Raised
            }
        }
    };
    if matched { Flag::Raised } else { Flag::Lowered }
}

/// Test whether `start` is preceded only by horizontal whitespace back to the start of its line.
#[inline]
fn is_line_head(source: SourceBytes<'_>, start: Offset) -> Flag {
    let idx = usize::try_from(start.0).unwrap_or(0);
    let prefix = match source.0.get(..idx) {
        Some(slice) => slice,
        None => &[],
    };
    for &byte in prefix.iter().rev() {
        if byte == b'\n' || byte == b'\r' {
            return Flag::Raised;
        }
        if byte != b' ' && byte != b'\t' && byte != 0x0c {
            return Flag::Lowered;
        }
    }
    Flag::Raised
}

/// Run fast-gate and token-root checks for a single candidate clause on `tok`.
#[inline]
pub(super) fn admit_token_gate(
    program: &DirectProgram,
    cid: ClauseId,
    gate: ClauseFastGate,
    tok: SyntaxToken,
    source: SourceBytes<'_>,
    tbytes: SourceBytes<'_>,
) -> Flag {
    if tbytes.0.len() < usize::from(gate.min_len) {
        return Flag::Lowered;
    }
    if (gate.flags & FG_HAS_MAX_END) != 0 && tok.span.end.0 > gate.max_end {
        return Flag::Lowered;
    }
    if gate.needle_a != 0 {
        let found = if gate.needle_b != 0 {
            memchr::memchr2(gate.needle_a, gate.needle_b, tbytes.0).is_some()
        } else {
            memchr::memchr(gate.needle_a, tbytes.0).is_some()
        };
        if !found {
            return Flag::Lowered;
        }
    }
    let Some(clause) = program.body.clauses.get(cid.0) else {
        return Flag::Lowered;
    };
    if (gate.flags & FG_HAS_FIRST_BYTE) != 0
        && let Some(&byte) = tbytes.0.first()
        && byte < 128
        && ascii_mask_contains(&clause.first_byte, byte) == Flag::Lowered
    {
        return Flag::Lowered;
    }
    if (gate.flags & FG_HAS_NEEDLES) != 0
        && needles_ok(&clause.root_needles, tbytes) == Flag::Lowered
    {
        return Flag::Lowered;
    }
    if let TokenRootPresence::Token(meta) = &clause.token_root {
        if meta.require_line_head == Flag::Raised
            && is_line_head(source, tok.span.start) == Flag::Lowered
        {
            return Flag::Lowered;
        }
        if !meta.root_matches.is_empty()
            && !meta
                .root_matches
                .iter()
                .all(|regex| token_regex_matches(regex, tbytes) == Flag::Raised)
        {
            return Flag::Lowered;
        }
    }
    Flag::Raised
}
