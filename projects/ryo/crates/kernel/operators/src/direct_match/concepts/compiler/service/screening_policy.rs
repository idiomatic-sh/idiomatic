//! Regex screening, comment policy compilation, and directory-gate extraction.

use super::super::types::{
    CiAsciiWords, CommentSpec, CompilerStr, CompilerText, PackState, RegexScreenSpec, ShapeCtx,
    WordSlice,
};
use super::regex_opt;
use super::screening::{LiteralScreenSink, ShapeScreenSink};
use crate::direct_match::concepts::vm_ir::schema::RequiredNeedle;
use crate::direct_match::concepts::vm_ir::search::CompiledByteRegex;
use crate::direct_match::errors::DirectCompileError;
use crate::direct_match::schema::CompiledClause;
use crate::direct_match::schema::internal::{CompiledPolicy, DirectoryGate};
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

/// Extracts literal screen needles from a positive regex pattern without compiling it.
pub(super) fn screen_pos_regex(pat: CompilerStr<'_>, sink: &mut LiteralScreenSink<'_>) {
    let Ok(hir) = regex_syntax::parse(pat.0) else {
        return;
    };
    HirScreenInterner { sink }.intern_hir(&hir);
}

/// Extracts literal or case-insensitive ASCII screen needles from a positive raw-source regex.
pub(super) fn screen_pos_regex_with_ci(pat: CompilerStr<'_>, sink: &mut ShapeScreenSink<'_>) {
    let Ok(hir) = regex_syntax::parse(pat.0) else {
        return;
    };
    let before = sink.groups.len();
    {
        let mut literals = sink.literals();
        HirScreenInterner {
            sink: &mut literals,
        }
        .intern_hir(&hir);
    }
    if sink.groups.len() == before
        && let CiAsciiWords::Words(words) = regex_opt::extract_ci_ascii_words(&hir)
    {
        sink.intern_regex_spec(RegexScreenSpec::CiAscii(words.into_boxed_slice()));
    }
}

/// Result of parsing a positive regex's HIR for needle and screen extraction.
enum ParsedHir {
    /// Pattern parsed cleanly into an HIR tree.
    Parsed(Hir),
    /// Pattern could not be parsed by `regex_syntax`.
    Unparsed,
}

/// Compiled positive regex paired with its extracted required byte needles.
pub(super) struct CompiledPosRegex {
    /// Compiled byte regex for runtime evaluation.
    pub(super) regex: CompiledByteRegex,
    /// Required byte needles extracted from the pattern HIR.
    pub(super) needles: Vec<RequiredNeedle>,
}

/// Compiles `pat`, extracts required byte needles, and returns any parsed HIR.
fn compile_and_extract_needles(
    pat: CompilerStr<'_>,
) -> Result<(CompiledPosRegex, ParsedHir), DirectCompileError> {
    let Ok(regex) = CompiledByteRegex::new(pat.0) else {
        return Err(DirectCompileError::InvalidRegex);
    };
    let mut needles = Vec::new();
    let parsed = match regex_syntax::parse(pat.0) {
        Ok(hir) => {
            regex_opt::extract_hir_needles(&hir, &mut needles);
            ParsedHir::Parsed(hir)
        }
        Err(_) => ParsedHir::Unparsed,
    };
    Ok((CompiledPosRegex { regex, needles }, parsed))
}

/// Stateful helper registering literal, CI, or regex screens into `ShapeCtx`.
struct ShapeHirScreener<'a, 'b> {
    /// Active shape lowering context.
    ctx: &'a mut ShapeCtx<'b>,
}

impl ShapeHirScreener<'_, '_> {
    /// Attempts to register literal or case-insensitive ASCII screens for `hir`.
    /// Returns [`Flag::Raised`] if a screen was registered.
    fn screen_literals_or_ci(&mut self, hir: &Hir) -> Flag {
        let before = self.ctx.literal_groups.len();
        {
            let mut sink = LiteralScreenSink {
                needles: &mut self.ctx.pack.needles,
                groups: &mut self.ctx.literal_groups,
            };
            HirScreenInterner { sink: &mut sink }.intern_hir(hir);
        }
        if self.ctx.literal_groups.len() > before {
            return Flag::Raised;
        }
        if let CiAsciiWords::Words(words) = regex_opt::extract_ci_ascii_words(hir) {
            ShapeScreenSink {
                needles: &mut self.ctx.pack.needles,
                groups: &mut self.ctx.literal_groups,
                regexes: &mut self.ctx.pack.regexes,
                regex_ids: &mut self.ctx.regex_ids,
            }
            .intern_regex_spec(RegexScreenSpec::CiAscii(words.into_boxed_slice()));
            return Flag::Raised;
        }
        Flag::Lowered
    }
}

/// Compiles a positive regex pattern on a non-positive branch without pre-parse screening.
pub(super) fn compile_pos_regex_unscreened(
    pat: CompilerStr<'_>,
) -> Result<CompiledPosRegex, DirectCompileError> {
    let (compiled, _) = compile_and_extract_needles(pat)?;
    Ok(compiled)
}

/// Compiles a positive regex pattern on a non-root positive branch and populates literal/CI screens.
pub(super) fn compile_pos_regex_positive(
    pat: CompilerStr<'_>,
    ctx: &mut ShapeCtx<'_>,
) -> Result<CompiledPosRegex, DirectCompileError> {
    let (compiled, parsed) = compile_and_extract_needles(pat)?;
    if let ParsedHir::Parsed(hir) = parsed {
        match (ShapeHirScreener { ctx }).screen_literals_or_ci(&hir) {
            Flag::Raised | Flag::Lowered => {}
        }
    }
    Ok(compiled)
}

/// Compiles a positive regex pattern on the clause root and populates literal, CI, and regex screens.
pub(super) fn compile_pos_regex_root(
    pat: CompilerStr<'_>,
    element: MatchElement,
    ctx: &mut ShapeCtx<'_>,
) -> Result<CompiledPosRegex, DirectCompileError> {
    let (compiled, parsed) = compile_and_extract_needles(pat)?;
    if let ParsedHir::Parsed(hir) = parsed
        && (ShapeHirScreener { ctx }).screen_literals_or_ci(&hir) == Flag::Lowered
    {
        let min_line = if element == MatchElement::Line {
            hir.properties()
                .minimum_len()
                .filter(|&min_len| min_len >= 32)
        } else {
            None
        };
        let mut sink = ShapeScreenSink {
            needles: &mut ctx.pack.needles,
            groups: &mut ctx.literal_groups,
            regexes: &mut ctx.pack.regexes,
            regex_ids: &mut ctx.regex_ids,
        };
        if let Some(min_len) = min_line {
            sink.intern_regex_spec(RegexScreenSpec::MinLineLen(Count(min_len)));
        } else if let Ok(unanchored) = strip_anchors(hir)
            && unanchored
                .properties()
                .minimum_len()
                .is_some_and(|min_len| min_len > 0)
        {
            match regex_opt::classify_whole_file_screen(&unanchored) {
                regex_opt::WholeFileRegexScreen::Skip => {}
                regex_opt::WholeFileRegexScreen::Specialized => {
                    sink.intern_regex_spec(RegexScreenSpec::Pattern(CompilerText(
                        unanchored.to_string().into_boxed_str(),
                    )));
                }
                regex_opt::WholeFileRegexScreen::GeneralWithLiterals(words) => {
                    sink.literals().push_group(WordSlice(&words));
                    sink.intern_regex_spec(RegexScreenSpec::Pattern(CompilerText(
                        unanchored.to_string().into_boxed_str(),
                    )));
                }
            }
        } else {
            // Pattern cannot be safely lowered to a whole-file screen.
        }
    }
    Ok(compiled)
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
            StripTask::BuildConcat(count) => {
                let start = results.len().saturating_sub(count);
                let items: Vec<Hir> = results.drain(start..).collect();
                results.push(Hir::concat(items));
            }
            StripTask::BuildAlternation(count) => {
                let start = results.len().saturating_sub(count);
                let items: Vec<Hir> = results.drain(start..).collect();
                results.push(Hir::alternation(items));
            }
        }
    }
    results.pop().ok_or(DirectCompileError::InvalidRegex)
}

/// Stateful driver extracting literal prefix, suffix, or alternation needles from HIR into a sink.
struct HirScreenInterner<'a, 'b> {
    /// Target literal screen sink.
    sink: &'a mut LiteralScreenSink<'b>,
}

impl HirScreenInterner<'_, '_> {
    /// Extracts literal prefix, suffix, or alternation needles from `hir` into screen groups.
    fn intern_hir(&mut self, hir: &Hir) {
        let mut stack = vec![hir];
        while let Some(cur) = stack.pop() {
            let seq = Extractor::new().extract(cur);
            let mut interned = false;
            if let Some(prefix) = seq.longest_common_prefix().filter(|pref| pref.len() >= 2) {
                let ws: [Box<[u8]>; 1] = [prefix.into()];
                let before = self.sink.groups.len();
                self.sink.screen_words(WordSlice(&ws));
                if self.sink.groups.len() > before {
                    interned = true;
                }
            }
            if !interned
                && let Some(suffix) = seq.longest_common_suffix().filter(|suf| suf.len() >= 2)
            {
                let ws: [Box<[u8]>; 1] = [suffix.into()];
                let before = self.sink.groups.len();
                self.sink.screen_words(WordSlice(&ws));
                if self.sink.groups.len() > before {
                    interned = true;
                }
            }
            if !interned
                && let Some(lits) = seq.literals()
                && !lits.is_empty()
                && lits.len() <= 8
            {
                let ws: Vec<Box<[u8]>> = lits.iter().map(|lit| lit.as_bytes().into()).collect();
                let before = self.sink.groups.len();
                self.sink.screen_words(WordSlice(&ws));
                if self.sink.groups.len() > before {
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
}

/// Compiles a clause's emission/suppression policy and checks comment grammar consistency.
pub(super) fn compile_policy(
    sup: &EmissionPolicy,
    st: &mut PackState,
) -> Result<CompiledPolicy, DirectCompileError> {
    match sup {
        EmissionPolicy::Unconditional => Ok(CompiledPolicy::Unconditional),
        EmissionPolicy::Suppress(req) => match st.capabilities.scoped_directives {
            ryo_relations::description::types::DirectiveSupport::Unsupported => {
                Ok(CompiledPolicy::Unconditional)
            }
            ryo_relations::description::types::DirectiveSupport::ScopedAttributes => {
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

/// Borrowed slash-terminated directory prefix slice of `path` (zero allocation).
fn slash_dir_slice(path: &str) -> Option<&str> {
    let pos = path.rfind('/')?;
    path.get(..=pos)
}

/// Reusable scratch state extracting mandatory directory prefixes across clauses.
struct DirPrefixExtractor {
    /// Reusable byte buffer for leading anchored regex literals.
    lit: Vec<u8>,
}

impl DirPrefixExtractor {
    /// Creates an extractor with a reusable literal scratch buffer.
    fn new() -> Self {
        Self {
            lit: Vec::with_capacity(64),
        }
    }

    /// Extracts a leading anchored directory prefix from a file-path regex pattern.
    fn extract_regex(&mut self, pat: &str) -> DirPrefix {
        const RETAIN_CAP: usize = 256;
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
        self.lit.clear();
        if self.lit.capacity() > RETAIN_CAP {
            self.lit.shrink_to(RETAIN_CAP);
        }
        for item in items.iter().skip(1) {
            if let HirKind::Literal(bytes) = item.kind() {
                self.lit.extend_from_slice(&bytes.0);
            } else {
                break;
            }
        }
        match str::from_utf8(&self.lit).ok().and_then(slash_dir_slice) {
            Some(prefix) => DirPrefix::Prefix(prefix.into()),
            None => DirPrefix::Unrestricted,
        }
    }

    /// Extracts a required directory prefix from a clause's file guards, if one is proven.
    fn extract_clause(&mut self, clause: &CompiledClause) -> DirPrefix {
        for guard in &clause.file_guards {
            let MatchValue::Read(_, MatchProperty::File) = &guard.condition.left else {
                continue;
            };
            let found = match (guard.condition.comparison, &guard.condition.right) {
                (Comparison::Equal, MatchValue::Bytes(word)) => {
                    match slash_dir_slice(word.as_ref()) {
                        Some(prefix) => DirPrefix::Prefix(prefix.into()),
                        None => DirPrefix::Unrestricted,
                    }
                }
                (Comparison::Glob, MatchValue::Bytes(glob)) => {
                    let text = glob.as_ref();
                    let prefix = text.split(['*', '?', '{', '[']).next().unwrap_or(text);
                    match slash_dir_slice(prefix) {
                        Some(dir) => DirPrefix::Prefix(dir.into()),
                        None => DirPrefix::Unrestricted,
                    }
                }
                (Comparison::Matches, MatchValue::Bytes(pat)) => self.extract_regex(pat.as_ref()),
                _ => DirPrefix::Unrestricted,
            };
            if let DirPrefix::Prefix(_) = found {
                return found;
            }
        }
        DirPrefix::Unrestricted
    }
}

/// Computes the pack-wide directory gate from all clauses' file-path guards.
pub(super) fn compute_dir_gate(clauses: &[CompiledClause]) -> DirectoryGate {
    if clauses.is_empty() {
        return DirectoryGate::AllDirectories;
    }
    let mut seen: FxHashSet<Box<str>> = FxHashSet::default();
    let mut prefixes: Vec<Box<str>> = Vec::with_capacity(clauses.len());
    let mut extractor = DirPrefixExtractor::new();
    for clause in clauses {
        let DirPrefix::Prefix(prefix) = extractor.extract_clause(clause) else {
            return DirectoryGate::AllDirectories;
        };
        if !seen.contains(&prefix) {
            seen.extend([Box::<str>::from(prefix.as_ref())]);
            prefixes.push(prefix);
        }
    }
    DirectoryGate::Prefixes(prefixes.into_boxed_slice())
}
