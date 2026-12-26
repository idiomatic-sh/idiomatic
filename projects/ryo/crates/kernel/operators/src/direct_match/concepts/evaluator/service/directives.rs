//! Comment-directive suppression application, unused-directive auditing, and final finding deduplication.

use super::super::types::{
    AuditedDirective, DirectiveScope, DirectiveTarget, EvalSpanKey, ExcludedKey, GovernedHit,
    HitKey, MarkedRange, OutState, PublishedHit, RangeMatchMode,
};
use super::{EvaluatorReader, directives_parse, extent};
use crate::direct_match::schema::{
    CommentDirectiveGrammar, CompiledPolicy, DirectBoundNode, DirectHit, DirectProgram,
    NodeIdentity, SourceBytes,
};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::RawComment;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::{Flag, KindBits, Offset};
use ryo_table::table::types::Count;
use std::iter;

#[inline]
fn same_anchor<N: Eq>(a: DirectBoundNode<N>, b: DirectBoundNode<N>) -> Flag {
    let eq = match (a, b) {
        (DirectBoundNode::Node(x), DirectBoundNode::Node(y)) => x == y,
        (
            DirectBoundNode::Token {
                owner: ox,
                token: tx,
            },
            DirectBoundNode::Token {
                owner: oy,
                token: ty,
            },
        ) => ox == oy && tx.span == ty.span && tx.kind == ty.kind,
        (DirectBoundNode::Leaf, DirectBoundNode::Leaf) => true,
        _ => false,
    };
    if eq { Flag::Raised } else { Flag::Lowered }
}

#[inline]
fn range_contains_hit(range: MarkedRange, hit: DirectHit) -> Flag {
    let matched = match range.mode {
        RangeMatchMode::Overlap => {
            if hit.start == hit.end {
                hit.start >= range.span.start && hit.start <= range.span.end
            } else {
                hit.start < range.span.end && range.span.start < hit.end
            }
        }
        RangeMatchMode::Contain => hit.start >= range.span.start && hit.end <= range.span.end,
    };
    if matched { Flag::Raised } else { Flag::Lowered }
}

#[inline]
fn scope_matches_hit(
    scope: DirectiveScope,
    hit: DirectHit,
    line_start: Count,
    line_logical: Count,
) -> Flag {
    match scope {
        DirectiveScope::File => Flag::Raised,
        DirectiveScope::Lines { start, end } => {
            if (line_start >= start && line_start <= end)
                || (line_logical >= start && line_logical <= end)
            {
                Flag::Raised
            } else {
                Flag::Lowered
            }
        }
        DirectiveScope::Range(range) => range_contains_hit(range, hit),
    }
}

#[inline]
fn line_of_offset(starts: &[Count], pos: Offset) -> Count {
    let target = usize::try_from(pos.0).unwrap_or(usize::MAX);
    Count(starts.partition_point(|next| next.0 <= target).saturating_sub(1))
}

impl<Owner, T: SyntaxTreeServicePort> EvaluatorReader<'_, Owner, T> {
    fn build_logical_lines<N>(
        &self,
        starts: &[Count],
        governed: &[GovernedHit<N>],
    ) -> Vec<Count> {
        let max_hit_line = governed
            .iter()
            .map(|g| line_of_offset(starts, g.published.hit.start).0)
            .max()
            .unwrap_or(0);
        let mut line_map = vec![Count(0); max_hit_line + 1];
        let mut line = 0_usize;
        while line <= max_hit_line {
            let off = Offset(u32::try_from(starts[line].0).unwrap_or(u32::MAX));
            let end_off = self.tree.logical_line_end(off);
            let end_line = line_of_offset(starts, end_off).0.max(line);
            let fill_hi = end_line.min(max_hit_line);
            for slot in &mut line_map[line..=fill_hi] {
                *slot = Count(end_line);
            }
            line = end_line + 1;
        }
        governed
            .iter()
            .map(|g| {
                let hit_start = g.published.hit.start;
                let hl = line_of_offset(starts, hit_start);
                let direct = line_of_offset(starts, self.tree.logical_line_end(hit_start));
                let mapped = match line_map.get(hl.0) {
                    Some(&m) => m,
                    None => hl,
                };
                Count(hl.0.max(direct.0).max(mapped.0))
            })
            .collect()
    }

    pub(super) fn finalize_hits<F>(
        &self,
        program: &DirectProgram,
        src: SourceBytes<'_>,
        comments: &[RawComment],
        mut out: OutState<T::Node, F>,
    ) -> Result<Vec<DirectHit>, WalkError> {
        if !out.excluded.is_empty() || !out.earliest.is_empty() {
            out.governed.retain(|g| {
                let h = g.published.hit;
                let hk = HitKey { rule: h.rule, id: h.id };
                let sk = EvalSpanKey { start: h.start, end: h.end };
                !out.excluded.contains(&ExcludedKey { hit: hk, span: sk })
                    && out.earliest.get(&hk).is_none_or(|&s| s == sk)
            });
        }
        if !out.audits.is_empty() {
            self.finalize_with_audit(program, src, comments, &mut out)?;
        } else if !out.governed.is_empty() {
            self.finalize_fast(program, src, comments, &mut out)?;
        }
        out.published.retain(|p| {
            let h = p.hit;
            let hk = HitKey {
                rule: h.rule,
                id: h.id,
            };
            let sk = EvalSpanKey {
                start: h.start,
                end: h.end,
            };
            !out.excluded.contains(&ExcludedKey { hit: hk, span: sk })
                && out.earliest.get(&hk).is_none_or(|&s| s == sk)
        });
        out.published
            .sort_unstable_by_key(|p| (p.hit.rule, p.hit.id, p.hit.start, p.hit.end));
        let mut deduped = Vec::with_capacity(out.published.len());
        let mut run_start = 0_usize;
        while run_start < out.published.len() {
            let key = out.published[run_start].hit;
            let mut run_end = run_start + 1;
            while run_end < out.published.len() && out.published[run_end].hit == key {
                run_end += 1;
            }
            for idx in run_start..run_end {
                let anchor = out.published[idx].anchor;
                let duplicate = out.published[run_start..idx]
                    .iter()
                    .any(|prev| same_anchor(prev.anchor, anchor) == Flag::Raised);
                if !duplicate {
                    deduped.push(key);
                }
            }
            run_start = run_end;
        }
        Ok(deduped)
    }

    fn finalize_fast<F>(
        &self,
        program: &DirectProgram,
        src: SourceBytes<'_>,
        comments: &[RawComment],
        out: &mut OutState<T::Node, F>,
    ) -> Result<(), WalkError> {
        if let CommentDirectiveGrammar::Active {
            directive,
            entry,
            groups,
        } = &program.comment_grammar
            && !comments.is_empty()
        {
            let starts = extent::ensure_lines(src, &mut out.line_starts);
            let marks =
                directives_parse::index_directives(directive, entry, *groups, src, starts, comments)?;
            if marks.is_empty() {
                out.published.extend(out.governed.iter().map(|g| g.published));
                return Ok(());
            }
            let has_line_marks = marks.values().any(|m| !m.lines.is_empty());
            let logical_lines = if has_line_marks {
                self.build_logical_lines(starts, &out.governed)
            } else {
                Vec::new()
            };
            for (idx, gov) in out.governed.iter().enumerate() {
                let hit = gov.published.hit;
                let hl = line_of_offset(starts, hit.start);
                let hl_logical = logical_lines.get(idx).copied().unwrap_or(hl);
                let CompiledPolicy::Comments(rules) = &program
                    .clauses
                    .get(gov.clause.0)
                    .ok_or(WalkError::Library)?
                    .policy
                else {
                    out.published.push(gov.published);
                    continue;
                };
                if !iter::once(DirectiveTarget(&[]))
                    .chain(rules.iter().map(|r| DirectiveTarget(r.as_bytes())))
                    .any(|k| {
                        marks.get(&k).is_some_and(|m| {
                            m.lines.contains(&hl)
                                || m.lines.contains(&hl_logical)
                                || m.ranges
                                    .iter()
                                    .any(|&r| range_contains_hit(r, hit) == Flag::Raised)
                        })
                    })
                {
                    out.published.push(gov.published);
                }
            }
        } else {
            out.published.extend(out.governed.iter().map(|g| g.published));
        }
        Ok(())
    }

    fn finalize_with_audit<F>(
        &self,
        program: &DirectProgram,
        src: SourceBytes<'_>,
        comments: &[RawComment],
        out: &mut OutState<T::Node, F>,
    ) -> Result<(), WalkError> {
        let CommentDirectiveGrammar::Active {
            directive,
            entry,
            groups,
        } = &program.comment_grammar
        else {
            out.published.extend(out.governed.iter().map(|g| g.published));
            return Ok(());
        };
        if comments.is_empty() {
            out.published.extend(out.governed.iter().map(|g| g.published));
            return Ok(());
        }
        let starts = extent::ensure_lines(src, &mut out.line_starts);
        let mut parsed =
            directives_parse::parse_directives(directive, entry, *groups, src, starts, comments)?;
        let has_line_dirs = parsed
            .iter()
            .any(|d| matches!(d.scope, DirectiveScope::Lines { .. }));
        let logical_lines = if has_line_dirs && !out.governed.is_empty() {
            self.build_logical_lines(starts, &out.governed)
        } else {
            Vec::new()
        };
        for (idx, gov) in out.governed.iter().enumerate() {
            let hit = gov.published.hit;
            let hl = line_of_offset(starts, hit.start);
            let hl_logical = logical_lines.get(idx).copied().unwrap_or(hl);
            let CompiledPolicy::Comments(rules) = &program
                .clauses
                .get(gov.clause.0)
                .ok_or(WalkError::Library)?
                .policy
            else {
                out.published.push(gov.published);
                continue;
            };
            let mut suppressed = Flag::Lowered;
            for dir in &mut parsed {
                if scope_matches_hit(dir.scope, hit, hl, hl_logical) == Flag::Lowered {
                    continue;
                }
                if dir.blanket == Flag::Raised {
                    dir.blanket_used = Flag::Raised;
                    suppressed = Flag::Raised;
                } else {
                    for code in &mut dir.codes {
                        if rules.iter().any(|r| r.as_bytes() == code.name.0) {
                            code.used = Flag::Raised;
                            suppressed = Flag::Raised;
                        }
                    }
                }
                if suppressed == Flag::Raised {
                    break;
                }
            }
            if suppressed == Flag::Lowered {
                out.published.push(gov.published);
            }
        }
        Self::emit_audit_findings(program, &parsed, out)?;
        Ok(())
    }

    fn emit_audit_findings<N, F>(
        program: &DirectProgram,
        parsed: &[AuditedDirective<'_>],
        out: &mut OutState<N, F>,
    ) -> Result<(), WalkError> {
        for req in &out.audits {
            let CompiledPolicy::AuditComments(self_rules) = &program
                .clauses
                .get(req.clause.0)
                .ok_or(WalkError::Library)?
                .policy
            else {
                continue;
            };
            let file_self_suppressed = parsed.iter().any(|d| {
                d.scope == DirectiveScope::File
                    && (d.blanket == Flag::Raised
                        || d.codes
                            .iter()
                            .any(|c| self_rules.iter().any(|r| r.as_bytes() == c.name.0)))
            });
            if file_self_suppressed {
                continue;
            }
            for dir in parsed {
                let self_suppressed = dir
                    .codes
                    .iter()
                    .any(|c| self_rules.iter().any(|r| r.as_bytes() == c.name.0));
                if self_suppressed {
                    continue;
                }
                let unused = if dir.blanket == Flag::Raised {
                    dir.blanket_used == Flag::Lowered
                } else {
                    dir.codes.iter().any(|c| {
                        c.auditable == Flag::Raised
                            && (c.used == Flag::Lowered || c.duplicate == Flag::Raised)
                    })
                };
                if unused {
                    out.published.push(PublishedHit {
                        hit: DirectHit {
                            rule: req.rule,
                            id: NodeIdentity {
                                start: dir.span.start,
                                end: dir.span.end,
                                kind: KindBits(0),
                            },
                            start: dir.span.start,
                            end: dir.span.end,
                        },
                        anchor: DirectBoundNode::Leaf,
                    });
                }
            }
        }
        Ok(())
    }
}
