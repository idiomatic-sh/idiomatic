//! Implementation of `Model`: maintains reusable per-file indexes.
use super::interface::ModelServicePort;
use super::types::ReadIndexes;
use ryo_language::Instruments;
use ryo_language::Offset;
use ryo_language::PointName;
use ryo_language::TableOrdinal;
use ryo_language::author::concepts::shapes::interface::ShapesServicePort as Shapes;
use ryo_language::author::types::ByteSlice;

/// Lazily build and clear the worker's reusable file indexes.
#[derive(Clone, Debug)]
pub(super) struct ModelService<I, S> {
    /// Worker recorder.
    instruments: I,
    /// Reset the structural table on reuse.
    shapes: S,
}
impl<I: Instruments, S> ModelService<I, S> {
    /// Retain the caller's shape policy for each new file.
    pub(super) const fn new(instruments: I, shapes: S) -> Self {
        Self {
            instruments,
            shapes,
        }
    }
}

impl<I: Instruments, S: Shapes> ModelServicePort for ModelService<I, S> {
    fn clear(&self, indexes: &mut ReadIndexes) {
        self.shapes.clear_shapes(&mut indexes.shapes);
        indexes.line_starts.clear();
    }
    fn line_starts<'a>(&self, source: ByteSlice<'_>, indexes: &'a mut ReadIndexes) -> &'a [Offset] {
        let starts = &mut indexes.line_starts;
        if starts.is_empty() {
            let start = self.instruments.enter(PointName::from(concat!(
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
                    starts.push(Offset::from(TableOrdinal::from_index(at).0));
                }
            }
            self.instruments.leave(start, &[]);
        }
        starts
    }
}
