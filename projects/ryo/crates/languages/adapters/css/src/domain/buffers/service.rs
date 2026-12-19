//! Clear domain scratch state after every file while retaining ordinary capacities.
use super::interface::BuffersServicePort;
use crate::domain::file_view::types::WorkerScratch;
use ryo_language::walk::concepts::walk_provider::interface::WalkScratchServicePort;
use ryo_language::{Count, CountName, Instruments, MeasurementCount, PointName};

/// Reusable domain and parser storage selected by the worker.
pub(super) struct BuffersService<I, P = ()> {
    /// Measure each reset on the worker's recorder.
    instruments: I,
    /// Worker-local storage.
    state: WorkerScratch<P>,
}
impl<I: Instruments, P> BuffersService<I, P> {
    /// Bind the reader and recorder once.
    pub(super) const fn new(instruments: I, state: WorkerScratch<P>) -> Self {
        Self { instruments, state }
    }
}
impl<I: Instruments, P: Send + 'static> BuffersServicePort<P> for BuffersService<I, P> {
    fn state(&mut self) -> &mut WorkerScratch<P> {
        &mut self.state
    }
}

/// Maximum line-start offset capacity retained in `CssScratch` across files.
const SOFT_CAP_LINE_STARTS: usize = 4_096;

/// Maximum decoded-token map capacity retained in `ParserScratch` across files.
const SOFT_CAP_DECODINGS: usize = 2_048;

/// Maximum decoded-text byte capacity retained in `ParserScratch` across files (`16 KiB`).
const SOFT_CAP_DECODED_BYTES: usize = 16 * 1024;

/// Clears `vec` and shrinks it back to `cap` when oversized.
#[inline]
fn clear_and_shrink_vec<T>(vec: &mut Vec<T>, cap: Count) {
    let limit = usize::from(cap);
    vec.clear();
    if vec.capacity() > limit {
        vec.shrink_to(limit);
    }
}

impl<I: Instruments, P: Send + 'static> WalkScratchServicePort for BuffersService<I, P> {
    fn reset_after_file(&mut self) {
        let start = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(BuffersService.reset_after_file)
        )));
        let state = &mut self.state;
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
        clear_and_shrink_vec(
            &mut state.view.line_starts,
            Count::from(SOFT_CAP_LINE_STARTS),
        );

        self.instruments.leave(
            start,
            &[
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
