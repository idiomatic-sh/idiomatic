//! Clear parser state after every file while retaining ordinary capacities.
use super::interface::BuffersServicePort;
use crate::domain::file_view::types::RustScratch;
use ryo_language::Count;
use ryo_language::walk::concepts::walk_provider::interface::WalkScratchServicePort;
use ryo_language::{CountName, Instruments, MeasurementCount, PointName};

/// Reusable parser state selected by the worker.
pub(super) struct BuffersService<I> {
    /// Measure each reset on the worker's recorder.
    instruments: I,
    /// Worker-local storage.
    state: RustScratch,
}
impl<I: Instruments> BuffersService<I> {
    /// Bind the reader and recorder once.
    pub(super) const fn new(instruments: I, state: RustScratch) -> Self {
        Self { instruments, state }
    }
}
impl<I: Instruments> BuffersServicePort for BuffersService<I> {
    fn state(&mut self) -> &mut RustScratch {
        &mut self.state
    }
}
/// Maximum line-start offset capacity retained in `RustScratch` across files.
const SOFT_CAP_LINE_STARTS: usize = 8_192;

/// Maximum scratch text byte capacity retained in `RustScratch` across files (`32 KiB`).
const SOFT_CAP_SCRATCH_TEXT_BYTES: usize = 32 * 1024;

/// Maximum token-bitset word capacity retained in `RustScratch` across files (`1_024` words = `65_536` elements).
const SOFT_CAP_TOKEN_BITS: usize = 1_024;

/// Maximum hydrate stack capacity retained in `RustScratch` across files.
const SOFT_CAP_HYDRATE_OPEN: usize = 1_024;

impl<I: Instruments> WalkScratchServicePort for BuffersService<I> {
    fn reset_after_file(&mut self) {
        let start = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(BuffersService.reset_after_file)
        )));

        let state = &mut self.state;
        // The walk releases service-owned data before returning the buffers.
        if state.model.line_starts.capacity() > SOFT_CAP_LINE_STARTS {
            state.model.line_starts.shrink_to(SOFT_CAP_LINE_STARTS);
        }
        state.parser.scratch_text.0.clear();
        if state.parser.scratch_text.0.capacity() > SOFT_CAP_SCRATCH_TEXT_BYTES {
            state
                .parser
                .scratch_text
                .0
                .shrink_to(SOFT_CAP_SCRATCH_TEXT_BYTES);
        }
        state.parser.written = Count::default();
        state.parser.token_bits.clear();
        if state.parser.token_bits.capacity() > SOFT_CAP_TOKEN_BITS {
            state.parser.token_bits.shrink_to(SOFT_CAP_TOKEN_BITS);
        }
        state.hydrate_open.clear();
        if state.hydrate_open.capacity() > SOFT_CAP_HYDRATE_OPEN {
            state.hydrate_open.shrink_to(SOFT_CAP_HYDRATE_OPEN);
        }
        self.instruments.leave(
            start,
            &[
                MeasurementCount {
                    name: CountName::from(stringify!(remaining_text_bytes)),
                    value: u64::try_from(state.parser.scratch_text.0.len())
                        .unwrap_or(u64::MAX)
                        .into(),
                },
                MeasurementCount {
                    name: CountName::from(stringify!(remaining_token_words)),
                    value: u64::try_from(state.parser.token_bits.len())
                        .unwrap_or(u64::MAX)
                        .into(),
                },
            ],
        );
    }
}
