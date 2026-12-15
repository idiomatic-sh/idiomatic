//! Implementation of `Model`: maintains reusable per-file indexes.

use super::interface::ModelServicePort;
use super::types::ReadIndexes;
use ryo_language::{ByteSlice, Offset, Shapes as _, ShapesService};

impl ryo_language::walk::interface::WalkScratch for ReadIndexes {
    fn reset_after_file(&mut self) {
        ShapesService.clear_shapes(&mut self.shapes);
        self.line_starts.clear();
    }
}

/// Lazily build and clear the worker's reusable file indexes.
#[derive(Clone, Debug)]
pub(super) struct ModelService<I, S> {
    /// Worker recorder.
    instruments: I,
    /// Reset the structural table on reuse.
    shapes: S,
}
impl<I: ryo_language::Instruments, S> ModelService<I, S> {
    /// Retain the caller's shape policy for each new file.
    pub(super) const fn new(instruments: I, shapes: S) -> Self {
        Self {
            instruments,
            shapes,
        }
    }
}

impl<I: ryo_language::Instruments, S: ryo_language::Shapes> ModelServicePort
    for ModelService<I, S>
{
    fn clear(&self, indexes: &mut ReadIndexes) {
        self.shapes.clear_shapes(&mut indexes.shapes);
        indexes.line_starts.clear();
    }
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
