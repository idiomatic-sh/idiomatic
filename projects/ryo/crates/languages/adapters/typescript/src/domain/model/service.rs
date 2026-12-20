//! Implementation of `ModelServicePort`: clears reusable per-file indexes while shrinking oversized buffers.
use super::interface::ModelServicePort;
use super::types::{IndexState, LineStarts, ReadIndexes, ShapeTable};
use ryo_language::Instruments;
use ryo_language::Offset;
use ryo_language::PointName;
use ryo_language::TableOrdinal;
use ryo_language::author::concepts::keys::interface::KeysServicePort as Keys;
use ryo_language::author::concepts::keys::types::RetainedKeyIndex;
use ryo_language::author::types::ByteSlice;

/// Soft capacity retained in `BindingIndex::names` and `ReadIndexes::lines` between files.
const SOFT_CAP_NAMES_AND_LINES: usize = 4_096;

/// Soft capacity retained in `ShapeTable::classes` between files (`16384 × 8 B = 128 KiB`).
const SOFT_CAP_SHAPE_CLASSES: usize = 16_384;

/// Soft byte capacity retained in `ReadIndexes::word_buf` between files (`4 KiB`).
const SOFT_CAP_WORD_BUF_BYTES: usize = 4_096;

/// Maintains reusable file indexes for one worker.
#[derive(Clone, Debug)]
pub(super) struct ModelService<I, K> {
    /// Recorder supplied by the worker.
    instruments: I,
    /// Structural key operations.
    keys: K,
}

impl<I, K> ModelService<I, K>
where
    I: Instruments,
{
    /// Bind the worker dependencies.
    pub(super) const fn new(instruments: I, keys: K) -> Self {
        Self { instruments, keys }
    }
}

impl<I, K> ModelServicePort for ModelService<I, K>
where
    I: Instruments,
    K: Keys + Clone + Send + Sync + 'static,
{
    type Instruments = I;
    fn clear(&self, indexes: &mut ReadIndexes) {
        let bindings = indexes.bindings.get_mut();
        bindings.names.clear();
        if bindings.names.capacity() > SOFT_CAP_NAMES_AND_LINES {
            bindings.names.shrink_to(SOFT_CAP_NAMES_AND_LINES);
        }
        bindings.state = IndexState::Pending;
        self.release_shapes(indexes.shapes.get_mut());
        self.release_lines(indexes.lines.get_mut());
        let word_buf = &mut indexes.word_buf.get_mut().0;
        word_buf.clear();
        if word_buf.capacity() > SOFT_CAP_WORD_BUF_BYTES {
            word_buf.shrink_to(SOFT_CAP_WORD_BUF_BYTES);
        }
    }

    fn release_shapes(&self, shapes: &mut ShapeTable) {
        let oversized_shapes = shapes.classes.0.capacity() > SOFT_CAP_SHAPE_CLASSES;
        shapes.classes.0.clear();
        if oversized_shapes {
            shapes.classes.0.shrink_to(SOFT_CAP_SHAPE_CLASSES);
            shapes.index = RetainedKeyIndex::default();
        } else {
            self.keys.clear_keys(&mut shapes.index);
        }
    }

    fn release_lines(&self, lines: &mut LineStarts) {
        lines.clear();
        if lines.capacity() > SOFT_CAP_NAMES_AND_LINES {
            lines.shrink_to(SOFT_CAP_NAMES_AND_LINES);
        }
    }
    fn line_starts(&self, source: ByteSlice<'_>, starts: &mut LineStarts) {
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(LineIndexer.line_starts)
        )));
        let bytes = <&[u8]>::from(source);
        starts.clear();
        starts.push(Offset::from(0_u32));
        let mut at = 0;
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
        self.instruments.leave(mark, &[]);
    }
}
