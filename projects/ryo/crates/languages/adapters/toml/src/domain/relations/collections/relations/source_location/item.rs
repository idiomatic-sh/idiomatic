//! The `source_location` relation of the language: where every element of a walked file is, by its lines, its columns and its bytes.

use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::TomlFile;
use ryo_language::{ByteSlice, Integer, Offset, Position, SourceLocation, SourceLocationRow};
use ryo_language::{Dictionary, FillItem, Instruments, RelationsItem, Rows};

/// Fills the `source_location` rows of one TOML file from its file tree.
pub(super) struct SourceLocationItem<I, V> {
    /// Measuring kit bound once for this worker.
    instruments: I,
    /// Selected by the provider.
    view: V,
}

impl<I, V> SourceLocationItem<I, V> {
    /// Bind the collaborators selected by the provider.
    pub(super) const fn new(instruments: I, view: V) -> Self {
        Self { instruments, view }
    }
}

/// One-based line and zero-based byte column within a TOML source file.
#[derive(Clone, Copy, Debug)]
struct LinePlace {
    /// One-based line number.
    line: Integer,
    /// Zero-based byte column from the start of the line.
    column: Integer,
}

/// Refills `starts` with where each line of `text` starts: the first at zero, every other after a line feed or a lone carriage return.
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

/// The line, from one, and the column, in bytes from the start of the line, of an offset of the file.
fn place(starts: &[Offset], offset: Offset) -> LinePlace {
    let line = starts.partition_point(|start| *start <= offset).max(1);
    let start = starts
        .get(line - 1)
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
    type File<'a> = TomlFile<'a>;

    ryo_language::fills! {
        method SourceLocationItem, self, kit = &self.instruments;
        fn fill(
            file: &mut Self::File<'_>,
            _words: &mut Dictionary,
            rows: &mut impl Rows<<Self::Relation as RelationsItem>::Row>,
        ) {
            let syntax = file.syntax;
            fill_line_starts(syntax.text, file.line_starts);
            let starts: &[Offset] = file.line_starts;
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
