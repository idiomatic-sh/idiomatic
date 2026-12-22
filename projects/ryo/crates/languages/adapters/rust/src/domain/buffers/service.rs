//! Clear parser state after every file while retaining ordinary capacities.
use super::interface::BuffersServicePort;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::RustScratch;
use crate::domain::model::interface::ModelServicePort;
use ryo_language::Count;
use ryo_language::walk::concepts::walk_provider::interface::WalkScratchServicePort;
use ryo_language::{CountName, Instruments, MeasurementCount, PointName};

/// Reusable parser state selected by the worker.
pub(super) struct BuffersService<I, V, D> {
    /// Measure each reset on the worker's recorder.
    instruments: I,
    /// Worker-local storage.
    state: RustScratch,
    /// Release declarations and composite names.
    files: V,
    /// Release structural keys and line indexes.
    model: D,
}
impl<I: Instruments, V: FileViewServicePort + Send + 'static, D: ModelServicePort + Send + 'static>
    BuffersService<I, V, D>
{
    /// Bind the reader and recorder once.
    pub(super) const fn new(instruments: I, state: RustScratch, files: V, model: D) -> Self {
        Self {
            instruments,
            state,
            files,
            model,
        }
    }
}
impl<I: Instruments, V: FileViewServicePort + Send + 'static, D: ModelServicePort + Send + 'static>
    BuffersServicePort for BuffersService<I, V, D>
{
    fn state(&mut self) -> &mut RustScratch {
        &mut self.state
    }
}
/// Maximum line-start offset capacity retained in `RustScratch` across files.
const SOFT_CAP_LINE_STARTS: usize = 8_192;

/// Maximum scratch text byte capacity retained in `RustScratch` across files (`32 KiB`).
const SOFT_CAP_SCRATCH_TEXT_BYTES: usize = 32 * 1024;

/// Maximum retained local type declarations.
const SOFT_CAP_DECLARATIONS: usize = 1024;

impl<I: Instruments, V: FileViewServicePort + Send + 'static, D: ModelServicePort + Send + 'static>
    WalkScratchServicePort for BuffersService<I, V, D>
{
    fn reset_after_file(&mut self) {
        let start = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(BuffersService.reset_after_file)
        )));

        let state = &mut self.state;
        // The numbered reader also runs this reset during visitor unwinding.
        self.files.clear_symbols(&mut state.symbols);
        self.model.clear(&mut state.model);
        if state.model.line_starts.capacity() > SOFT_CAP_LINE_STARTS {
            state.model.line_starts.shrink_to(SOFT_CAP_LINE_STARTS);
        }

        if state.symbols.text.0.capacity() > SOFT_CAP_SCRATCH_TEXT_BYTES {
            state.symbols.text.0.shrink_to(SOFT_CAP_SCRATCH_TEXT_BYTES);
        }
        state.parser.written = Count::default();
        state.parser.pending.clear();
        state.parser.pending.shrink_to(1024);
        state.parser.stack.clear();
        state.parser.stack.shrink_to(1024);
        state.parser.boundaries.clear();
        state.parser.boundaries.shrink_to(4096);
        if state.symbols.declarations.capacity() > SOFT_CAP_DECLARATIONS {
            state.symbols.declarations.shrink_to(SOFT_CAP_DECLARATIONS);
        }
        self.instruments.leave(
            start,
            &[
                MeasurementCount {
                    name: CountName::from(stringify!(remaining_text_bytes)),
                    value: u64::try_from(state.symbols.text.0.len())
                        .unwrap_or(u64::MAX)
                        .into(),
                },
                MeasurementCount {
                    name: CountName::from(stringify!(remaining_declarations)),
                    value: u64::try_from(state.symbols.declarations.len())
                        .unwrap_or(u64::MAX)
                        .into(),
                },
            ],
        );
    }
}
