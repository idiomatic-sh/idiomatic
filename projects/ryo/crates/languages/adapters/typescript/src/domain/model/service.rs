//! Implementation of `Model`: clears reusable per-file indexes while shrinking oversized buffers.

use super::interface::Model;
use super::types::{IndexState, ReadIndexes, ShapeTable};
use ryo_language::{Keys, Offset, RetainedKeyIndex};

/// Soft capacity retained in `BindingIndex::names` and `ReadIndexes::lines` between files.
const SOFT_CAP_NAMES_AND_LINES: usize = 4_096;

/// Soft capacity retained in `ShapeTable::classes` between files (`16384 × 8 B = 128 KiB`).
const SOFT_CAP_SHAPE_CLASSES: usize = 16_384;

/// Soft byte capacity retained in `ReadIndexes::word_buf` between files (`4 KiB`).
const SOFT_CAP_WORD_BUF_BYTES: usize = 4_096;

/// Worker-bound operations implementing `Model`.
#[derive(Clone, Debug)]
pub(crate) struct ModelService<I, K> {
    /// Recorder selected for this worker.
    instruments: I,
    /// Lifecycle operations for retained structural keys.
    keys: K,
}

impl<I: ryo_language::Instruments, K: Keys> ModelService<I, K> {
    /// Bind the worker and its collaborators once at provider composition.
    pub(crate) const fn new(instruments: I, keys: K) -> Self {
        Self { instruments, keys }
    }
}

impl<I: ryo_language::Instruments, K: Keys> Model for ModelService<I, K> {
    type Keys = K;
    fn keys(&self) -> &K {
        &self.keys
    }
    type Lines = super::types::LineIndexer<I>;
    fn lines(&self) -> Self::Lines {
        Self::Lines {
            instruments: self.instruments.clone(),
        }
    }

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
        let oversized_shapes = shapes.classes.capacity() > SOFT_CAP_SHAPE_CLASSES;
        shapes.classes.clear();
        if oversized_shapes {
            shapes.classes.shrink_to(SOFT_CAP_SHAPE_CLASSES);
            shapes.index = RetainedKeyIndex::default();
        } else {
            self.keys.clear_keys(&mut shapes.index);
        }
    }

    fn release_lines(&self, lines: &mut Vec<Offset>) {
        lines.clear();
        if lines.capacity() > SOFT_CAP_NAMES_AND_LINES {
            lines.shrink_to(SOFT_CAP_NAMES_AND_LINES);
        }
    }
}

impl<I: ryo_language::Instruments> super::interface::IndexLines for super::types::LineIndexer<I> {
    fn line_starts(&self, source: ryo_language::ByteSlice<'_>, starts: &mut Vec<Offset>) {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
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
                starts.push(Offset::from(u32::try_from(at).unwrap_or(u32::MAX)));
            }
        }
        self.instruments.leave(mark, &[]);
    }
}
