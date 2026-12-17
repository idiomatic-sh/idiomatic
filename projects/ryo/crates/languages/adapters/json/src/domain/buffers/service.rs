//! Clear parser state after every file while retaining ordinary capacities.
use super::interface::BuffersServicePort;
use crate::domain::file_view::types::JsonScratch;
use ryo_language::walk::concepts::walk_provider::interface::WalkScratchServicePort;
use ryo_language::{Count, CountName, Instruments, MeasurementCount, PointName};

/// Reusable parser state selected by the worker.
pub(super) struct BuffersService<I> {
    /// Measure each reset on the worker's recorder.
    instruments: I,
    /// Worker-local storage.
    state: JsonScratch,
}
impl<I: Instruments> BuffersService<I> {
    /// Bind the reader and recorder once.
    pub(super) const fn new(instruments: I, state: JsonScratch) -> Self {
        Self { instruments, state }
    }
}
impl<I: Instruments> BuffersServicePort for BuffersService<I> {
    fn state(&mut self) -> &mut JsonScratch {
        &mut self.state
    }
}
/// Maximum decoded-token map capacity retained in `JsonScratch` across files.
pub(super) const SOFT_CAP_DECODINGS: usize = 2_048;

/// Maximum decoded-text byte capacity retained in `JsonScratch` across files (`16 KiB`).
pub(super) const SOFT_CAP_DECODED_BYTES: usize = 16 * 1024;

/// Maximum model vector capacity retained in `JsonScratch` across files.
pub(super) const SOFT_CAP_MODEL_ITEMS: usize = 4_096;

/// Maximum open-construct stack capacity retained in `JsonScratch` across files.
pub(super) const SOFT_CAP_OPEN: usize = 512;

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
        state.parser.decodings.places.clear();
        if state.parser.decodings.places.capacity() > SOFT_CAP_DECODINGS {
            state.parser.decodings.places.shrink_to(SOFT_CAP_DECODINGS);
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
        clear_and_shrink_vec(&mut state.parser.open, Count::from(SOFT_CAP_OPEN));
        clear_and_shrink_vec(&mut state.model.places, Count::from(SOFT_CAP_MODEL_ITEMS));
        clear_and_shrink_vec(
            &mut state.model.line_starts,
            Count::from(SOFT_CAP_MODEL_ITEMS),
        );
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
