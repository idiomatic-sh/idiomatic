//! The `source_location` relation of the language: where every element of a walked file is, by
//! its lines, its columns and its bytes.

use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::JsonFile;
use ryo_language::{ByteSlice, Integer, Offset, Position, SourceLocation};
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};

/// Fills the `source_location` rows of one JSON file from its finished tree.
pub(super) struct SourceLocationItem<I, V> {
    /// Measuring kit bound once for this worker.
    instruments: I,
    /// Syntax operations.
    view: V,
}

impl<I, V> SourceLocationItem<I, V> {
    /// Bind the collaborators selected by the provider.
    pub(super) const fn new(instruments: I, view: V) -> Self {
        Self { instruments, view }
    }
}

/// One-based line and zero-based byte column for a single offset in a file.
#[derive(Clone, Copy, Debug)]
struct LinePlace {
    /// One-based line number.
    line: Integer,
    /// Zero-based byte offset from the start of `line`.
    column: Integer,
}

/// Populates `starts` with the byte offset where each line begins, reusing heap capacity.
fn fill_line_starts(text: ByteSlice<'_>, starts: &mut Vec<Offset>) {
    let raw: &[u8] = text.into();
    starts.clear();
    starts.push(Offset::from(0_u32));
    for (at, &byte) in raw.iter().enumerate() {
        let next = at + 1;
        let newline = byte == b'\n' || (byte == b'\r' && raw.get(next) != Some(&b'\n'));
        if newline {
            starts.push(Offset::from(u32::try_from(next).unwrap_or(u32::MAX)));
        }
    }
}

/// The line, from one, and the column, in bytes from the start of the line, of an offset.
fn place(starts: &[Offset], offset: Offset) -> LinePlace {
    let line = starts.partition_point(|start| *start <= offset).max(1);
    let start = starts
        .get(line.saturating_sub(1))
        .copied()
        .unwrap_or_else(|| Offset::from(0_u32));
    LinePlace {
        line: Integer::from(i64::try_from(line).unwrap_or(i64::MAX)),
        column: Integer::from(i64::from(
            u32::from(offset).saturating_sub(u32::from(start)),
        )),
    }
}

impl<I, V> FillItem for SourceLocationItem<I, V>
where
    I: Instruments,
    V: FileViewServicePort<Instruments = I>,
{
    type Instruments = I;
    type Relation = SourceLocation;
    type File<'a> = JsonFile<'a>;

    ryo_language::fills! {
        method SourceLocationItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            _words: &mut Dictionary,
            rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
        ) {
            /// One row of the relation.
            type Row = <SourceLocation as RelationsItem>::Row;
            let syntax = file.syntax;
            if file.model.line_starts.is_empty() {
                fill_line_starts(syntax.text, &mut file.model.line_starts);
            }
            let starts = &file.model.line_starts;
            let count = u32::try_from(usize::from(ryo_language::FileSummary::from(syntax.table).elements)).unwrap_or(u32::MAX);
            for raw in 0..count {
                let id = Position::from(raw);
                let span = self.view.span_at(&syntax, id);
                let begin = place(starts, span.start);
                let finish = place(starts, span.end);
                rows.write(Row {
                    id: self.view.node_cell(&syntax, id),
                    file: syntax.file,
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
}
