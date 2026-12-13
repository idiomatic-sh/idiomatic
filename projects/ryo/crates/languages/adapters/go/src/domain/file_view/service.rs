//! Implementation of `FileView`.

use super::interface::{FileView, OpenFile};
use super::types::{FileViews, GoFile, GoFillScratch, WalkWords, WalkedTree};
use super::types::{LocationWriter, SourceCoordinate};
use crate::domain::language::types::GoFileKind;
use ryo_language::{
    ByteSlice, Cells as _, CellsService, Dictionary, Integer, Offset, Position, SourceLocationRow,
    TreeRead as _,
};
use std::cell::RefCell;

/// Stateless service implementing `FileView`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct FileViewService;

impl FileView for FileViewService {
    type Locations<'i, I: ryo_language::Instruments + 'i> = LocationWriter<'i, I>;
    fn locations<'i, I>(&self, instruments: &'i I) -> Self::Locations<'i, I>
    where
        I: ryo_language::Instruments,
    {
        LocationWriter { instruments }
    }

    type Opener<I: ryo_language::Instruments> = FileViews<I>;

    fn opener<I>(&self, instruments: I) -> Self::Opener<I>
    where
        I: ryo_language::Instruments,
    {
        FileViews { instruments }
    }

    fn words<'w, K>(
        &self,
        dictionary: &'w mut Dictionary<K>,
        scratch: &'w mut GoFillScratch,
    ) -> WalkWords<'w, K>
    where
        K: ryo_language::Instruments,
    {
        WalkWords {
            dictionary: RefCell::new(dictionary),
            dotted: RefCell::new(&mut scratch.dotted),
        }
    }
}

impl<I: ryo_language::Instruments> OpenFile<I> for FileViews<I> {
    fn open<'f>(
        &self,
        writer: &'f mut ryo_language::FileTreeWriter<'_, I>,
        request: &ryo_language::WalkRequest<'f>,
        scratch: &'f mut GoFillScratch,
        file_kind: GoFileKind,
    ) -> GoFile<'f, I> {
        let start = self.instruments.enter(ryo_language::PointName::from(
            crate::types::GoPoint::WalkFinished,
        ));
        let finished_tree = ryo_language::finished(writer);
        let view = GoFile {
            tree: WalkedTree {
                table: finished_tree,
                source: request.source,
                file: request.file,
            },
            file_kind,
            scratch,
        };
        self.instruments.leave(start, &[]);
        view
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
            starts.push(Offset::from(u32::try_from(next).unwrap_or(u32::MAX)));
        }
    }
}

/// The line, from one, and the column, in bytes from the start of the line, of an offset of the file.
fn place(starts: &[Offset], offset: Offset) -> SourceCoordinate {
    let line = starts.partition_point(|start| *start <= offset).max(1);
    let start = starts.get(line - 1).copied().unwrap_or(Offset::from(0_u32));
    SourceCoordinate {
        line: Integer::from(i64::try_from(line).unwrap_or(i64::MAX)),
        column: Integer::from(i64::from(
            u32::from(offset).saturating_sub(u32::from(start)),
        )),
    }
}

impl<I: ryo_language::Instruments> super::interface::Locations for LocationWriter<'_, I> {
    fn source_location_rows(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        starts: &mut Vec<Offset>,
        rows: &mut impl ryo_language::Rows<SourceLocationRow>,
    ) {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(LocationWriter.source_location_rows)
            )));
        fill_line_starts(tree.source, starts);
        let count = u32::try_from(usize::from(tree.table.element_count())).unwrap_or(u32::MAX);
        for id in (0..count).map(Position::from) {
            let boundaries = tree.table.span_of(id);
            let span = ryo_language::ByteSpan {
                start: boundaries.start,
                end: boundaries.end,
            };
            let start_place = place(starts, span.start);
            let end_place = place(starts, span.end);
            rows.write(SourceLocationRow {
                id: CellsService.node_id(tree.file, id),
                file: tree.file,
                span,
                start_line: start_place.line,
                end_line: end_place.line,
                start_byte: Integer::from(i64::from(u32::from(span.start))),
                end_byte: Integer::from(i64::from(u32::from(span.end))),
                start_column: start_place.column,
                end_column: end_place.column,
            });
        }
        self.instruments.leave(start, &[]);
    }
}
