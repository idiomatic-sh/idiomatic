//! Clear parser state after every file while retaining ordinary capacities.
use super::interface::BuffersServicePort;
use crate::domain::file_view::types::TomlScratch;
use ryo_language::walk::concepts::walk_provider::interface::WalkScratchServicePort;
use ryo_language::{Count, CountName, Instruments, MeasurementCount, PointName};

/// Reusable parser state selected by the worker.
pub(super) struct BuffersService<I> {
    /// Measure each reset on the worker's recorder.
    instruments: I,
    /// Worker-local storage.
    state: TomlScratch,
}
impl<I: Instruments> BuffersService<I> {
    /// Bind the reader and recorder once.
    pub(super) const fn new(instruments: I, state: TomlScratch) -> Self {
        Self { instruments, state }
    }
}
impl<I: Instruments> BuffersServicePort for BuffersService<I> {
    fn state(&mut self) -> &mut TomlScratch {
        &mut self.state
    }
}
/// Maximum decoded-token map and model capacity retained in `TomlScratch` across files.
pub(super) const SOFT_CAP_ITEMS: usize = 2_048;

/// Maximum decoded-text byte capacity retained in `TomlScratch` across files (`16 KiB`).
pub(super) const SOFT_CAP_DECODED_BYTES: usize = 16 * 1024;

/// Maximum line-start offset capacity retained in `TomlScratch` across files.
pub(super) const SOFT_CAP_LINE_STARTS: usize = 4_096;

/// Maximum parser stack capacity retained in `TomlScratch` across files.
pub(super) const SOFT_CAP_PARSER_STACK: usize = 512;

/// Maximum parser scratch text byte capacity retained in `TomlScratch` across files (`4 KiB`).
pub(super) const SOFT_CAP_PARSER_TEXT_BYTES: usize = 4 * 1024;

/// Clears `vec` and shrinks it back to `cap` when oversized.
#[inline]
fn clear_and_shrink_vec<T>(vec: &mut Vec<T>, cap: Count) {
    let limit = usize::from(cap);
    vec.clear();
    if vec.capacity() > limit {
        vec.shrink_to(limit);
    }
}

impl<I: Instruments> WalkScratchServicePort for BuffersService<I> {
    fn reset_after_file(&mut self) {
        let start = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(BuffersService.reset_after_file)
        )));
        let state = &mut self.state;
        let decoded = state.parser.decodings.text.0.len();
        let items_cap = Count::from(SOFT_CAP_ITEMS);
        let stack_cap = Count::from(SOFT_CAP_PARSER_STACK);
        state.parser.decodings.places.clear();
        if state.parser.decodings.places.capacity() > SOFT_CAP_ITEMS {
            state.parser.decodings.places.shrink_to(SOFT_CAP_ITEMS);
        }
        state.parser.decodings.text.0.clear();
        if state.parser.decodings.text.0.capacity() > SOFT_CAP_DECODED_BYTES {
            state
                .parser
                .decodings
                .text
                .0
                .shrink_to(SOFT_CAP_DECODED_BYTES);
        }
        clear_and_shrink_vec(&mut state.model.mappings, items_cap);
        clear_and_shrink_vec(&mut state.model.entries, items_cap);
        clear_and_shrink_vec(&mut state.model.elements, items_cap);
        state.model.children.clear();
        if state.model.children.capacity() > SOFT_CAP_ITEMS {
            state.model.children.shrink_to(SOFT_CAP_ITEMS);
        }
        state.model.counts.clear();
        if state.model.counts.capacity() > SOFT_CAP_ITEMS {
            state.model.counts.shrink_to(SOFT_CAP_ITEMS);
        }
        clear_and_shrink_vec(&mut state.line_starts, Count::from(SOFT_CAP_LINE_STARTS));
        clear_and_shrink_vec(&mut state.parser.writer_open, stack_cap);
        clear_and_shrink_vec(&mut state.parser.held, stack_cap);
        clear_and_shrink_vec(&mut state.parser.numbered_open, stack_cap);
        for buf in [
            &mut state.parser.decode_buf.0,
            &mut state.parser.digit_buf.0,
        ] {
            buf.clear();
            if buf.capacity() > SOFT_CAP_PARSER_TEXT_BYTES {
                buf.shrink_to(SOFT_CAP_PARSER_TEXT_BYTES);
            }
        }
        self.instruments.leave(
            start,
            &[
                MeasurementCount {
                    name: CountName::from(stringify!(decoded_bytes)),
                    value: u64::try_from(decoded).unwrap_or(u64::MAX).into(),
                },
                MeasurementCount {
                    name: CountName::from(stringify!(remaining_decoded_bytes)),
                    value: u64::try_from(state.parser.decodings.text.0.len())
                        .unwrap_or(u64::MAX)
                        .into(),
                },
                MeasurementCount {
                    name: CountName::from(stringify!(remaining_decoded_spans)),
                    value: u64::try_from(state.parser.decodings.places.len())
                        .unwrap_or(u64::MAX)
                        .into(),
                },
            ],
        );
    }
}
