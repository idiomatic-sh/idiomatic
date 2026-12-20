//! Implementation of `FileViewServicePort`.

use super::interface::FileViewServicePort;
use super::types::{GoFile, GoFillScratch, LineStarts, SourceCoordinate, WalkWords, WalkedTree};
use crate::domain::language::types::GoFileKind;
use ryo_language::ByteSpan;
use ryo_language::Dictionary;
use ryo_language::Element;
use ryo_language::FileId;
use ryo_language::FileSummary;
use ryo_language::Instruments;
use ryo_language::Integer;
use ryo_language::NodeId;
use ryo_language::Offset;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::SignedCellCount;
use ryo_language::SourceLocationRow;
use ryo_language::TableOrdinal;
use ryo_language::author::types::ByteSlice;
use std::cell::RefCell;
/// Access to a completed tree and its location stream.
#[derive(Clone, Debug)]
pub(super) struct FileViewService<I, C> {
    /// Worker measurement handle.
    instruments: I,
    /// Encode positions using the worker's node vocabulary.
    node_id: C,
}

impl<I: Instruments, C: Fn(FileId, Position) -> NodeId> FileViewService<I, C> {
    /// Retain the dependencies chosen at construction.
    pub(super) const fn new(instruments: I, node_id: C) -> Self {
        Self {
            instruments,
            node_id,
        }
    }
}

impl<I: Instruments, C: Fn(FileId, Position) -> NodeId> FileViewServicePort<I>
    for FileViewService<I, C>
{
    fn source_location_rows<'a>(
        &'a self,
        tree: &'a WalkedTree<'_>,
        starts: &'a mut LineStarts,
    ) -> impl Iterator<Item = SourceLocationRow> + 'a {
        // Keep the published replay point and include delivery of the last row.
        let measurement = self.instruments.span(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(LocationWriter.source_location_rows)
        )));
        fill_line_starts(tree.source, starts);
        let count = TableOrdinal::from_index(usize::from(FileSummary::from(tree.table).elements)).0;
        (0..count).map(Position::from).map(move |id| {
            let _span = &measurement;
            let boundaries = Element::from((tree.table, id)).span;
            let span = ByteSpan {
                start: boundaries.start,
                end: boundaries.end,
            };
            let start_place = place(starts, span.start);
            let end_place = place(starts, span.end);
            SourceLocationRow {
                id: (self.node_id)(tree.file, id),
                file: tree.file,
                span,
                start_line: start_place.line,
                end_line: end_place.line,
                start_byte: Integer::from(i64::from(u32::from(span.start))),
                end_byte: Integer::from(i64::from(u32::from(span.end))),
                start_column: start_place.column,
                end_column: end_place.column,
            }
        })
    }
}

/// Fills `starts` with where each line of the file starts: the first at zero, every other after a line feed or a lone carriage return.
fn fill_line_starts(text: ByteSlice<'_>, starts: &mut Vec<Offset>) {
    let raw: &[u8] = text.into();
    starts.clear();
    starts.push(Offset::from(0_u32));
    for (at, &byte) in raw.iter().enumerate() {
        let next = at + 1;
        let newline = byte == b'\n' || (byte == b'\r' && raw.get(next) != Some(&b'\n'));
        if newline {
            starts.push(Offset::from(TableOrdinal::from_index(next).0));
        }
    }
}

/// The line, from one, and the column, in bytes from the start of the line, of an offset of the file.
fn place(starts: &[Offset], offset: Offset) -> SourceCoordinate {
    let line = starts.partition_point(|start| *start <= offset).max(1);
    let start = starts.get(line - 1).copied().unwrap_or(Offset::from(0_u32));
    SourceCoordinate {
        line: Integer::from(SignedCellCount::from_index(line).0),
        column: Integer::from(i64::from(
            u32::from(offset).saturating_sub(u32::from(start)),
        )),
    }
}

impl<'f> From<(WalkedTree<'f>, &'f mut GoFillScratch, GoFileKind)> for GoFile<'f> {
    fn from(
        (tree, scratch, file_kind): (WalkedTree<'f>, &'f mut GoFillScratch, GoFileKind),
    ) -> Self {
        Self {
            tree,
            file_kind,
            scratch,
        }
    }
}

impl<'w> From<(&'w mut Dictionary, &'w mut GoFillScratch)> for WalkWords<'w> {
    fn from((dictionary, scratch): (&'w mut Dictionary, &'w mut GoFillScratch)) -> Self {
        Self {
            dictionary: RefCell::new(dictionary),
            dotted: RefCell::new(&mut scratch.dotted),
        }
    }
}
