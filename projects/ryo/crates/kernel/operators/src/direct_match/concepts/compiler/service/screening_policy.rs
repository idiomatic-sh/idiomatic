//! Literal/regex needle interning, HIR byte-guard classification, comment policy, and directory gates.

use super::super::types::{PackState, ShapeCtx};
use super::regex_opt;
use crate::direct_match::concepts::compiler_screening::constants::{
    BACKSLASH_BYTES, ESCAPE_AMPERSAND, ESCAPE_CR, ESCAPE_LOWER_U, ESCAPE_LOWER_X, ESCAPE_NEWLINE,
    ESCAPE_UPPER_U, MAX_LITERAL_GROUPS,
};
use crate::direct_match::concepts::compiler_screening::schema::{
    BorrowedByteSlices, ClassGuardKind, ExtractedRegexHir, LiteralScreenBuf, ParsedHir,
    SentinelSlice, ShapeScreenBuf, SmallAsciiSet, StripTask,
};
use crate::direct_match::concepts::compiler_screening::types::{CommentSpec, RegexScreenSpec};
use crate::direct_match::concepts::compiler_shape::types::{
    ByteBox, CompilerByte, CompilerBytes, CompilerStr, CompilerText, WordList, WordSlice,
};
use crate::direct_match::concepts::program_ir::schema::CompiledPolicy;
use crate::direct_match::concepts::screen_ir::schema::{RegexByteGuard, ScreenId};
use crate::direct_match::concepts::vm_ir::schema::RequiredNeedle;
use crate::direct_match::errors::DirectCompileError;
use regex_syntax::hir::literal::Extractor;
use regex_syntax::hir::{Class, ClassBytes, ClassUnicode, Hir, HirKind, Look};
use ryo_language::{Count, Flag};
use ryo_plan::pattern_plan::types::{EmissionPolicy, MatchElement};
use ryo_relations::description::types::{DirectiveSupport, EscapeIntroducers};
use std::mem;

/// Returns whether a byte sequence is selective enough for pre-parse literal screening.
pub(super) fn is_high_value_screen_word(bytes: CompilerBytes<'_>) -> Flag {
    let mut has_upper = false;
    let mut has_punct = false;
    for &byte in bytes.0 {
        if byte.is_ascii_uppercase() {
            has_upper = true;
        }
        if matches!(byte, b'_' | b'$' | b'<' | b'/' | b'\\' | b'-' | b'(') {
            has_punct = true;
        } else if !byte.is_ascii_alphanumeric() && !matches!(byte, b'.' | b':' | b')' | b'@') {
            return Flag::Lowered;
        } else {
            // Allowed non-punct alphanumeric or delimiter character.
        }
    }
    let ok_len = bytes.0.len() >= 4
        || (bytes.0.len() == 3 && has_upper)
        || (bytes.0.len() >= 2 && has_punct);
    if ok_len { Flag::Raised } else { Flag::Lowered }
}

/// Returns whether a decoded string is safe as a verbatim multi-byte literal under typed escapes.
pub(super) fn is_safe_decoded_multi(word: CompilerBytes<'_>) -> Flag {
    if word.0.len() < 3 {
        return Flag::Lowered;
    }
    for &b in word.0 {
        if !(0x21..=0x7E).contains(&b) || matches!(b, b'"' | b'\'' | b'\\' | b'/') {
            return Flag::Lowered;
        }
    }
    Flag::Raised
}

/// Picks the first rare ASCII punctuation byte inside `word` safe under `introducers`, or `0`.
pub(super) fn pick_rare_decoded_byte(
    word: CompilerBytes<'_>,
    introducers: EscapeIntroducers,
) -> CompilerByte {
    for &b in word.0 {
        let is_rare = matches!(
            b,
            b'<' | b'>'
                | b'('
                | b')'
                | b'$'
                | b'@'
                | b'#'
                | b'!'
                | b'?'
                | b'~'
                | b'^'
                | b'`'
                | b'|'
        );
        if is_rare && !(introducers == EscapeIntroducers::DoubledQuote && matches!(b, b'\'' | b'"'))
        {
            return CompilerByte(b);
        }
    }
    CompilerByte(0)
}

/// Static slice of escape sentinels for rare-byte `StringDecoded` screening.
pub(super) fn rare_escape_sentinels(introducers: EscapeIntroducers) -> SentinelSlice {
    SentinelSlice(match introducers {
        EscapeIntroducers::None => &[],
        EscapeIntroducers::UnicodeEscapeOnly => &[&ESCAPE_LOWER_U],
        EscapeIntroducers::HexUnicodeOrLineJoin => {
            &[&ESCAPE_LOWER_X, &ESCAPE_LOWER_U, &ESCAPE_UPPER_U]
        }
        EscapeIntroducers::Backslash | EscapeIntroducers::DoubledQuote => &[BACKSLASH_BYTES],
        EscapeIntroducers::BackslashAndAmpersand => &[BACKSLASH_BYTES, &ESCAPE_AMPERSAND],
    })
}

/// Static slice of escape sentinels for multi-byte `StringDecoded` screening.
pub(super) fn multi_escape_sentinels(introducers: EscapeIntroducers) -> SentinelSlice {
    SentinelSlice(match introducers {
        EscapeIntroducers::UnicodeEscapeOnly => &[&ESCAPE_LOWER_U],
        EscapeIntroducers::HexUnicodeOrLineJoin => &[
            &ESCAPE_LOWER_X,
            &ESCAPE_LOWER_U,
            &ESCAPE_UPPER_U,
            &ESCAPE_NEWLINE,
            &ESCAPE_CR,
        ],
        EscapeIntroducers::None
        | EscapeIntroducers::Backslash
        | EscapeIntroducers::BackslashAndAmpersand
        | EscapeIntroducers::DoubledQuote => &[],
    })
}

/// Interns each borrowed slice in `words` into `buf.needles` and appends the deduplicated ID group.
pub(super) fn push_literal_slices(words: BorrowedByteSlices<'_>, buf: &mut LiteralScreenBuf<'_>) {
    if buf.groups.len() >= MAX_LITERAL_GROUPS {
        return;
    }
    let group: Box<[ScreenId]> = words
        .0
        .iter()
        .map(|&bytes| {
            let key = ByteBox(Box::from(bytes));
            if let Some(&id) = buf.needles.index.get(&key) {
                id
            } else {
                let id = ScreenId(buf.needles.items.len());
                buf.needles.items.push(ByteBox(Box::from(bytes)));
                let prev = buf.needles.index.insert(key, id);
                debug_assert!(prev.is_none(), "needle index duplicate ScreenId");
                id
            }
        })
        .collect();
    for existing in buf.groups.iter() {
        if existing.as_ref() == group.as_ref() {
            return;
        }
    }
    buf.groups.push(group);
}

/// Interns each word in `words` into `buf.needles` and appends the deduplicated ID group.
pub(super) fn push_literal_group(words: WordSlice<'_>, buf: &mut LiteralScreenBuf<'_>) {
    let mut slices: [&[u8]; 16] = [&[]; 16];
    let mut len = 0_usize;
    for word in words.0 {
        if let Some(slot) = slices.get_mut(len) {
            *slot = word.as_ref();
            len += 1;
        }
    }
    if len == words.0.len()
        && let Some(sub) = slices.get(..len)
    {
        push_literal_slices(BorrowedByteSlices(sub), buf);
    }
}

/// Screens a small disjunction of candidate words if every word is high-value.
pub(super) fn screen_words(words: WordSlice<'_>, buf: &mut LiteralScreenBuf<'_>) {
    if words.0.is_empty() || words.0.len() > 8 {
        return;
    }
    for bytes in words.0 {
        if is_high_value_screen_word(CompilerBytes(bytes.as_ref())) == Flag::Lowered {
            return;
        }
    }
    push_literal_group(words, buf);
}

/// Interns a borrowed regex pattern and byte guard into `buf.regexes` and `buf.regex_ids`.
pub(super) fn intern_regex_pattern(
    pat: CompilerStr<'_>,
    guard: RegexByteGuard,
    buf: &mut ShapeScreenBuf<'_>,
) {
    intern_regex_spec(
        RegexScreenSpec::Pattern {
            pattern: CompilerText(Box::from(pat.0)),
            guard,
        },
        buf,
    );
}

/// Interns `spec` into `buf.regexes` and records its deduplicated screen ID in `buf.regex_ids`.
pub(super) fn intern_regex_spec(spec: RegexScreenSpec, buf: &mut ShapeScreenBuf<'_>) {
    let found_id = match buf.regexes.iter().position(|existing| *existing == spec) {
        Some(idx) => ScreenId(idx),
        None => {
            let id = ScreenId(buf.regexes.len());
            buf.regexes.push(spec);
            id
        }
    };
    if !buf.regex_ids.contains(&found_id) {
        buf.regex_ids.push(found_id);
    }
}

/// Extracts literal prefix, suffix, or alternation needles from `hir` into screen groups.
pub(super) fn intern_hir_literals(hir: &Hir, buf: &mut LiteralScreenBuf<'_>) {
    let mut stack = vec![hir];
    let mut lit_words: Vec<Box<[u8]>> = Vec::with_capacity(8);
    while let Some(cur) = stack.pop() {
        let seq = Extractor::new().extract(cur);
        let mut interned = false;
        if let Some(prefix) = seq.longest_common_prefix().filter(|pref| pref.len() >= 2) {
            let ws: [Box<[u8]>; 1] = [prefix.into()];
            let before = buf.groups.len();
            screen_words(WordSlice(&ws), buf);
            if buf.groups.len() > before {
                interned = true;
            }
        }
        if !interned && let Some(suffix) = seq.longest_common_suffix().filter(|suf| suf.len() >= 2)
        {
            let ws: [Box<[u8]>; 1] = [suffix.into()];
            let before = buf.groups.len();
            screen_words(WordSlice(&ws), buf);
            if buf.groups.len() > before {
                interned = true;
            }
        }
        if !interned
            && let Some(lits) = seq.literals()
            && !lits.is_empty()
            && lits.len() <= 8
        {
            lit_words.clear();
            lit_words.extend(lits.iter().map(|lit| Box::from(lit.as_bytes())));
            let before = buf.groups.len();
            screen_words(WordSlice(&lit_words), buf);
            if buf.groups.len() > before {
                interned = true;
            }
        }
        if interned {
            continue;
        }
        match cur.kind() {
            HirKind::Capture(cap) => stack.push(&cap.sub),
            HirKind::Repetition(rep) if rep.min >= 1 => stack.push(&rep.sub),
            HirKind::Concat(parts) => stack.extend(parts.iter().rev()),
            HirKind::Empty
            | HirKind::Literal(_)
            | HirKind::Class(_)
            | HirKind::Look(_)
            | HirKind::Repetition(_)
            | HirKind::Alternation(_) => {}
        }
    }
}

/// Extracts literal screen needles from a positive regex pattern without compiling it.
pub(super) fn screen_pos_regex(pat: CompilerStr<'_>, buf: &mut LiteralScreenBuf<'_>) {
    if let Ok(hir) = regex_syntax::parse(pat.0) {
        intern_hir_literals(&hir, buf);
    }
}

/// Parses `pat` HIR once and extracts required byte needles without compiling a byte regex engine.
fn extract_needles_and_hir(pat: CompilerStr<'_>) -> ExtractedRegexHir {
    let mut needles = Vec::new();
    let parsed = match regex_syntax::parse(pat.0) {
        Ok(hir) => {
            regex_opt::extract_hir_needles(&hir, &mut needles);
            ParsedHir::Parsed(hir)
        }
        Err(..) => ParsedHir::Unparsed,
    };
    ExtractedRegexHir { needles, parsed }
}

/// Extracts required byte needles for a positive regex on a non-positive branch without screening.
pub(super) fn screen_pos_regex_unscreened(pat: CompilerStr<'_>) -> Vec<RequiredNeedle> {
    extract_needles_and_hir(pat).needles
}

/// Extracts required byte needles and populates literal/regex screens on a non-root positive branch.
pub(super) fn screen_pos_regex_positive(
    pat: CompilerStr<'_>,
    ctx: &mut ShapeCtx<'_>,
) -> Vec<RequiredNeedle> {
    let res = extract_needles_and_hir(pat);
    let ParsedHir::Parsed(hir) = res.parsed else {
        return res.needles;
    };
    let before = ctx.literal_groups.len();
    {
        let mut lit_buf = LiteralScreenBuf {
            needles: &mut ctx.pack.needles,
            groups: &mut ctx.literal_groups,
        };
        intern_hir_literals(&hir, &mut lit_buf);
    }
    if ctx.literal_groups.len() > before {
        return res.needles;
    }
    if let Ok(unanchored) = strip_anchors(hir)
        && regex_opt::is_ci_ascii_word_hir(&unanchored) == Flag::Raised
    {
        let mut buf = ShapeScreenBuf {
            needles: &mut ctx.pack.needles,
            groups: &mut ctx.literal_groups,
            regexes: &mut ctx.pack.regexes,
            regex_ids: &mut ctx.regex_ids,
        };
        intern_regex_pattern(
            CompilerStr(&unanchored.to_string()),
            RegexByteGuard::None,
            &mut buf,
        );
    }
    res.needles
}

/// Classifies a byte class into common-ASCII, rare-control, or pure non-ASCII.
fn classify_byte_class(cb: &ClassBytes) -> ClassGuardKind {
    let mut saw_rare_ctrl = false;
    for range in cb.ranges() {
        let (lo, hi) = (range.start(), range.end());
        if lo < 0x80 {
            if hi >= 0x20
                || (lo <= b'\t' && b'\t' <= hi)
                || (lo <= b'\n' && b'\n' <= hi)
                || (lo <= b'\r' && b'\r' <= hi)
            {
                return ClassGuardKind::CommonAscii;
            }
            saw_rare_ctrl = true;
        }
    }
    if saw_rare_ctrl {
        ClassGuardKind::RareControl
    } else {
        ClassGuardKind::NonAsciiOnly
    }
}

/// Classifies a Unicode class into common-ASCII, rare-control, or pure non-ASCII.
fn classify_unicode_class(cu: &ClassUnicode) -> ClassGuardKind {
    let mut saw_rare_ctrl = false;
    for range in cu.ranges() {
        let (lo, hi) = (u32::from(range.start()), u32::from(range.end()));
        if lo < 0x80 {
            if hi >= 0x20
                || (lo <= u32::from(b'\t') && u32::from(b'\t') <= hi)
                || (lo <= u32::from(b'\n') && u32::from(b'\n') <= hi)
                || (lo <= u32::from(b'\r') && u32::from(b'\r') <= hi)
            {
                return ClassGuardKind::CommonAscii;
            }
            saw_rare_ctrl = true;
        }
    }
    if saw_rare_ctrl {
        ClassGuardKind::RareControl
    } else {
        ClassGuardKind::NonAsciiOnly
    }
}

/// Classifies whether every match of `hir` must begin with a non-ASCII or rare control byte.
fn classify_regex_byte_guard(root: &Hir) -> RegexByteGuard {
    let mut stack = vec![root];
    let mut saw_rare_ctrl = false;
    let mut saw_any = false;
    while let Some(hir) = stack.pop() {
        match hir.kind() {
            HirKind::Capture(cap) => stack.push(&cap.sub),
            HirKind::Repetition(rep) if rep.min >= 1 => stack.push(&rep.sub),
            HirKind::Concat(parts) => {
                let Some(first) = parts.first() else {
                    return RegexByteGuard::None;
                };
                if first.properties().minimum_len() == Some(0) {
                    return RegexByteGuard::None;
                }
                stack.push(first);
            }
            HirKind::Alternation(alts) if !alts.is_empty() => stack.extend(alts.iter()),
            HirKind::Literal(lit) => {
                let Some(&byte) = lit.0.first() else {
                    return RegexByteGuard::None;
                };
                saw_any = true;
                if byte < 0x80 {
                    if byte < 0x20 && !matches!(byte, b'\t' | b'\n' | b'\r') {
                        saw_rare_ctrl = true;
                    } else {
                        return RegexByteGuard::None;
                    }
                }
            }
            HirKind::Class(Class::Bytes(cb)) => {
                saw_any = true;
                match classify_byte_class(cb) {
                    ClassGuardKind::CommonAscii => return RegexByteGuard::None,
                    ClassGuardKind::RareControl => saw_rare_ctrl = true,
                    ClassGuardKind::NonAsciiOnly => {}
                }
            }
            HirKind::Class(Class::Unicode(cu)) => {
                saw_any = true;
                match classify_unicode_class(cu) {
                    ClassGuardKind::CommonAscii => return RegexByteGuard::None,
                    ClassGuardKind::RareControl => saw_rare_ctrl = true,
                    ClassGuardKind::NonAsciiOnly => {}
                }
            }
            HirKind::Empty
            | HirKind::Look(_)
            | HirKind::Repetition(_)
            | HirKind::Alternation(_) => {
                return RegexByteGuard::None;
            }
        }
    }
    if !saw_any {
        RegexByteGuard::None
    } else if saw_rare_ctrl {
        RegexByteGuard::NonPrintableOrNonAscii
    } else {
        RegexByteGuard::NonAscii
    }
}

/// Extracts `<= 3` pure-ASCII bytes from a small single-byte literal or character class.
fn extract_small_ascii_class(hir: &Hir) -> SmallAsciiSet {
    let inner = regex_opt::unwrap_cap(hir);
    let mut bytes: Vec<Box<[u8]>> = Vec::with_capacity(3);
    match inner.kind() {
        HirKind::Literal(lit) if lit.0.len() == 1 && lit.0[0] < 0x80 => {
            bytes.push(Box::from([lit.0[0]]));
        }
        HirKind::Class(Class::Bytes(cb)) => {
            for range in cb.ranges() {
                if range.end() >= 0x80
                    || usize::from(range.end() - range.start()) + 1 + bytes.len() > 3
                {
                    return SmallAsciiSet::None;
                }
                bytes.extend((range.start()..=range.end()).map(|b| Box::from([b])));
            }
        }
        HirKind::Class(Class::Unicode(cu)) => {
            for range in cu.ranges() {
                if range.end() > '\x7f' {
                    return SmallAsciiSet::None;
                }
                let (Ok(lo), Ok(hi)) = (
                    u8::try_from(u32::from(range.start())),
                    u8::try_from(u32::from(range.end())),
                ) else {
                    return SmallAsciiSet::None;
                };
                if usize::from(hi - lo) + 1 + bytes.len() > 3 {
                    return SmallAsciiSet::None;
                }
                bytes.extend((lo..=hi).map(|b| Box::from([b])));
            }
        }
        _ => return SmallAsciiSet::None,
    }
    if bytes.is_empty() {
        SmallAsciiSet::None
    } else {
        SmallAsciiSet::Bytes(WordList(bytes.into_boxed_slice()))
    }
}

/// Extracts hoistable literals for a general whole-file regex screen (`>= 2` bytes or rare punct).
fn extract_general_regex_guard_literals(hir: &Hir) -> WordList {
    let seq = Extractor::new().extract(hir);
    if let Some(pref) = seq.longest_common_prefix() {
        if pref.len() >= 2 {
            return WordList(Box::new([Box::from(pref)]));
        }
        if let [byte] = pref
            && matches!(*byte, b'\\' | b'$' | b'@' | b'~' | b'^' | b'`' | b'|')
        {
            return WordList(Box::new([Box::from([*byte])]));
        }
    }
    if let Some(lits) = seq.literals()
        && !lits.is_empty()
        && ((lits.len() <= 8 && lits.iter().all(|lit| lit.as_bytes().len() >= 2))
            || (lits.len() <= 16 && lits.iter().all(|lit| lit.as_bytes().len() >= 3)))
    {
        return WordList(lits.iter().map(|lit| Box::from(lit.as_bytes())).collect());
    }
    WordList(Box::new([]))
}

/// Extracts required byte needles and populates literal and regex screens on the clause root.
pub(super) fn screen_pos_regex_root(
    pat: CompilerStr<'_>,
    element: MatchElement,
    ctx: &mut ShapeCtx<'_>,
) -> Vec<RequiredNeedle> {
    let res = extract_needles_and_hir(pat);
    let ParsedHir::Parsed(hir) = res.parsed else {
        return res.needles;
    };
    let before = ctx.literal_groups.len();
    {
        let mut lit_buf = LiteralScreenBuf {
            needles: &mut ctx.pack.needles,
            groups: &mut ctx.literal_groups,
        };
        intern_hir_literals(&hir, &mut lit_buf);
    }
    if ctx.literal_groups.len() > before {
        return res.needles;
    }
    if element == MatchElement::Line
        && let Some(min_len) = hir.properties().minimum_len().filter(|&n| n >= 32)
    {
        let mut buf = ShapeScreenBuf {
            needles: &mut ctx.pack.needles,
            groups: &mut ctx.literal_groups,
            regexes: &mut ctx.pack.regexes,
            regex_ids: &mut ctx.regex_ids,
        };
        intern_regex_spec(RegexScreenSpec::MinLineLen(Count(min_len)), &mut buf);
        return res.needles;
    }
    let Ok(unanchored) = strip_anchors(hir) else {
        return res.needles;
    };
    if !unanchored
        .properties()
        .minimum_len()
        .is_some_and(|min_len| min_len > 0)
    {
        return res.needles;
    }
    if let SmallAsciiSet::Bytes(words) = extract_small_ascii_class(&unanchored) {
        let mut lit_buf = LiteralScreenBuf {
            needles: &mut ctx.pack.needles,
            groups: &mut ctx.literal_groups,
        };
        push_literal_group(WordSlice(&words.0), &mut lit_buf);
        return res.needles;
    }
    let guard = classify_regex_byte_guard(&unanchored);
    let hoisted = if guard == RegexByteGuard::None {
        extract_general_regex_guard_literals(&unanchored)
    } else {
        WordList(Box::new([]))
    };
    let selective_ci = guard == RegexByteGuard::None
        && regex_opt::is_ci_ascii_word_hir(&unanchored) == Flag::Raised;
    if guard != RegexByteGuard::None || !hoisted.0.is_empty() || selective_ci {
        if !hoisted.0.is_empty() {
            let mut lit_buf = LiteralScreenBuf {
                needles: &mut ctx.pack.needles,
                groups: &mut ctx.literal_groups,
            };
            push_literal_group(WordSlice(&hoisted.0), &mut lit_buf);
        }
        let mut buf = ShapeScreenBuf {
            needles: &mut ctx.pack.needles,
            groups: &mut ctx.literal_groups,
            regexes: &mut ctx.pack.regexes,
            regex_ids: &mut ctx.regex_ids,
        };
        intern_regex_pattern(CompilerStr(&unanchored.to_string()), guard, &mut buf);
    }
    res.needles
}

/// Removes line/start/end anchors from `hir`, rejecting non-anchor lookarounds.
fn strip_anchors(hir: Hir) -> Result<Hir, DirectCompileError> {
    let mut tasks = vec![StripTask::Visit(hir)];
    let mut results: Vec<Hir> = Vec::with_capacity(8);
    while let Some(task) = tasks.pop() {
        match task {
            StripTask::Visit(node) => match node.into_kind() {
                HirKind::Empty => results.push(Hir::empty()),
                HirKind::Literal(lit) => results.push(Hir::literal(lit.0)),
                HirKind::Class(class) => results.push(Hir::class(class)),
                HirKind::Look(look) => {
                    if matches!(
                        look,
                        Look::Start
                            | Look::End
                            | Look::StartLF
                            | Look::EndLF
                            | Look::StartCRLF
                            | Look::EndCRLF
                    ) {
                        results.push(Hir::empty());
                    } else {
                        return Err(DirectCompileError::InvalidRegex);
                    }
                }
                HirKind::Repetition(mut rep) => {
                    let sub = mem::replace(&mut *rep.sub, Hir::empty());
                    tasks.push(StripTask::BuildRepetition(rep));
                    tasks.push(StripTask::Visit(sub));
                }
                HirKind::Capture(mut cap) => {
                    let sub = mem::replace(&mut *cap.sub, Hir::empty());
                    tasks.push(StripTask::BuildCapture(cap));
                    tasks.push(StripTask::Visit(sub));
                }
                HirKind::Concat(items) => {
                    tasks.push(StripTask::BuildConcat(Count(items.len())));
                    tasks.extend(items.into_iter().rev().map(StripTask::Visit));
                }
                HirKind::Alternation(items) => {
                    tasks.push(StripTask::BuildAlternation(Count(items.len())));
                    tasks.extend(items.into_iter().rev().map(StripTask::Visit));
                }
            },
            StripTask::BuildRepetition(mut rep) => {
                let Some(sub) = results.pop() else {
                    return Err(DirectCompileError::InvalidRegex);
                };
                *rep.sub = sub;
                results.push(Hir::repetition(rep));
            }
            StripTask::BuildCapture(mut cap) => {
                let Some(sub) = results.pop() else {
                    return Err(DirectCompileError::InvalidRegex);
                };
                *cap.sub = sub;
                results.push(Hir::capture(cap));
            }
            StripTask::BuildConcat(count) => {
                let start = results.len().saturating_sub(count.0);
                let items: Vec<Hir> = results.drain(start..).collect();
                results.push(Hir::concat(items));
            }
            StripTask::BuildAlternation(count) => {
                let start = results.len().saturating_sub(count.0);
                let items: Vec<Hir> = results.drain(start..).collect();
                results.push(Hir::alternation(items));
            }
        }
    }
    results.pop().ok_or(DirectCompileError::InvalidRegex)
}

/// Compiles a clause's emission/suppression policy and checks comment grammar consistency.
pub(super) fn compile_policy(
    sup: &EmissionPolicy,
    st: &mut PackState,
) -> Result<CompiledPolicy, DirectCompileError> {
    match sup {
        EmissionPolicy::Unconditional => Ok(CompiledPolicy::Unconditional),
        EmissionPolicy::Suppress(req) => match st.capabilities.scoped_directives {
            DirectiveSupport::Unsupported => Ok(CompiledPolicy::Unconditional),
            DirectiveSupport::ScopedAttributes => {
                let targets: Box<[Box<str>]> = req
                    .argument
                    .as_ref()
                    .split(',')
                    .map(str::trim)
                    .filter(|name| !name.is_empty())
                    .map(Box::from)
                    .collect();
                Ok(CompiledPolicy::SuppressAttributes {
                    targets,
                    owner: req.owner,
                })
            }
        },
        EmissionPolicy::Comments {
            rules,
            directive,
            entry,
        }
        | EmissionPolicy::AuditComments {
            rules,
            directive,
            entry,
        } => {
            let dir_s = CompilerText(directive.as_ref().into());
            let ent_s = CompilerText(entry.as_ref().into());
            match &st.comment_spec {
                CommentSpec::Defined {
                    directive: pd,
                    entry: pe,
                } => {
                    if *pd != dir_s || *pe != ent_s {
                        return Err(DirectCompileError::ConflictingCommentGrammar);
                    }
                }
                CommentSpec::Absent => {
                    st.comment_spec = CommentSpec::Defined {
                        directive: dir_s,
                        entry: ent_s,
                    };
                }
            }
            let names: Box<[Box<str>]> = rules.iter().map(|rule| rule.as_ref().into()).collect();
            if matches!(sup, EmissionPolicy::AuditComments { .. }) {
                Ok(CompiledPolicy::AuditComments(names))
            } else {
                Ok(CompiledPolicy::Comments(names))
            }
        }
    }
}
