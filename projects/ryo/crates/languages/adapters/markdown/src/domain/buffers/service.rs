//! Clear parser state after every file while retaining ordinary capacities.
use super::interface::BuffersServicePort;
use crate::domain::file_view::types::{MarkdownScratch, PendingCarry};
use ryo_language::walk::concepts::walk_provider::interface::WalkScratchServicePort;
use ryo_language::{Count, CountName, Instruments, MeasurementCount, PointName};

/// Reusable parser state selected by the worker.
pub(super) struct BuffersService<I> {
    /// Measure each reset on the worker's recorder.
    instruments: I,
    /// Worker-local storage.
    state: MarkdownScratch,
}
impl<I: Instruments> BuffersService<I> {
    /// Bind the reader and recorder once.
    pub(super) const fn new(instruments: I, state: MarkdownScratch) -> Self {
        Self { instruments, state }
    }
}
impl<I: Instruments> BuffersServicePort for BuffersService<I> {
    fn state(&mut self) -> &mut MarkdownScratch {
        &mut self.state
    }
}
/// Maximum decoded-token map capacity retained in `MarkdownScratch` across files.
const SOFT_CAP_DECODINGS: usize = 2_048;

/// Maximum decoded-text byte capacity retained in `MarkdownScratch` across files (`16 KiB`).
const SOFT_CAP_DECODED_BYTES: usize = 16 * 1024;

/// Maximum line-start offset capacity retained in `MarkdownScratch` across files.
const SOFT_CAP_LINE_STARTS: usize = 4_096;

/// Maximum section and stack vector capacity retained in `MarkdownScratch` across files.
const SOFT_CAP_STACKS: usize = 512;

/// Maximum scratch text byte capacity retained in `MarkdownScratch` across files (`4 KiB`).
const SOFT_CAP_TEXT_BYTES: usize = 4 * 1024;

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
        // Measure the amount of work and check for stale state independently.
        let decoded_bytes = state.parser.decodings.text.0.len();
        let decoded_spans = state.parser.decodings.places.len();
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
        let stacks_cap = Count::from(SOFT_CAP_STACKS);
        clear_and_shrink_vec(&mut state.parser.walk.open, stacks_cap);
        clear_and_shrink_vec(&mut state.parser.walk.sections, stacks_cap);
        clear_and_shrink_vec(&mut state.parser.walk.lexemes, stacks_cap);
        clear_and_shrink_vec(&mut state.parser.walk.numbered_open, stacks_cap);
        clear_and_shrink_vec(&mut state.parser.walk.definitions, stacks_cap);
        for buf in [
            &mut state.parser.walk.definition_labels.0,
            &mut state.parser.walk.pending_text.0,
            &mut state.text.0,
            &mut state.target_joined.0,
        ] {
            buf.clear();
            if buf.capacity() > SOFT_CAP_TEXT_BYTES {
                buf.shrink_to(SOFT_CAP_TEXT_BYTES);
            }
        }
        state.parser.walk.pending_state = PendingCarry::Empty;
        clear_and_shrink_vec(&mut state.sections.0, stacks_cap);
        clear_and_shrink_vec(&mut state.target_parts, stacks_cap);
        clear_and_shrink_vec(&mut state.line_starts, Count::from(SOFT_CAP_LINE_STARTS));
        self.instruments.leave(
            start,
            &[
                MeasurementCount {
                    name: CountName::from(stringify!(decoded_bytes)),
                    value: u64::try_from(decoded_bytes).unwrap_or(u64::MAX).into(),
                },
                MeasurementCount {
                    name: CountName::from(stringify!(decoded_spans)),
                    value: u64::try_from(decoded_spans).unwrap_or(u64::MAX).into(),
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
