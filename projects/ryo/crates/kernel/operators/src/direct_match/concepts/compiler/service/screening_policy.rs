//! Regex screening, comment policy compilation, and directory-gate extraction.

use super::super::types::{
    CiAsciiWords, CommentSpec, CompilerStr, CompilerText, NeedleInterner, PackState,
    RegexScreenSpec, ShapeCtx, WordSlice,
};
use super::{regex_opt, screening};
use crate::direct_match::concepts::vm_ir::schema::RequiredNeedle;
use crate::direct_match::concepts::vm_ir::search::CompiledByteRegex;
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::CompiledClause;
use crate::direct_match::schema::internal::{CompiledPolicy, DirectoryGate, ScreenId};
use regex_syntax::Parser as HirParser;
use regex_syntax::hir::literal::Extractor;
use regex_syntax::hir::{Capture, Hir, HirKind, Look, Repetition};
use rustc_hash::FxHashSet;
use ryo_language::{Count, Flag};
use ryo_plan::pattern_plan::types::{
    Comparison, EmissionPolicy, MatchElement, MatchProperty, MatchValue,
};
use std::{mem, str};

/// Result of attempting to extract a mandatory directory prefix from a clause's file guards.
enum DirPrefix {
    /// Every file matching this clause lies under the given slash-terminated prefix.
    Prefix(Box<str>),
    /// No constant directory prefix can be proven for this clause.
    Unrestricted,
}

/// Interns a regex screen spec into `pack` and records its screen ID on the current clause.
fn intern_regex_spec(spec: RegexScreenSpec, pack: &mut PackState, regex_ids: &mut Vec<ScreenId>) {
    let id = pack
        .regexes
        .iter()
        .position(|existing| *existing == spec)
        .map_or_else(
            || {
                pack.regexes.push(spec);
                ScreenId(pack.regexes.len() - 1)
            },
            ScreenId,
        );
    if !regex_ids.contains(&id) {
        regex_ids.push(id);
    }
}

/// Extracts literal screen needles from a positive regex pattern without compiling it.
pub(super) fn screen_pos_regex(
    pat: CompilerStr<'_>,
    needles: &mut NeedleInterner,
    groups: &mut Vec<Box<[ScreenId]>>,
) {
    let Ok(hir) = regex_syntax::parse(pat.0) else {
        return;
    };
    intern_hir(&hir, needles, groups);
}

/// Extracts literal or case-insensitive ASCII screen needles from a positive raw-source regex.
pub(super) fn screen_pos_regex_with_ci(
    pat: CompilerStr<'_>,
    needles: &mut NeedleInterner,
    groups: &mut Vec<Box<[ScreenId]>>,
    regexes: &mut Vec<RegexScreenSpec>,
    regex_ids: &mut Vec<ScreenId>,
) {
    let Ok(hir) = regex_syntax::parse(pat.0) else {
        return;
    };
    let before = groups.len();
    intern_hir(&hir, needles, groups);
    if groups.len() == before
        && let CiAsciiWords::Words(words) = regex_opt::extract_ci_ascii_words(&hir)
    {
        let spec = RegexScreenSpec::CiAscii(words.into_boxed_slice());
        let id = regexes
            .iter()
            .position(|existing| *existing == spec)
            .map_or_else(
                || {
                    regexes.push(spec);
                    ScreenId(regexes.len() - 1)
                },
                ScreenId,
            );
        if !regex_ids.contains(&id) {
            regex_ids.push(id);
        }
    }
}

/// Result of parsing a positive regex's HIR for needle and screen extraction.
enum ParsedHir {
    /// Pattern parsed cleanly into an HIR tree.
    Parsed(Hir),
    /// Pattern could not be parsed by `regex_syntax`.
    Unparsed,
}

/// Compiles `pat`, extracts required byte needles, and returns any parsed HIR.
fn compile_and_extract_needles(
    pat: CompilerStr<'_>,
    needles_out: &mut Vec<RequiredNeedle>,
) -> Result<(CompiledByteRegex, ParsedHir), DirectCompileError> {
    let Ok(re) = CompiledByteRegex::new(pat.0) else {
        return Err(DirectCompileError::InvalidRegex);
    };
    let parsed = match regex_syntax::parse(pat.0) {
        Ok(hir) => {
            regex_opt::extract_hir_needles(&hir, needles_out);
            ParsedHir::Parsed(hir)
        }
        Err(_) => ParsedHir::Unparsed,
    };
    Ok((re, parsed))
}

/// Attempts to register literal or case-insensitive ASCII screens for `hir`.
/// Returns [`Flag::Raised`] if a screen was registered.
fn try_screen_hir_literals_or_ci(hir: &Hir, ctx: &mut ShapeCtx<'_>) -> Flag {
    let before = ctx.literal_groups.len();
    intern_hir(hir, &mut ctx.pack.needles, &mut ctx.literal_groups);
    if ctx.literal_groups.len() > before {
        return Flag::Raised;
    }
    if let CiAsciiWords::Words(words) = regex_opt::extract_ci_ascii_words(hir) {
        intern_regex_spec(
            RegexScreenSpec::CiAscii(words.into_boxed_slice()),
            ctx.pack,
            &mut ctx.regex_ids,
        );
        return Flag::Raised;
    }
    Flag::Lowered
}

/// Compiles a positive regex pattern on a non-positive branch without pre-parse screening.
pub(super) fn compile_pos_regex_unscreened(
    pat: CompilerStr<'_>,
    needles_out: &mut Vec<RequiredNeedle>,
) -> Result<CompiledByteRegex, DirectCompileError> {
    let (re, _) = compile_and_extract_needles(pat, needles_out)?;
    Ok(re)
}

/// Compiles a positive regex pattern on a non-root positive branch and populates literal/CI screens.
pub(super) fn compile_pos_regex_positive(
    pat: CompilerStr<'_>,
    needles_out: &mut Vec<RequiredNeedle>,
    ctx: &mut ShapeCtx<'_>,
) -> Result<CompiledByteRegex, DirectCompileError> {
    let (re, parsed) = compile_and_extract_needles(pat, needles_out)?;
    if let ParsedHir::Parsed(hir) = parsed {
        match try_screen_hir_literals_or_ci(&hir, ctx) {
            Flag::Raised | Flag::Lowered => {}
        }
    }
    Ok(re)
}

/// Compiles a positive regex pattern on the clause root and populates literal, CI, and regex screens.
pub(super) fn compile_pos_regex_root(
    pat: CompilerStr<'_>,
    element: MatchElement,
    needles_out: &mut Vec<RequiredNeedle>,
    ctx: &mut ShapeCtx<'_>,
) -> Result<CompiledByteRegex, DirectCompileError> {
    let (re, parsed) = compile_and_extract_needles(pat, needles_out)?;
    if let ParsedHir::Parsed(hir) = parsed
        && try_screen_hir_literals_or_ci(&hir, ctx) == Flag::Lowered
    {
        let min_line = if element == MatchElement::Line {
            hir.properties()
                .minimum_len()
                .filter(|&min_len| min_len >= 32)
        } else {
            None
        };
        if let Some(min_len) = min_line {
            intern_regex_spec(
                RegexScreenSpec::MinLineLen(Count(min_len)),
                ctx.pack,
                &mut ctx.regex_ids,
            );
        } else if let Ok(unanchored) = strip_anchors(hir)
            && unanchored
                .properties()
                .minimum_len()
                .is_some_and(|min_len| min_len > 0)
        {
            intern_regex_spec(
                RegexScreenSpec::Pattern(CompilerText(unanchored.to_string().into_boxed_str())),
                ctx.pack,
                &mut ctx.regex_ids,
            );
        } else {
            // Pattern cannot be safely lowered to a whole-file screen.
        }
    }
    Ok(re)
}

/// Worklist step for iterative anchor stripping over an HIR tree.
enum StripTask {
    /// Inspect an HIR node and queue its children.
    Visit(Hir),
    /// Reassemble a repetition node from the top of the result stack.
    BuildRepetition(Repetition),
    /// Reassemble a capture node from the top of the result stack.
    BuildCapture(Capture),
    /// Reassemble a concatenation of the top `usize` results.
    BuildConcat(usize),
    /// Reassemble an alternation of the top `usize` results.
    BuildAlternation(usize),
}

/// Pops `count` HIR items from `results` and pushes their `Hir::concat`.
fn finish_hir_concat(results: &mut Vec<Hir>, count: usize) {
    let start = results.len().saturating_sub(count);
    let items: Vec<Hir> = results.drain(start..).collect();
    results.push(Hir::concat(items));
}

/// Pops `count` HIR items from `results` and pushes their `Hir::alternation`.
fn finish_hir_alternation(results: &mut Vec<Hir>, count: usize) {
    let start = results.len().saturating_sub(count);
    let items: Vec<Hir> = results.drain(start..).collect();
    results.push(Hir::alternation(items));
}

/// Removes line/start/end anchors from `hir`, rejecting non-anchor lookarounds.
fn strip_anchors(hir: Hir) -> Result<Hir, DirectCompileError> {
    let mut tasks = vec![StripTask::Visit(hir)];
    let mut results: Vec<Hir> = Vec::new();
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
                    tasks.push(StripTask::BuildConcat(items.len()));
                    tasks.extend(items.into_iter().rev().map(StripTask::Visit));
                }
                HirKind::Alternation(items) => {
                    tasks.push(StripTask::BuildAlternation(items.len()));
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
            StripTask::BuildConcat(count) => finish_hir_concat(&mut results, count),
            StripTask::BuildAlternation(count) => finish_hir_alternation(&mut results, count),
        }
    }
    results.pop().ok_or(DirectCompileError::InvalidRegex)
}

/// Attempts to extract prefix, suffix, or bounded alternation literals directly from `hir`.
fn try_intern_hir_literals(
    hir: &Hir,
    needles: &mut NeedleInterner,
    groups: &mut Vec<Box<[ScreenId]>>,
) -> Flag {
    let seq = Extractor::new().extract(hir);
    if let Some(prefix) = seq.longest_common_prefix().filter(|pref| pref.len() >= 2) {
        let ws: [Box<[u8]>; 1] = [prefix.into()];
        let before = groups.len();
        screening::screen_words(WordSlice(&ws), needles, groups);
        if groups.len() > before {
            return Flag::Raised;
        }
    }
    if let Some(suffix) = seq.longest_common_suffix().filter(|suf| suf.len() >= 2) {
        let ws: [Box<[u8]>; 1] = [suffix.into()];
        let before = groups.len();
        screening::screen_words(WordSlice(&ws), needles, groups);
        if groups.len() > before {
            return Flag::Raised;
        }
    }
    if let Some(lits) = seq.literals()
        && !lits.is_empty()
        && lits.len() <= 8
    {
        let ws: Vec<Box<[u8]>> = lits.iter().map(|lit| lit.as_bytes().into()).collect();
        let before = groups.len();
        screening::screen_words(WordSlice(&ws), needles, groups);
        if groups.len() > before {
            return Flag::Raised;
        }
    }
    Flag::Lowered
}

/// Extracts literal prefix, suffix, or alternation needles from `hir` into screen groups.
fn intern_hir(hir: &Hir, needles: &mut NeedleInterner, groups: &mut Vec<Box<[ScreenId]>>) {
    let mut stack = vec![hir];
    while let Some(cur) = stack.pop() {
        if try_intern_hir_literals(cur, needles, groups) == Flag::Raised {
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

/// Compiles a clause's emission/suppression policy and checks comment grammar consistency.
pub(super) fn compile_policy(
    sup: &EmissionPolicy,
    st: &mut PackState,
) -> Result<CompiledPolicy, DirectCompileError> {
    match sup {
        EmissionPolicy::Unconditional => Ok(CompiledPolicy::Unconditional),
        EmissionPolicy::Suppress(req) => Ok(CompiledPolicy::Suppress(req.clone())),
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

/// Builds a slash-terminated directory prefix from a literal path string.
fn slash_dir_prefix(path: &str) -> DirPrefix {
    match path.rsplit_once('/') {
        Some((dir, _)) => {
            let mut out = String::with_capacity(dir.len() + 1);
            out.push_str(dir);
            out.push('/');
            DirPrefix::Prefix(out.into_boxed_str())
        }
        None => DirPrefix::Unrestricted,
    }
}

/// Extracts a leading anchored directory prefix from a file-path regex pattern.
fn regex_dir_prefix(pat: &str, lit: &mut Vec<u8>) -> DirPrefix {
    let Ok(parsed) = HirParser::new().parse(pat) else {
        return DirPrefix::Unrestricted;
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
    lit.clear();
    for item in items.iter().skip(1) {
        if let HirKind::Literal(bytes) = item.kind() {
            lit.extend_from_slice(&bytes.0);
        } else {
            break;
        }
    }
    match str::from_utf8(lit) {
        Ok(prefix) => slash_dir_prefix(prefix),
        Err(_) => DirPrefix::Unrestricted,
    }
}

/// Extracts a required directory prefix from a clause's file guards, if one is proven.
fn clause_dir_prefix(clause: &CompiledClause) -> DirPrefix {
    let mut lit = Vec::new();
    for guard in &clause.file_guards {
        let MatchValue::Read(_, MatchProperty::File) = &guard.condition.left else {
            continue;
        };
        let found = match (guard.condition.comparison, &guard.condition.right) {
            (Comparison::Equal, MatchValue::Bytes(word)) => slash_dir_prefix(word.as_ref()),
            (Comparison::Glob, MatchValue::Bytes(glob)) => {
                let text = glob.as_ref();
                let prefix = text.split(['*', '?', '{', '[']).next().unwrap_or(text);
                slash_dir_prefix(prefix)
            }
            (Comparison::Matches, MatchValue::Bytes(pat)) => {
                regex_dir_prefix(pat.as_ref(), &mut lit)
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
    let mut seen: FxHashSet<Box<str>> = FxHashSet::default();
    let mut prefixes: Vec<Box<str>> = Vec::new();
    for clause in clauses {
        let DirPrefix::Prefix(prefix) = clause_dir_prefix(clause) else {
            return DirectoryGate::AllDirectories;
        };
        if !seen.contains(&prefix) {
            seen.extend([Box::<str>::from(prefix.as_ref())]);
            prefixes.push(prefix);
        }
    }
    DirectoryGate::Prefixes(prefixes.into_boxed_slice())
}
