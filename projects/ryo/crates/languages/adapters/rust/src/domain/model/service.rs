//! Implementation of `Model`: maintains reusable per-file indexes.

use super::interface::Model;
use super::types::ReadIndexes;
use ryo_language::{ByteSlice, Offset, Shapes as _, ShapesService};

/// Stateless service implementing `Model`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ModelService;

impl Model for ModelService {
    fn clear(&self, indexes: &mut ReadIndexes) {
        ShapesService.clear_shapes(&mut indexes.shapes);
        indexes.line_starts.clear();
    }
}

/// Build a line index the first time source locations are requested.
#[derive(Debug)]
pub(crate) struct RustLineIndex<I> {
    /// Recorder bound at worker construction.
    instruments: I,
}

impl<I: ryo_language::Instruments> RustLineIndex<I> {
    /// Bind this worker's recorder.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: ryo_language::Instruments> super::interface::ReadLines for RustLineIndex<I> {
    fn line_starts<'a>(&self, source: ByteSlice<'_>, indexes: &'a mut ReadIndexes) -> &'a [Offset] {
        let starts = &mut indexes.line_starts;
        if starts.is_empty() {
            let start = self
                .instruments
                .enter(ryo_language::PointName::from(concat!(
                    module_path!(),
                    stringify!(::),
                    stringify!(RustLineIndex.line_starts)
                )));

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
            self.instruments.leave(start, &[]);
        }
        starts
    }
}
