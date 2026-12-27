//! Cache line starts while a caller visits offsets in a single file.

use super::constants::{LINE_STARTS_NAME, NEXT_FILE_NAME, SOFT_CAP_LINE_OFFSETS};
use super::interface::LocateServicePort;
use super::types::{Line, LineColumn, LineIndex, Place, PlaceBytes, TreePoint};
use instrumentation::{Instruments, PointName};
use ryo_table::table::types::Offset;

impl From<TreePoint> for PointName {
    fn from(point: TreePoint) -> Self {
        match point {
            TreePoint::NextFile => const { instrumentation::point_literal(NEXT_FILE_NAME) },
            TreePoint::LineStarts => const { instrumentation::point_literal(LINE_STARTS_NAME) },
        }
    }
}

/// Source-coordinate service for a worker visiting one file at a time.
#[derive(Clone, Debug)]
pub(super) struct LocateService<I> {
    /// The kit selected by the caller.
    instruments: I,
    /// Zero-based byte addresses of line starts, including the first line.
    starts: LineIndex,
}

impl<I: Instruments> LocateService<I> {
    /// Start a worker with an empty line index.
    pub(super) const fn new(instruments: I) -> Self {
        Self {
            instruments,
            starts: LineIndex {
                offsets: Vec::new(),
                last: 0,
            },
        }
    }
}

impl<I: Instruments> LocateServicePort for LocateService<I> {
    fn place_of(&mut self, bytes: PlaceBytes<'_>, at: Offset) -> Place {
        let source = <&[u8]>::from(bytes);
        let offset = usize::try_from(u32::from(at)).unwrap_or(usize::MAX);
        if offset > source.len() {
            return Place::Missing;
        }
        if self.starts.offsets.is_empty() {
            let span = self
                .instruments
                .enter(PointName::from(TreePoint::LineStarts));
            self.starts.offsets.push(Offset::from(0));
            self.starts
                .offsets
                .extend(memchr::memchr_iter(b'\n', source).map(|index| {
                    Offset::from(u32::try_from(index).unwrap_or(u32::MAX).saturating_add(1))
                }));
            self.instruments.leave(span, &[]);
        }
        // Findings commonly arrive on the same or next line. Retain binary search for arbitrary order.
        let next = self.starts.last + 1;
        let line = if self
            .starts
            .offsets
            .get(self.starts.last)
            .is_some_and(|start| *start <= at)
        {
            match self.starts.offsets.get(next) {
                None => self.starts.last,
                Some(start) if *start > at => self.starts.last,
                Some(_)
                    if self
                        .starts
                        .offsets
                        .get(next + 1)
                        .is_none_or(|start| *start > at) =>
                {
                    next
                }
                Some(_) => self
                    .starts
                    .offsets
                    .partition_point(|start| *start <= at)
                    .saturating_sub(1),
            }
        } else {
            self.starts
                .offsets
                .partition_point(|start| *start <= at)
                .saturating_sub(1)
        };
        self.starts.last = line;
        let start = self.starts.offsets.get(line).map_or(0, |start| {
            usize::try_from(u32::from(*start)).unwrap_or(usize::MAX)
        });
        let prefix = match source.get(start..offset) {
            Some(slice) => slice,
            None => &[],
        };
        let column = if prefix.is_ascii() {
            prefix.len()
        } else {
            let mut count = 0_usize;
            for chunk in prefix.utf8_chunks() {
                count += count_utf8_scalars(chunk.valid());
                if !chunk.invalid().is_empty() {
                    count += 1;
                }
            }
            count
        };
        Place::At {
            line: Line::from(u32::try_from(line).unwrap_or(u32::MAX).saturating_add(1)),
            column: LineColumn::from(u32::try_from(column).unwrap_or(u32::MAX).saturating_add(1)),
        }
    }

    fn next_file(&mut self) {
        let span = self.instruments.enter(PointName::from(TreePoint::NextFile));
        self.starts.offsets.clear();
        if self.starts.offsets.capacity() > SOFT_CAP_LINE_OFFSETS {
            self.starts.offsets.shrink_to(SOFT_CAP_LINE_OFFSETS);
        }
        self.starts.last = 0;
        self.instruments.leave(span, &[]);
    }
}

/// Counts UTF-8 scalar values in a valid UTF-8 slice in a single byte scan.
#[inline]
fn count_utf8_scalars(valid: &str) -> usize {
    valid
        .as_bytes()
        .iter()
        .filter(|&&byte| (byte & 0b1100_0000) != 0b1000_0000)
        .count()
}
