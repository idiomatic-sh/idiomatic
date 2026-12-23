//! Sweep directive intervals and diagnostics in ascending source order.
use super::interface::DirectivesServicePort;
use crate::pack_compile::constants as words;
use crate::pack_compile::schema::{
    BoundCandidate, CommentGrammar, CommentSyntax, PublicationPolicy,
};
use crate::shared_flow::schema::DirectiveBatch;
use instrumentation::Instruments;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::RawComment;
use std::ops::Range;

/// A measured directive sweep.
pub(super) struct DirectivesService<I> {
    /// Caller measurements.
    instruments: I,
}
impl<I: Instruments> DirectivesService<I> {
    /// Bind the recorder.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}
impl<I: Instruments> DirectivesServicePort for DirectivesService<I> {
    fn apply(&self, batch: DirectiveBatch<'_>) -> Result<(), WalkError> {
        let _span = self.instruments.span(module_path!().into());
        let DirectiveBatch {
            program,
            source,
            starts,
            comments,
            rows,
            published,
        } = batch;
        let CommentSyntax::Parse(grammar) = &program.comments else {
            return Err(WalkError::Library);
        };

        let mut index = directives(grammar, comments, source, starts)?;
        source_order(rows)?;
        let mut line = 0;
        for &(candidate, arm) in rows.iter() {
            advance(starts, &mut line, candidate.start)?;
            let PublicationPolicy::Comments(name) = &program
                .flows
                .get(arm)
                .ok_or(WalkError::Library)?
                .suppression
            else {
                return Err(WalkError::Library);
            };
            if ![&[][..], name.as_bytes()].into_iter().any(|key| {
                index.get_mut(key).is_some_and(|marks| {
                    suppressed(marks, line, candidate) == DirectiveEffect::Suppress
                })
            }) {
                published.push(candidate);
            }
        }
        Ok(())
    }
}
/// Original source.
type SourceBytes = [u8];
/// Offset in the original input.
type Coordinate = u32;
/// Index in the line table.
type SourceIndex = usize;
/// A directive covers the finding.
#[derive(PartialEq, Eq)]
enum DirectiveEffect {
    /// Candidate must be omitted.
    Suppress,
    /// Candidate remains visible.
    Publish,
}
/// Independent line marks and non-overlapping disabled ranges for a single name.
#[derive(Default)]
struct Directives {
    /// Marked lines in the shared newline index.
    lines: FxHashSet<SourceIndex>,
    /// Open ranges extend to the end of the file.
    ranges: Vec<Range<Coordinate>>,
    /// First range not yet passed by the publication sweep.
    cursor: SourceIndex,
}

/// Advance over exhausted intervals exactly once, including for nested candidates.
fn suppressed(
    marks: &mut Directives,
    line: SourceIndex,
    candidate: BoundCandidate,
) -> DirectiveEffect {
    if marks.lines.contains(&line) {
        return DirectiveEffect::Suppress;
    }
    while let Some(range) = marks.ranges.get(marks.cursor) {
        if candidate.start < range.end {
            return if candidate.end > range.start {
                DirectiveEffect::Suppress
            } else {
                DirectiveEffect::Publish
            };
        }
        marks.cursor += 1;
    }
    DirectiveEffect::Publish
}

/// Each offset is visited in ascending order, with separate cursors for comments and findings.
fn advance(
    starts: &[SourceIndex],
    line: &mut SourceIndex,
    offset: Coordinate,
) -> Result<(), WalkError> {
    let pos = usize::try_from(offset).map_err(|_error| WalkError::Library)?;
    while starts.get(*line + 1).is_some_and(|start| *start <= pos) {
        *line += 1;
    }
    Ok(())
}

/// Read the grammar once per parsed comment. The empty name represents blanket scope.
fn directives<'a>(
    grammar: &CommentGrammar,
    comments: &[RawComment],
    source: &'a SourceBytes,
    starts: &[SourceIndex],
) -> Result<FxHashMap<&'a SourceBytes, Directives>, WalkError> {
    let mut index = FxHashMap::default();
    let mut line = 0;
    let mut previous = 0;
    for comment in comments {
        let start = u32::from(comment.span.start);
        let end = u32::from(comment.span.end);
        if start < previous
            || comment.body.start < comment.span.start
            || comment.body.end > comment.span.end
            || segment(source, start, end).is_err()
        {
            return Err(WalkError::Library);
        }
        previous = end;
        let body = segment(source, comment.body.start.into(), comment.body.end.into())?;
        let Some(action) = grammar.directive.captures(body) else {
            continue;
        };
        advance(starts, &mut line, start)?;
        let first = line;
        advance(starts, &mut line, end)?;
        let mut record = |name: &'a SourceBytes| {
            let marks: &mut Directives = index.entry(name).or_default();
            if action.name(words::SAME).is_some() {
                let _leading = marks.lines.insert(first);
                let _trailing = marks.lines.insert(line);
            } else if action.name(words::NEXT).is_some() {
                let _new = marks.lines.insert(line + 1);
            } else if action.name(words::DISABLE).is_some() {
                if marks
                    .ranges
                    .last()
                    .is_none_or(|range| range.end != u32::MAX)
                {
                    marks.ranges.push(end..u32::MAX);
                }
            } else if action.name(words::ENABLE).is_some() {
                if let Some(range) = marks.ranges.last_mut()
                    && range.end == u32::MAX
                {
                    range.end = start;
                }
            } else {
                return Err(WalkError::Library);
            }
            Ok(())
        };
        if let Some(list) = action.name(words::LIST)
            && !list.as_bytes().trim_ascii().is_empty()
        {
            for item in grammar.entry.captures_iter(list.as_bytes()) {
                let name = item.name(words::NAME).ok_or(WalkError::Library)?.as_bytes();
                if !name.is_empty() {
                    record(name)?;
                }
            }
        } else {
            record(&[])?;
        }
    }
    Ok(index)
}

/// Candidate plus the exact emitting arm (alternatives can have distinct policies).
type Governed = (BoundCandidate, usize);

/// Stable least-significant-byte radix order for fixed-width source offsets.
fn source_order(rows: &mut Vec<Governed>) -> Result<(), WalkError> {
    if rows.is_sorted_by_key(|row| row.0.start) {
        return Ok(());
    }
    let mut buckets: [Vec<Governed>; 256] = std::array::from_fn(|_| Vec::new());
    for shift in [0_u32, 8, 16, 24] {
        for row in rows.drain(..) {
            let digit = (row.0.start >> shift) & 255_u32;
            buckets
                .get_mut(usize::try_from(digit).map_err(|_error| WalkError::Library)?)
                .ok_or(WalkError::Library)?
                .push(row);
        }
        for bucket in &mut buckets {
            rows.append(bucket);
        }
    }
    Ok(())
}

/// Match a contiguous byte range in original coordinates.
fn segment(
    source: &SourceBytes,
    start: Coordinate,
    end: Coordinate,
) -> Result<&SourceBytes, WalkError> {
    let (Ok(lo), Ok(hi)) = (usize::try_from(start), usize::try_from(end)) else {
        return Err(WalkError::Library);
    };
    source.get(lo..hi).ok_or(WalkError::Library)
}
