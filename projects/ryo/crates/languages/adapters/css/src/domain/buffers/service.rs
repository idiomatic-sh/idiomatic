//! Clear parser state after every file while retaining ordinary capacities.
use super::interface::BuffersServicePort;
use crate::domain::file_view::types::CssScratch;
use ryo_language::walk::concepts::walk_provider::interface::WalkScratchServicePort;
use ryo_language::{Count, CountName, Instruments, MeasurementCount, PointName};

/// Reusable parser state selected by the worker.
pub(super) struct BuffersService<I> {
    /// Measure each reset on the worker's recorder.
    instruments: I,
    /// Worker-local storage.
    state: CssScratch,
}
impl<I: Instruments> BuffersService<I> {
    /// Bind the reader and recorder once.
    pub(super) const fn new(instruments: I, state: CssScratch) -> Self {
        Self { instruments, state }
    }
}
impl<I: Instruments> BuffersServicePort for BuffersService<I> {
    fn state(&mut self) -> &mut CssScratch {
        &mut self.state
    }
}
/// Maximum line-start offset capacity retained in `CssScratch` across files.
const SOFT_CAP_LINE_STARTS: usize = 4_096;

/// Maximum decoded-token map capacity retained in `CssScratch` across files.
const SOFT_CAP_DECODINGS: usize = 2_048;

/// Maximum decoded-text byte capacity retained in `CssScratch` across files (`16 KiB`).
const SOFT_CAP_DECODED_BYTES: usize = 16 * 1024;

/// Maximum parser worklist vector capacity retained in `CssScratch` across files.
const SOFT_CAP_PARSE_ITEMS: usize = 1_024;

/// Maximum parser text scratch capacity retained in `CssScratch` across files (`4 KiB`).
const SOFT_CAP_PARSE_TEXT_BYTES: usize = 4 * 1024;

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
        clear_and_shrink_vec(&mut state.line_starts, Count::from(SOFT_CAP_LINE_STARTS));
        clear_and_shrink_vec(&mut state.parser.open, Count::from(SOFT_CAP_PARSE_ITEMS));
        for buf in [
            &mut state.parser.error_text.0,
            &mut state.parser.url_text.0,
            &mut state.parser.resolved_text.0,
            &mut state.parser.joined_text.0,
            &mut state.parser.held_text.0,
        ] {
            buf.clear();
            if buf.capacity() > SOFT_CAP_PARSE_TEXT_BYTES {
                buf.shrink_to(SOFT_CAP_PARSE_TEXT_BYTES);
            }
        }
        clear_and_shrink_vec(
            &mut state.parser.path_parts,
            Count::from(SOFT_CAP_PARSE_ITEMS),
        );
        clear_and_shrink_vec(
            &mut state.parser.held_ops,
            Count::from(SOFT_CAP_PARSE_ITEMS),
        );
        clear_and_shrink_vec(
            &mut state.parser.decl_parts,
            Count::from(SOFT_CAP_PARSE_ITEMS),
        );
        clear_and_shrink_vec(
            &mut state.parser.decl_roles,
            Count::from(SOFT_CAP_PARSE_ITEMS),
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
