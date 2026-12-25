//! Comment-directive suppression indexing and final finding deduplication.

use super::condition::ensure_lines;
use super::{OutState, SpanKey};
use crate::direct_match::schema::{
    CommentDirectiveGrammar, CompiledPolicy, DirectHit, DirectProgram, DirectiveGroups,
};
use regex::bytes::Regex;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::Offset;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::RawComment;
use ryo_table::table::types::Count;

pub(super) fn finalize_hits<'a, F>(
    program: &DirectProgram,
    comments: impl FnOnce() -> &'a [RawComment],
    src: &[u8],
    mut out: OutState<F>,
) -> Result<Vec<DirectHit>, WalkError> {
    if !out.governed.is_empty() {
        let comments = comments();
        if let CommentDirectiveGrammar::Active {
            directive,
            entry,
            groups,
        } = &program.comment_grammar
            && !comments.is_empty()
        {
            let starts = ensure_lines(src, &mut out.line_starts);
            let marks = index_directives(directive, entry, *groups, src, starts, comments)?;
            out.governed.sort_unstable_by_key(|(h, _)| (h.start, h.end));
            let mut hl = 0_usize;
            for &(hit, cid) in &out.governed {
                let pos = usize::try_from(hit.start.0).map_err(|_e| WalkError::Library)?;
                while starts.get(hl + 1).is_some_and(|next| next.0 <= pos) {
                    hl += 1;
                }
                let CompiledPolicy::Comments(rule) =
                    &program.clauses.get(cid.0).ok_or(WalkError::Library)?.policy
                else {
                    out.published.push(hit);
                    continue;
                };
                if ![&[][..], rule.as_bytes()].into_iter().any(|k| {
                    marks.get(k).is_some_and(|(ls, rs)| {
                        ls.contains(&Count(hl))
                            || rs.iter().any(|&(s, e)| hit.start < e && hit.end > s)
                    })
                }) {
                    out.published.push(hit);
                }
            }
        } else {
            out.published.extend(out.governed.iter().map(|(h, _)| *h));
        }
    }
    out.published.retain(|h| {
        !out.excluded.contains(&((h.rule, h.id), (h.start, h.end)))
            && out
                .earliest
                .get(&(h.rule, h.id))
                .is_none_or(|&s| s == (h.start, h.end))
    });
    out.published
        .sort_unstable_by_key(|h| (h.rule, h.id, h.start, h.end));
    out.published.dedup();
    Ok(out.published)
}

fn index_directives<'a>(
    dir: &Regex,
    ent: &Regex,
    g: DirectiveGroups,
    src: &'a [u8],
    starts: &[Count],
    comments: &[RawComment],
) -> Result<FxHashMap<&'a [u8], (FxHashSet<Count>, Vec<SpanKey>)>, WalkError> {
    let (mut marks, mut active): (
        FxHashMap<&'a [u8], (FxHashSet<Count>, Vec<SpanKey>)>,
        FxHashMap<&'a [u8], Offset>,
    ) = (FxHashMap::default(), FxHashMap::default());
    let end_off = Offset(u32::try_from(src.len()).map_err(|_e| WalkError::Library)?);
    let (mut line, mut targets) = (0_usize, Vec::new());
    for c in comments {
        let (bs, be) = (
            usize::try_from(c.body.start.0).map_err(|_e| WalkError::Library)?,
            usize::try_from(c.body.end.0).map_err(|_e| WalkError::Library)?,
        );
        let Some(caps) = dir.captures(src.get(bs..be).ok_or(WalkError::Library)?) else {
            continue;
        };
        let cs = usize::try_from(c.span.start.0).map_err(|_e| WalkError::Library)?;
        while starts.get(line + 1).is_some_and(|next| next.0 <= cs) {
            line += 1;
        }
        targets.clear();
        if let Some(li) = g.list
            && let Some(list) = caps.get(li.0)
            && !list.as_bytes().is_empty()
            && let Some(ni) = g.name
        {
            for ec in ent.captures_iter(list.as_bytes()) {
                if let Some(n) = ec.get(ni.0) {
                    targets.push(n.as_bytes());
                }
            }
        } else {
            targets.push(b"");
        }
        if g.file.is_some_and(|x| caps.get(x.0).is_some()) {
            for &t in &targets {
                marks.entry(t).or_default().1.push((Offset(0), end_off));
            }
        } else if g.same.is_some_and(|x| caps.get(x.0).is_some()) {
            for &t in &targets {
                let _ = marks.entry(t).or_default().0.insert(Count(line));
            }
        } else if g.next.is_some_and(|x| caps.get(x.0).is_some()) {
            let mut el = line;
            let ce = usize::try_from(c.span.end.0.saturating_sub(1).max(c.span.start.0))
                .map_err(|_e| WalkError::Library)?;
            while starts.get(el + 1).is_some_and(|next| next.0 <= ce) {
                el += 1;
            }
            for &t in &targets {
                let _ = marks.entry(t).or_default().0.insert(Count(el + 1));
            }
        } else if g.disable.is_some_and(|x| caps.get(x.0).is_some()) {
            for &t in &targets {
                let _ = active.entry(t).or_insert(c.span.start);
            }
        } else if g.enable.is_some_and(|x| caps.get(x.0).is_some()) {
            for &t in &targets {
                if let Some(st) = active.remove(t) {
                    marks.entry(t).or_default().1.push((st, c.span.start));
                }
            }
        }
    }
    for (k, st) in active {
        marks.entry(k).or_default().1.push((st, end_off));
    }
    Ok(marks)
}
