//! Implementation of `Model`: maintains reusable per-file indexes.
use super::interface::ModelServicePort;
use super::types::ReadIndexes;
use ryo_language::Instruments;
use ryo_language::Offset;
use ryo_language::PointName;
use ryo_language::author::concepts::keys::interface::KeysServicePort as Keys;
use ryo_language::author::concepts::symbol_table::interface::SymbolTableServicePort;
use ryo_language::author::types::ByteSlice;

/// Lazily build and clear the worker's reusable file indexes.
#[derive(Clone, Debug)]
pub(super) struct ModelService<I, S, W> {
    /// Worker recorder.
    instruments: I,
    /// Reset the structural table on reuse.
    keys: S,
    /// Clear the private structural vocabulary between files.
    words: W,
}
impl<I: Instruments, S, W> ModelService<I, S, W> {
    /// Retain the caller's shape policy for each new file.
    pub(super) const fn new(instruments: I, words: W, keys: S) -> Self {
        Self {
            instruments,
            keys,
            words,
        }
    }
}

impl<I: Instruments, S: Keys, W: SymbolTableServicePort> ModelServicePort
    for ModelService<I, S, W>
{
    fn clear(&self, indexes: &mut ReadIndexes) {
        self.keys.clear_keys(&mut indexes.keys);
        self.words.clear_symbols(&mut indexes.shape_words);
        indexes.literal.0.clear();
        indexes.literal.0.shrink_to(32 * 1024);
        indexes.classes.clear();
        if indexes.classes.capacity() > 16_384 {
            indexes.classes.shrink_to(4096);
        }
        indexes.prepared = None;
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
                    starts.push(Offset::from(u32::try_from(at).unwrap_or(u32::MAX)));
                }
            }
            self.instruments.leave(start, &[]);
        }
        starts
    }
}
