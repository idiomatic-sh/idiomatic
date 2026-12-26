//! Regex screening, comment policy compilation, and directory-gate extraction.

use super::super::types::{
    ByteBox, CiAsciiWord, CommentSpec, CompilerStr, CompilerText, PackState, RegexScreenSpec,
    ShapeCtx, WordSlice,
};
use super::{regex_opt, screening};
use crate::direct_match::concepts::vm_ir::schema::RequiredNeedle;
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::{CompiledClause, CompiledPolicy, DirectoryGate, ScreenId};
use regex::bytes::Regex;
use regex_syntax::Parser as HirParser;
use regex_syntax::hir::literal::Extractor;
use regex_syntax::hir::{Hir, HirKind, Look};
use ryo_language::Flag;
use ryo_plan::pattern_plan::types::{Comparison, EmissionPolicy, MatchProperty, MatchValue};
use std::str;

pub(super) fn screen_pos_regex(
    pat: CompilerStr<'_>,
    needles: &mut Vec<ByteBox>,
    groups: &mut Vec<Box<[ScreenId]>>,
) {
    let Ok(hir) = regex_syntax::parse(pat.0) else {
        return;
    };
    intern_hir(&hir, needles, groups);
}

pub(super) fn compile_pos_regex(
    pat: CompilerStr<'_>,
    needles_out: &mut Vec<RequiredNeedle>,
    ctx: &mut ShapeCtx<'_>,
    pos: Flag,
    scr_re: Flag,
) -> Result<Regex, DirectCompileError> {
    let re = Regex::new(pat.0).map_err(|_| DirectCompileError::InvalidRegex)?;
    if let Ok(hir) = regex_syntax::parse(pat.0) {
        regex_opt::extract_hir_needles(&hir, needles_out);
        if pos == Flag::Raised {
            let before = ctx.literal_groups.len();
            intern_hir(&hir, &mut ctx.pack.needles, &mut ctx.literal_groups);
            if ctx.literal_groups.len() == before {
                if let CiAsciiWord::Word(word) = regex_opt::extract_ci_ascii_word(&hir) {
                    let spec = RegexScreenSpec::AsciiCaseInsensitive(word);
                    let id = ctx.pack.regexes.iter().position(|r| *r == spec).map_or_else(
                        || {
                            ctx.pack.regexes.push(spec);
                            ScreenId(ctx.pack.regexes.len() - 1)
                        },
                        ScreenId,
                    );
                    if !ctx.regex_ids.contains(&id) {
                        ctx.regex_ids.push(id);
                    }
                } else if scr_re == Flag::Raised
                    && let Ok(un) = strip_anchors(hir)
                    && un.properties().minimum_len().is_some_and(|n| n > 0)
                {
                    let spec =
                        RegexScreenSpec::Pattern(CompilerText(un.to_string().into_boxed_str()));
                    let id = ctx.pack.regexes.iter().position(|r| *r == spec).map_or_else(
                        || {
                            ctx.pack.regexes.push(spec);
                            ScreenId(ctx.pack.regexes.len() - 1)
                        },
                        ScreenId,
                    );
                    if !ctx.regex_ids.contains(&id) {
                        ctx.regex_ids.push(id);
                    }
                }
            }
        }
    }
    Ok(re)
}

fn strip_anchors(hir: Hir) -> Result<Hir, DirectCompileError> {
    match hir.into_kind() {
        HirKind::Empty => Ok(Hir::empty()),
        HirKind::Literal(l) => Ok(Hir::literal(l.0)),
        HirKind::Class(c) => Ok(Hir::class(c)),
        HirKind::Look(
            Look::Start | Look::End | Look::StartLF | Look::EndLF | Look::StartCRLF | Look::EndCRLF,
        ) => Ok(Hir::empty()),
        HirKind::Look(_) => Err(DirectCompileError::InvalidRegex),
        HirKind::Repetition(mut r) => {
            r.sub = Box::new(strip_anchors(*r.sub)?);
            Ok(Hir::repetition(r))
        }
        HirKind::Capture(mut c) => {
            c.sub = Box::new(strip_anchors(*c.sub)?);
            Ok(Hir::capture(c))
        }
        HirKind::Concat(s) => Ok(Hir::concat(
            s.into_iter()
                .map(strip_anchors)
                .collect::<Result<Vec<_>, _>>()?,
        )),
        HirKind::Alternation(s) => Ok(Hir::alternation(
            s.into_iter()
                .map(strip_anchors)
                .collect::<Result<Vec<_>, _>>()?,
        )),
    }
}

fn intern_hir(hir: &Hir, needles: &mut Vec<ByteBox>, groups: &mut Vec<Box<[ScreenId]>>) {
    let seq = Extractor::new().extract(hir);
    if let Some(p) = seq.longest_common_prefix().filter(|p| p.len() >= 2) {
        let ws: [Box<[u8]>; 1] = [p.into()];
        let before = groups.len();
        screening::screen_words(WordSlice(&ws), needles, groups);
        if groups.len() > before {
            return;
        }
    }
    if let Some(s) = seq.longest_common_suffix().filter(|s| s.len() >= 2) {
        let ws: [Box<[u8]>; 1] = [s.into()];
        let before = groups.len();
        screening::screen_words(WordSlice(&ws), needles, groups);
        if groups.len() > before {
            return;
        }
    }
    if let Some(lits) = seq.literals()
        && !lits.is_empty()
        && lits.len() <= 8
    {
        let ws: Vec<Box<[u8]>> = lits.iter().map(|l| l.as_bytes().into()).collect();
        let before = groups.len();
        screening::screen_words(WordSlice(&ws), needles, groups);
        if groups.len() > before {
            return;
        }
    }
    match hir.kind() {
        HirKind::Capture(c) => intern_hir(&c.sub, needles, groups),
        HirKind::Repetition(r) if r.min >= 1 => intern_hir(&r.sub, needles, groups),
        HirKind::Concat(ps) => ps.iter().for_each(|p| intern_hir(p, needles, groups)),
        _ => {}
    }
}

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
            let names: Box<[Box<str>]> = rules.iter().map(|r| r.as_ref().into()).collect();
            if matches!(sup, EmissionPolicy::AuditComments { .. }) {
                Ok(CompiledPolicy::AuditComments(names))
            } else {
                Ok(CompiledPolicy::Comments(names))
            }
        }
    }
}

pub(super) fn compute_dir_gate(clauses: &[CompiledClause]) -> DirectoryGate {
    if clauses.is_empty() {
        return DirectoryGate::AllDirectories;
    }
    let mut ps: Vec<Box<str>> = Vec::new();
    for c in clauses {
        let p = c.file_guards.iter().find_map(|g| {
            let MatchValue::Read(_, MatchProperty::File) = &g.condition.left else {
                return None;
            };
            match (g.condition.comparison, &g.condition.right) {
                (Comparison::Equal, MatchValue::Bytes(w)) => w.as_ref().rsplit_once('/').map(
                    |(d, _)| {
                        let mut s = String::with_capacity(d.len() + 1);
                        s.push_str(d);
                        s.push('/');
                        s.into_boxed_str()
                    },
                ),
                (Comparison::Glob, MatchValue::Bytes(g)) => {
                    let s = g.as_ref();
                    let cut = s.find(['*', '?', '{', '[']).unwrap_or(s.len());
                    s[..cut].rsplit_once('/').map(|(d, _)| {
                        let mut out = String::with_capacity(d.len() + 1);
                        out.push_str(d);
                        out.push('/');
                        out.into_boxed_str()
                    })
                }
                (Comparison::Matches, MatchValue::Bytes(pat)) => {
                    let Ok(parsed) = HirParser::new().parse(pat.as_ref()) else {
                        return None;
                    };
                    let HirKind::Concat(items) = parsed.into_kind() else {
                        return None;
                    };
                    if !matches!(
                        items.first().map(Hir::kind),
                        Some(HirKind::Look(Look::Start))
                    ) {
                        return None;
                    }
                    let mut lit = Vec::new();
                    for it in items.iter().skip(1) {
                        if let HirKind::Literal(b) = it.kind() {
                            lit.extend_from_slice(&b.0);
                        } else {
                            break;
                        }
                    }
                    let Ok(prefix) = str::from_utf8(&lit) else {
                        return None;
                    };
                    prefix.rsplit_once('/').map(|(d, _)| {
                        let mut out = String::with_capacity(d.len() + 1);
                        out.push_str(d);
                        out.push('/');
                        out.into_boxed_str()
                    })
                }
                _ => None,
            }
        });
        let Some(p) = p else {
            return DirectoryGate::AllDirectories;
        };
        if !ps.contains(&p) {
            ps.push(p);
        }
    }
    DirectoryGate::Prefixes(ps.into_boxed_slice())
}
