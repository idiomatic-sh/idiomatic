//! Literal/regex needle interning, HIR screening, comment policy compilation, and directory-gate extraction.

use super::super::types::{PackState, ShapeCtx};
use super::regex_opt;
use super::search_build;
use crate::direct_match::concepts::compiler_screening::schema::{
    ByteVecBuf, CompiledPosRegex, CompiledPosRegexHir, DirPrefix, DirPrefixKey, DirSlice,
    LiteralScreenBuf, ParsedHir, ShapeScreenBuf, StripTask,
};
use crate::direct_match::concepts::compiler_screening::types::{
    CiAsciiWords, CommentSpec, RegexScreenSpec, WholeFileRegexScreen,
};
use crate::direct_match::concepts::compiler_shape::types::{
    ByteBox, CompilerByte, CompilerBytes, CompilerStr, CompilerText, WordSlice,
};
use crate::direct_match::concepts::program_ir::schema::{CompiledPolicy, DirectoryGate};
use crate::direct_match::concepts::screen_ir::schema::ScreenId;
use crate::direct_match::concepts::vm_search::schema::RegexPattern;
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::CompiledClause;
use regex_syntax::Parser as HirParser;
use regex_syntax::hir::literal::Extractor;
use regex_syntax::hir::{Hir, HirKind, Look};
use rustc_hash::FxHashSet;
use ryo_language::{Count, Flag};
use ryo_plan::pattern_plan::types::{
    Comparison, EmissionPolicy, MatchElement, MatchProperty, MatchValue,
};
use ryo_relations::description::types::DirectiveSupport;
use std::{mem, str};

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

/// Returns whether `byte` is a rare non-alphanumeric ASCII punctuation byte safe for `StringDecoded` screening.
pub(super) const fn is_rare_decoded_byte(byte: CompilerByte) -> Flag {
    if matches!(
        byte.0,
        b'<' | b'>' | b'(' | b')' | b'$' | b'@' | b'#' | b'!' | b'?' | b'~' | b'^' | b'`' | b'|'
    ) {
        Flag::Raised
    } else {
        Flag::Lowered
    }
}

/// Interns each word in `words` into `buf.needles` and appends the deduplicated ID group.
pub(super) fn push_literal_group(words: WordSlice<'_>, buf: &mut LiteralScreenBuf<'_>) {
    let group: Box<[ScreenId]> = words
        .0
        .iter()
        .map(|bytes| {
            let key = ByteBox(Box::from(bytes.as_ref()));
            if let Some(&id) = buf.needles.index.get(&key) {
                id
            } else {
                let id = ScreenId(buf.needles.items.len());
                buf.needles.items.push(ByteBox(Box::from(bytes.as_ref())));
                let prev = buf.needles.index.insert(key, id);
                debug_assert!(
                    prev.is_none(),
                    "needle index must not overwrite an existing interned ScreenId"
                );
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

/// Interns `spec` into `buf.regexes` and records its deduplicated screen ID in `buf.regex_ids`.
pub(super) fn intern_regex_spec(spec: RegexScreenSpec, buf: &mut ShapeScreenBuf<'_>) {
    let mut found_id = ScreenId(buf.regexes.len());
    let mut matched = false;
    for (idx, existing) in buf.regexes.iter().enumerate() {
        if *existing == spec {
            found_id = ScreenId(idx);
            matched = true;
            break;
        }
    }
    if !matched {
        buf.regexes.push(spec);
    }
    for &existing_id in buf.regex_ids.iter() {
        if existing_id == found_id {
            return;
        }
    }
    buf.regex_ids.push(found_id);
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
    match regex_syntax::parse(pat.0) {
        Ok(hir) => intern_hir_literals(&hir, buf),
        Err(..) => {}
    }
}

/// Extracts literal or case-insensitive ASCII screen needles from a positive raw-source regex.
pub(super) fn screen_pos_regex_with_ci(pat: CompilerStr<'_>, buf: &mut ShapeScreenBuf<'_>) {
    let hir = match regex_syntax::parse(pat.0) {
        Ok(hir) => hir,
        Err(..) => return,
    };
    let before = buf.groups.len();
    {
        let mut literals = LiteralScreenBuf {
            needles: buf.needles,
            groups: buf.groups,
        };
        intern_hir_literals(&hir, &mut literals);
    }
    if buf.groups.len() == before
        && let CiAsciiWords::Words(words) = regex_opt::extract_ci_ascii_words(&hir)
    {
        intern_regex_spec(RegexScreenSpec::CiAscii(words.into_boxed_slice()), buf);
    }
}

/// Compiles `pat`, extracts required byte needles, and returns any parsed HIR.
fn compile_and_extract_needles(
    pat: CompilerStr<'_>,
) -> Result<CompiledPosRegexHir, DirectCompileError> {
    let regex = match search_build::build_byte_regex(RegexPattern(pat.0)) {
        Ok(regex) => regex,
        Err(..) => return Err(DirectCompileError::InvalidRegex),
    };
    let mut needles = Vec::new();
    let parsed = match regex_syntax::parse(pat.0) {
        Ok(hir) => {
            regex_opt::extract_hir_needles(&hir, &mut needles);
            ParsedHir::Parsed(hir)
        }
        Err(..) => ParsedHir::Unparsed,
    };
    Ok(CompiledPosRegexHir {
        compiled: CompiledPosRegex { regex, needles },
        parsed,
    })
}

/// Registers literal or case-insensitive ASCII screens for `hir`, returning `Flag::Raised` if added.
pub(super) fn screen_ctx_literals_or_ci(hir: &Hir, ctx: &mut ShapeCtx<'_>) -> Flag {
    let before = ctx.literal_groups.len();
    {
        let mut lit_buf = LiteralScreenBuf {
            needles: &mut ctx.pack.needles,
            groups: &mut ctx.literal_groups,
        };
        intern_hir_literals(hir, &mut lit_buf);
    }
    if ctx.literal_groups.len() > before {
        return Flag::Raised;
    }
    if let CiAsciiWords::Words(words) = regex_opt::extract_ci_ascii_words(hir) {
        let mut shape_buf = ShapeScreenBuf {
            needles: &mut ctx.pack.needles,
            groups: &mut ctx.literal_groups,
            regexes: &mut ctx.pack.regexes,
            regex_ids: &mut ctx.regex_ids,
        };
        intern_regex_spec(
            RegexScreenSpec::CiAscii(words.into_boxed_slice()),
            &mut shape_buf,
        );
        return Flag::Raised;
    }
    Flag::Lowered
}

/// Compiles a positive regex pattern on a non-positive branch without pre-parse screening.
pub(super) fn compile_pos_regex_unscreened(
    pat: CompilerStr<'_>,
) -> Result<CompiledPosRegex, DirectCompileError> {
    let res = compile_and_extract_needles(pat)?;
    Ok(res.compiled)
}

/// Compiles a positive regex pattern on a non-root positive branch and populates literal/CI screens.
pub(super) fn compile_pos_regex_positive(
    pat: CompilerStr<'_>,
    ctx: &mut ShapeCtx<'_>,
) -> Result<CompiledPosRegex, DirectCompileError> {
    let res = compile_and_extract_needles(pat)?;
    if let ParsedHir::Parsed(hir) = res.parsed {
        match screen_ctx_literals_or_ci(&hir, ctx) {
            Flag::Raised | Flag::Lowered => {}
        }
    }
    Ok(res.compiled)
}

/// Compiles a positive regex pattern on the clause root and populates literal, CI, and regex screens.
pub(super) fn compile_pos_regex_root(
    pat: CompilerStr<'_>,
    element: MatchElement,
    ctx: &mut ShapeCtx<'_>,
) -> Result<CompiledPosRegex, DirectCompileError> {
    let res = compile_and_extract_needles(pat)?;
    if let ParsedHir::Parsed(hir) = res.parsed
        && screen_ctx_literals_or_ci(&hir, ctx) == Flag::Lowered
    {
        let min_line = if element == MatchElement::Line {
            hir.properties()
                .minimum_len()
                .filter(|&min_len| min_len >= 32)
        } else {
            None
        };
        let mut buf = ShapeScreenBuf {
            needles: &mut ctx.pack.needles,
            groups: &mut ctx.literal_groups,
            regexes: &mut ctx.pack.regexes,
            regex_ids: &mut ctx.regex_ids,
        };
        if let Some(min_len) = min_line {
            intern_regex_spec(RegexScreenSpec::MinLineLen(Count(min_len)), &mut buf);
        } else if let Ok(unanchored) = strip_anchors(hir)
            && unanchored
                .properties()
                .minimum_len()
                .is_some_and(|min_len| min_len > 0)
        {
            match regex_opt::classify_whole_file_screen(&unanchored) {
                WholeFileRegexScreen::Skip => {}
                WholeFileRegexScreen::Specialized => {
                    intern_regex_spec(
                        RegexScreenSpec::Pattern(CompilerText(
                            unanchored.to_string().into_boxed_str(),
                        )),
                        &mut buf,
                    );
                }
                WholeFileRegexScreen::GeneralWithLiterals(words) => {
                    let mut lit_buf = LiteralScreenBuf {
                        needles: buf.needles,
                        groups: buf.groups,
                    };
                    push_literal_group(WordSlice(&words.0), &mut lit_buf);
                    intern_regex_spec(
                        RegexScreenSpec::Pattern(CompilerText(
                            unanchored.to_string().into_boxed_str(),
                        )),
                        &mut buf,
                    );
                }
            }
        } else {
            // Pattern cannot be safely lowered to a whole-file screen.
        }
    }
    Ok(res.compiled)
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

/// Extracts the borrowed slash-terminated directory prefix slice of `path` without allocating.
fn slash_dir_slice(path: CompilerStr<'_>) -> DirSlice<'_> {
    match path.0.rfind('/') {
        Some(pos) => match path.0.get(..=pos) {
            Some(prefix) => DirSlice::Found(CompilerStr(prefix)),
            None => DirSlice::Absent,
        },
        None => DirSlice::Absent,
    }
}

/// Extracts a leading anchored directory prefix from a file-path regex pattern into `lit`.
pub(super) fn extract_regex_dir_prefix(pat: CompilerStr<'_>, lit: &mut ByteVecBuf) -> DirPrefix {
    const RETAIN_CAP: usize = 256;
    let parsed = match HirParser::new().parse(pat.0) {
        Ok(parsed) => parsed,
        Err(..) => return DirPrefix::Unrestricted,
    };
    let HirKind::Concat(items) = parsed.into_kind() else {
        return DirPrefix::Unrestricted;
    };
    if !matches!(
        items.first().map(Hir::kind),
        Some(HirKind::Look(Look::Start))
    ) {
        return DirPrefix::Unrestricted;
    }
    lit.0.clear();
    if lit.0.capacity() > RETAIN_CAP {
        lit.0.shrink_to(RETAIN_CAP);
    }
    for item in items.iter().skip(1) {
        if let HirKind::Literal(bytes) = item.kind() {
            lit.0.extend_from_slice(&bytes.0);
        } else {
            break;
        }
    }
    match str::from_utf8(&lit.0) {
        Ok(text) => match slash_dir_slice(CompilerStr(text)) {
            DirSlice::Found(prefix) => DirPrefix::Prefix(CompilerText(prefix.0.into())),
            DirSlice::Absent => DirPrefix::Unrestricted,
        },
        Err(..) => DirPrefix::Unrestricted,
    }
}

/// Extracts a required directory prefix from a clause's file guards, if one is proven.
pub(super) fn extract_clause_dir_prefix(
    clause: &CompiledClause,
    lit: &mut ByteVecBuf,
) -> DirPrefix {
    for guard in &clause.file_guards {
        let MatchValue::Read(_, MatchProperty::File) = &guard.condition.left else {
            continue;
        };
        let found = match (guard.condition.comparison, &guard.condition.right) {
            (Comparison::Equal, MatchValue::Bytes(word)) => {
                match slash_dir_slice(CompilerStr(word.as_ref())) {
                    DirSlice::Found(prefix) => DirPrefix::Prefix(CompilerText(prefix.0.into())),
                    DirSlice::Absent => DirPrefix::Unrestricted,
                }
            }
            (Comparison::Glob, MatchValue::Bytes(glob)) => {
                let text = glob.as_ref();
                let prefix = match text.split(['*', '?', '{', '[']).next() {
                    Some(part) => part,
                    None => text,
                };
                match slash_dir_slice(CompilerStr(prefix)) {
                    DirSlice::Found(dir) => DirPrefix::Prefix(CompilerText(dir.0.into())),
                    DirSlice::Absent => DirPrefix::Unrestricted,
                }
            }
            (Comparison::Matches, MatchValue::Bytes(pat)) => {
                extract_regex_dir_prefix(CompilerStr(pat.as_ref()), lit)
            }
            _ => DirPrefix::Unrestricted,
        };
        if let DirPrefix::Prefix(_) = found {
            return found;
        }
    }
    DirPrefix::Unrestricted
}

/// Computes the pack-wide directory gate from all clauses' file-path guards.
pub(super) fn compute_dir_gate(clauses: &[CompiledClause]) -> DirectoryGate {
    if clauses.is_empty() {
        return DirectoryGate::AllDirectories;
    }
    let mut seen: FxHashSet<DirPrefixKey> = FxHashSet::default();
    let mut prefixes: Vec<Box<str>> = Vec::with_capacity(clauses.len());
    let mut lit = ByteVecBuf(Vec::with_capacity(64));
    for clause in clauses {
        let DirPrefix::Prefix(prefix) = extract_clause_dir_prefix(clause, &mut lit) else {
            return DirectoryGate::AllDirectories;
        };
        let key = DirPrefixKey(Box::from(prefix.0.as_ref()));
        if !seen.contains(&key) {
            seen.extend([key]);
            prefixes.push(prefix.0);
        }
    }
    DirectoryGate::Prefixes(prefixes.into_boxed_slice())
}
