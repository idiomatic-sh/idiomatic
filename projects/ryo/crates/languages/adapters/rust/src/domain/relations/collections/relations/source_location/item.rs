//! The filler of `source-location`: where every element of a walked file is, by its lines, its columns and its bytes. A line ends at
//! `\n`, at `\r` and at `\r\n`; a column is the bytes from the start of its line; a line is numbered from one.
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::{FileParts, VisitScope};
use crate::domain::model::interface::ModelServicePort;
use ryo_language::ByteSpan;
use ryo_language::CellsServicePort as Cells;
use ryo_language::SignedCellCount;

use ryo_language::author::concepts::element_reads::interface::ElementReadsServicePort as ElementReads;

use ryo_language::Integer;
use ryo_language::Offset;

use ryo_language::SourceLocation;
use ryo_language::SourceLocationRow;

/// Fills the `source-location` rows of one Rust file from its elements.
pub(super) struct SourceLocationItem<I, V, L, E, C> {
    /// Recorder selected by the worker.
    instruments: I,
    /// Traversal and dictionary access for this file.
    view: V,
    /// Lazy line index.
    lines: L,
    /// Read syntax elements.
    elements: E,
    /// Encode node identifiers.
    cells: C,
}

impl<I, V, L, E, C> SourceLocationItem<I, V, L, E, C> {
    /// Bind the direct inputs for this reader at worker construction.
    pub(super) const fn new(instruments: I, view: V, lines: L, elements: E, cells: C) -> Self {
        Self {
            instruments,
            view,
            lines,
            elements,
            cells,
        }
    }
}

/// One-based line and zero-based byte column for a single offset in a file.
#[derive(Clone, Copy, Debug)]
struct LineColumn {
    /// One-based line number.
    line: Integer,
    /// Zero-based byte offset from the start of `line`.
    column: Integer,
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
        line: Integer::from(SignedCellCount::from_index(through).0),
        column: Integer::from(i64::from(
            u32::from(offset).saturating_sub(u32::from(start)),
        )),
    }
}

ryo_language::fills! {
    SourceLocationItem<I, V: FileViewServicePort, L: ModelServicePort, E: ElementReads, C: Cells> => SourceLocation,
    file<'f>(FileParts<'f>) |file, _words, rows, _kit, owner| {
        let FileParts {
            tree: owned, model, ..
        } = FileParts::from(file);
        let tree = &owned;
        let source_bytes: &[u8] = tree.source.into();
        let starts = owner.lines.line_starts(tree.source, model);
        for position in owner.view.visited(tree.elements, VisitScope::WithExpansions) {
            let start = owner.elements.start_at(tree.elements, position);
            let end = owner.elements.end_at(tree.elements, position);
            let span = ByteSpan { start, end };
            if span.start > span.end
                || usize::try_from(u32::from(span.end)).unwrap_or(usize::MAX)
                    > source_bytes.len()
            {
                continue;
            }
            let begin = place(starts, span.start);
            let finish = place(starts, span.end);
            rows.write(SourceLocationRow {
                id: owner.cells.node_id(tree.file, position),
                file: tree.file,
                span,
                start_line: begin.line,
                end_line: finish.line,
                start_byte: Integer::from(i64::from(u32::from(span.start))),
                end_byte: Integer::from(i64::from(u32::from(span.end))),
                start_column: begin.column,
                end_column: finish.column,
            });
        }

    }
}
