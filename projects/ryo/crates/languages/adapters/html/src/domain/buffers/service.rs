//! Clear parser state after every file while retaining ordinary capacities.
use super::interface::BuffersServicePort;
use crate::domain::file_view::types::HtmlScratch;
use ryo_language::walk::concepts::walk_provider::interface::WalkScratchServicePort;
use ryo_language::{CountName, Instruments, MeasurementCount, PointName};

/// Reusable parser state selected by the worker.
pub(super) struct BuffersService<I> {
    /// Measure each reset on the worker's recorder.
    instruments: I,
    /// Worker-local storage.
    state: HtmlScratch,
}
impl<I: Instruments> BuffersService<I> {
    /// Bind the reader and recorder once.
    pub(super) const fn new(instruments: I, state: HtmlScratch) -> Self {
        Self { instruments, state }
    }
}
impl<I: Instruments> BuffersServicePort for BuffersService<I> {
    fn state(&mut self) -> &mut HtmlScratch {
        &mut self.state
    }
}
/// Maximum line-start offset capacity retained in `HtmlScratch` across files.
const SOFT_CAP_LINE_STARTS: usize = 4_096;

/// Maximum text scratch byte capacity retained in `HtmlScratch` across files (`16 KiB`).
const SOFT_CAP_TEXT_BYTES: usize = 16 * 1024;

impl<I: Instruments> WalkScratchServicePort for BuffersService<I> {
    fn reset_after_file(&mut self) {
        let start = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(BuffersService.reset_after_file)
        )));

        let state = &mut self.state;
        let line_starts = &mut state.line_starts;
        let text_scratch = &mut state.text_scratch;
        line_starts.clear();
        if line_starts.capacity() > SOFT_CAP_LINE_STARTS {
            line_starts.shrink_to(SOFT_CAP_LINE_STARTS);
        }
        text_scratch.0.clear();
        if text_scratch.0.capacity() > SOFT_CAP_TEXT_BYTES {
            text_scratch.0.shrink_to(SOFT_CAP_TEXT_BYTES);
        }
        self.instruments.leave(
            start,
            &[
                MeasurementCount {
                    name: CountName::from(stringify!(remaining_text_bytes)),
                    value: u64::try_from(text_scratch.0.len())
                        .unwrap_or(u64::MAX)
                        .into(),
                },
                MeasurementCount {
                    name: CountName::from(stringify!(remaining_line_offsets)),
                    value: u64::try_from(line_starts.len()).unwrap_or(u64::MAX).into(),
                },
            ],
        );
    }
}
