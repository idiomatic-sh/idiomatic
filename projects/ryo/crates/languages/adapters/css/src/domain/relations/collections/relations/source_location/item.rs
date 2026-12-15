//! The `source_location` relation of the language: where every element of a walked file is, by its lines, its columns and its bytes.

use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::CssFile;
use ryo_language::{ByteSlice, Integer, Offset, Position, SourceLocation, SourceLocationRow};
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};

/// Fills the `source_location` rows of one CSS file from its file tree using a reused line-starts buffer.
pub(super) struct SourceLocationItem<I, R> {
    /// Measuring kit bound once for this worker.
    instruments: I,
    /// Reader selected when the worker was built.
    view: R,
}

impl<I, R> SourceLocationItem<I, R> {
    /// Bind the measuring kit selected by the provider.
    pub(super) const fn new(instruments: I, view: R) -> Self {
        Self { instruments, view }
    }
}

/// One-based line and zero-based byte column of a source offset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct LineColumn {
    /// One-based line number.
    line: Integer,
    /// Zero-based byte column within `line`.
    column: Integer,
}

/// Populates `starts` with the byte offset of each line start: zero first, then after each `\n` or lone `\r`.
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

/// Returns the one-based line and zero-based byte column of `offset` using `starts`.
fn place(starts: &[Offset], offset: Offset) -> LineColumn {
    let line = starts.partition_point(|start| *start <= offset).max(1);
    let start = starts.get(line - 1).copied().unwrap_or(Offset::from(0_u32));
    LineColumn {
        line: Integer::from(i64::try_from(line).unwrap_or(i64::MAX)),
        column: Integer::from(i64::from(
            u32::from(offset).saturating_sub(u32::from(start)),
        )),
    }
}

impl<I, R> FillItem for SourceLocationItem<I, R>
where
    I: Instruments,
    R: FileViewServicePort<Instruments = I>,
{
    type Instruments = I;
    type Relation = SourceLocation;
    type File<'a> = CssFile<'a>;

    ryo_language::fills! {
        method SourceLocationItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            _words: &mut Dictionary,
            rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
        ) {
            let syntax = file.syntax;
            fill_line_starts(syntax.text, file.line_starts);
            let starts = file.line_starts.as_slice();
            let count = u32::try_from(usize::from(ryo_language::FileSummary::from(syntax.table).elements)).unwrap_or(u32::MAX);
            for id in (0_u32..count).map(Position::from) {
                let span = self.view.span_at(&syntax, id);
                let start = place(starts, span.start);
                let end = place(starts, span.end);
                rows.write(SourceLocationRow {
                    id: self.view.node_cell(&syntax, id),
                    file: syntax.file,
                    span,
                    start_line: start.line,
                    end_line: end.line,
                    start_byte: Integer::from(i64::from(u32::from(span.start))),
                    end_byte: Integer::from(i64::from(u32::from(span.end))),
                    start_column: start.column,
                    end_column: end.column,
                });
            }
        }
    }
}
