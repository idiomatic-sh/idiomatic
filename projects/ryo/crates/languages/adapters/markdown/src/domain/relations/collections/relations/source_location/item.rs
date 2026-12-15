//! The `source_location` relation of the language: where every element of a walked file is, by its lines, its columns and its bytes.

use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::MarkdownFile;
use ryo_language::{ByteSlice, Integer, Offset, Position, SourceLocation, SourceLocationRow};
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};

/// Fills the `source_location` rows of one Markdown file from its file tree.
pub(super) struct SourceLocationItem<I, V> {
    /// Measuring kit bound once for this worker.
    instruments: I,
    /// Worker-bound view operations.
    view: V,
}

impl<I, V> SourceLocationItem<I, V> {
    /// Bind the measuring kit selected by the provider.
    pub(super) const fn new(instruments: I, view: V) -> Self {
        Self { instruments, view }
    }
}

/// One-based line and zero-based byte column resolved from line-start offsets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct LineColumn {
    /// One-based line number.
    line: Integer,
    /// Byte column from the start of the line.
    column: Integer,
}

/// Populates `starts` with where each line of `text` begins: the first at zero, every other after
/// a line feed or a lone carriage return, reusing `starts`'s allocation across files.
fn fill_line_starts(text: ByteSlice<'_>, starts: &mut Vec<Offset>) {
    let bytes: &[u8] = text.into();
    starts.clear();
    starts.push(Offset::from(0_u32));
    starts.extend(bytes.iter().enumerate().filter_map(|(at, &byte)| {
        let next = at + 1;
        let newline = byte == b'\n' || (byte == b'\r' && bytes.get(next) != Some(&b'\n'));
        newline.then(|| Offset::from(u32::try_from(next).unwrap_or(u32::MAX)))
    }));
}

/// The line, from one, and the column, in bytes from the start of the line, of an offset of the file.
fn place(starts: &[Offset], offset: Offset) -> LineColumn {
    let line = starts.partition_point(|start| *start <= offset).max(1);
    let start = starts
        .get(line - 1)
        .copied()
        .unwrap_or_else(|| Offset::from(0_u32));
    LineColumn {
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
    type File<'a> = MarkdownFile<'a>;

    ryo_language::fills! {
        method SourceLocationItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            _words: &mut Dictionary,
            rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
        ) {
            let syntax = file.syntax;
            fill_line_starts(syntax.text, file.line_starts);
            let count = u32::try_from(usize::from(ryo_language::FileSummary::from(syntax.table).elements)).unwrap_or(u32::MAX);
            for id in (0..count).map(Position::from) {
                let span = self.view.span_at(&syntax, id);
                let start = place(file.line_starts, span.start);
                let end = place(file.line_starts, span.end);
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
