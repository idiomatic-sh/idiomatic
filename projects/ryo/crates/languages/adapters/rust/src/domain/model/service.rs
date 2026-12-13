//! Build the line index once per file, on the first source-location request.
use super::interface::Model;
use super::types::ReadIndexes;
use ryo_language::{ByteSlice, Offset};

/// Read the current file's model with the owning walk's recorder.
#[derive(Clone, Debug)]
pub(crate) struct ModelService<I> {
    /// Record the cold line scan.
    instruments: I,
}
impl<I: ryo_language::Instruments> ModelService<I> {
    /// Select the worker for source-location reads.
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}
impl<I: ryo_language::Instruments> Model for ModelService<I> {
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
