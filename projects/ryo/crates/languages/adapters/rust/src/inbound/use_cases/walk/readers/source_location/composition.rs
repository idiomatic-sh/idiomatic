//! The filler of `source-location`: where every element of a walked file is, by its lines, its
//! columns and its bytes. A line ends at `\n`, at `\r` and at `\r\n`; a column is the bytes from
//! the start of its line; a line is numbered from one.

use crate::domain::model::interface::Model as _;
use crate::domain::model::service::ModelService;
use ryo_language::{
    ByteSlice, Cells as _, CellsService, FileId, FileTree, Integer, Offset, Position,
    RelationsItem, Rows, SourceLocation, TreeRead as _,
};

/// One-based line and zero-based byte column for a single offset in a file.
#[derive(Clone, Copy, Debug)]
struct LineColumn {
    /// One-based line number.
    line: Integer,
    /// Zero-based byte offset from the start of `line`.
    column: Integer,
}

/// Borrowed inputs required to emit `source-location` rows directly from a `FileTree`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SourceLocationInput<'a> {
    /// Finished file tree.
    pub(crate) tree: &'a FileTree,
    /// Raw file source bytes.
    pub(crate) source: ByteSlice<'a>,
    /// File identifier for emitted rows.
    pub(crate) file: FileId,
}

/// Fills `starts` with the byte offset where each line of `source` begins, reusing its capacity.
fn fill_line_starts(source: ByteSlice<'_>, starts: &mut Vec<Offset>) {
    starts.clear();
    let bytes: &[u8] = source.into();
    starts.push(Offset::from(0_u32));
    let mut at = 0_usize;
    while let Some(byte) = bytes.get(at) {
        let newline = matches!(*byte, b'\r' | b'\n');
        if *byte == b'\r' && bytes.get(at + 1) == Some(&b'\n') {
            at += 1;
        }
        at += 1;
        if newline {
            starts.push(Offset::from(u32::try_from(at).unwrap_or(u32::MAX)));
        }
    }
}

/// The line, from one, and the column of the offset.
fn place(starts: &[Offset], offset: Offset) -> LineColumn {
    let through = starts.partition_point(|start| *start <= offset);
    let start = through
        .checked_sub(1)
        .and_then(|line| starts.get(line))
        .copied()
        .unwrap_or_else(|| Offset::from(0_u32));
    LineColumn {
        line: Integer::from(i64::try_from(through).unwrap_or(i64::MAX)),
        column: Integer::from(i64::from(
            u32::from(offset).saturating_sub(u32::from(start)),
        )),
    }
}

/// Fills `source-location` rows directly from `input.tree` without hydrating `Elements`,
/// releasing oversized `line_starts` scratch immediately after the fill.
pub(crate) fn fill_source_location(
    input: SourceLocationInput<'_>,
    line_starts: &mut Vec<Offset>,
    rows: &mut impl Rows<<SourceLocation as RelationsItem>::Row>,
) {
    /// One row of the relation.
    type Row = <SourceLocation as RelationsItem>::Row;
    let source_bytes: &[u8] = input.source.into();
    if line_starts.is_empty() {
        fill_line_starts(input.source, line_starts);
    }
    let total = u32::try_from(usize::from(input.tree.element_count())).unwrap_or(u32::MAX);
    for raw in 0_u32..total {
        let position = Position::from(raw);
        let span = input.tree.span_of(position);
        if span.start > span.end
            || usize::try_from(u32::from(span.end)).unwrap_or(usize::MAX) > source_bytes.len()
        {
            continue;
        }
        let begin = place(line_starts, span.start);
        let finish = place(line_starts, span.end);
        rows.write(Row {
            id: CellsService.node_id(input.file, position),
            file: input.file,
            span,
            start_line: begin.line,
            end_line: finish.line,
            start_byte: Integer::from(i64::from(u32::from(span.start))),
            end_byte: Integer::from(i64::from(u32::from(span.end))),
            start_column: begin.column,
            end_column: finish.column,
        });
    }
    ModelService.release_line_starts(line_starts);
}
