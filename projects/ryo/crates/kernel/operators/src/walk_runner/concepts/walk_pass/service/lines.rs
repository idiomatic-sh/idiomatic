//! Source line tokenization and O(L log S) AST spatial containment filtering for `line` roots.

use super::super::types::{SpatialMask, SpatialSpan};
use crate::direct_match::schema::{ClauseId, DirectProgram, SourceBytes};
use ryo_language::walk::concepts::syntax_tree::schema::{
    KindMask, SyntaxToken, TokenSignificance,
};
use ryo_language::{ByteSpan, Count, FieldCode, Flag, KindBits, Offset};
use ryo_plan::pattern_plan::types::LineSpatialFilter;

pub(super) fn collect_line_tokens(source: SourceBytes<'_>) -> Vec<SyntaxToken> {
    let mut out = Vec::new();
    let bytes = source.0;
    let push_line = |out: &mut Vec<SyntaxToken>, lo: Count, hi: Count| {
        out.push(SyntaxToken {
            kind: KindBits(0),
            field: FieldCode(0),
            significance: TokenSignificance::Significant,
            span: ByteSpan {
                start: Offset(u32::try_from(lo.0).unwrap_or(u32::MAX)),
                end: Offset(u32::try_from(hi.0).unwrap_or(u32::MAX)),
            },
        });
    };
    let (mut line_start, mut i) = (0_usize, 0_usize);
    for pos in memchr::memchr2_iter(b'\n', b'\r', bytes) {
        if pos < i {
            continue;
        }
        push_line(&mut out, Count(line_start), Count(pos));
        i = if bytes[pos] == b'\r' && bytes.get(pos + 1) == Some(&b'\n') {
            pos + 2
        } else {
            pos + 1
        };
        line_start = i;
    }
    if line_start < bytes.len() || out.is_empty() {
        push_line(&mut out, Count(line_start), Count(bytes.len()));
    }
    out
}

pub(super) fn build_spatial_mask(
    program: &DirectProgram,
    active_lines: &[ClauseId],
) -> SpatialMask {
    let mut mask = KindMask::default();
    let mut active = Flag::Lowered;
    for &cid in active_lines {
        match &program.clauses[cid.0].line_spatial {
            LineSpatialFilter::Any => {}
            LineSpatialFilter::Outside(ks) | LineSpatialFilter::Inside(ks) => {
                for &k in ks {
                    mask.extend([k]);
                    active = Flag::Raised;
                }
            }
        }
    }
    SpatialMask { mask, active }
}

pub(super) fn merge_matching_spans(
    collected: &[SpatialSpan],
    kinds: &[KindBits],
) -> Vec<ByteSpan> {
    let mut spans: Vec<ByteSpan> = collected
        .iter()
        .filter(|entry| kinds.contains(&entry.kind))
        .map(|entry| entry.span)
        .collect();
    if spans.is_empty() {
        return spans;
    }
    spans.sort_unstable_by_key(|s| (s.start, s.end));
    let mut merged: Vec<ByteSpan> = Vec::with_capacity(spans.len());
    for sp in spans {
        if let Some(last) = merged.last_mut()
            && sp.start <= last.end
        {
            if sp.end > last.end {
                last.end = sp.end;
            }
        } else {
            merged.push(sp);
        }
    }
    merged
}

#[inline]
pub(super) fn line_passes_spatial(
    line: ByteSpan,
    merged: &[ByteSpan],
    filter: &LineSpatialFilter,
) -> Flag {
    let idx = merged.partition_point(|s| s.end <= line.start);
    let candidate = merged.get(idx).copied();
    let keep = match filter {
        LineSpatialFilter::Any => true,
        LineSpatialFilter::Outside(_) => match candidate {
            None => true,
            Some(span) => {
                if line.start == line.end {
                    !(span.start <= line.start && line.start < span.end)
                } else {
                    !(span.start < line.end && line.start < span.end)
                }
            }
        },
        LineSpatialFilter::Inside(_) => match candidate {
            None => false,
            Some(span) => {
                if line.start == line.end {
                    span.start <= line.start && line.start < span.end
                } else {
                    span.start <= line.start && line.end <= span.end
                }
            }
        },
    };
    if keep { Flag::Raised } else { Flag::Lowered }
}
