//! Measure reset work on the same kit as the reader that owns the buffers.

use super::interface::{BuffersServicePort, ResetGuardServicePort};
use crate::domain::model::types::KeyTableState;
use crate::domain::model_view::types::{PythonWalkScratch, SemanticModel};
use ryo_language::Count;
use ryo_language::walk::concepts::walk_provider::interface::WalkScratchServicePort;
use ryo_language::{Instruments, PointName};

/// Own one worker's scratch storage and the reset operation selected by its reader.
#[derive(Clone)]
pub(super) struct BuffersService<I, B = (), R = ()> {
    /// Measurement policy retained by all of this worker's buffers.
    policy: I,
    /// Storage that survives a file visit.
    state: B,
    /// Bound reset operation.
    reset: R,
}
impl<I: Instruments> BuffersService<(I, PointName)> {
    /// Select a reset point and recorder before opening a reader.
    pub(super) const fn new(instruments: I, point: PointName) -> Self {
        Self {
            policy: (instruments, point),
            state: (),
            reset: (),
        }
    }
}
impl<I: Instruments> BuffersServicePort for BuffersService<(I, PointName)> {
    type Storage<B: Send + 'static> = BuffersService<Self, B, fn(&mut B)>;
    fn parser_scratch(&self) -> Self::Storage<PythonWalkScratch> {
        let clear: fn(&mut PythonWalkScratch) = |scratch| {
            let elem_cap = Count::from(SOFT_CAP_ELEMENTS);
            let aux_cap = Count::from(SOFT_CAP_AUX);
            clear_and_shrink_vec(&mut scratch.file.walk.parents, elem_cap);
            clear_and_shrink_vec(&mut scratch.file.walk.ends, elem_cap);
            clear_and_shrink_vec(&mut scratch.file.walk.strings, aux_cap);
            clear_and_shrink_vec(&mut scratch.file.walk.imports, aux_cap);
            clear_and_shrink_vec(&mut scratch.file.walk.segments, aux_cap);
            clear_and_shrink_vec(&mut scratch.file.walk.open_ends, aux_cap);
            clear_and_shrink_vec(&mut scratch.file.walk.hosts.0, aux_cap);
            clear_and_shrink_vec(&mut scratch.file.forms.typing, aux_cap);
            clear_and_shrink_vec(&mut scratch.file.forms.generic, aux_cap);
            scratch.file.path.0.clear();
            if scratch.file.path.0.capacity() > SOFT_CAP_TEXT_BYTES {
                scratch.file.path.0.shrink_to(SOFT_CAP_TEXT_BYTES);
            }

            let buffers = &mut scratch.buffers;
            buffers.text.0.clear();
            if buffers.text.0.capacity() > SOFT_CAP_TEXT_BYTES {
                buffers.text.0.shrink_to(SOFT_CAP_TEXT_BYTES);
            }
            clear_and_shrink_vec(&mut buffers.brackets, aux_cap);
            clear_and_shrink_vec(&mut buffers.links.next, elem_cap);
            clear_and_shrink_vec(&mut buffers.links.previous, elem_cap);
            clear_and_shrink_vec(&mut buffers.links.pair, elem_cap);
            clear_and_shrink_vec(&mut buffers.links.around, elem_cap);
            clear_and_shrink_vec(&mut buffers.regions, aux_cap);
            clear_and_shrink_vec(&mut buffers.lines.0, elem_cap);
            clear_and_shrink_vec(&mut buffers.types, elem_cap);
            buffers.keys.state = KeyTableState::Whole;
            clear_and_shrink_vec(&mut buffers.keys.classes, elem_cap);
            clear_and_shrink_vec(&mut buffers.keys.pending, aux_cap);
            buffers.shapes.state = KeyTableState::Whole;
            clear_and_shrink_vec(&mut buffers.shapes.classes, elem_cap);
            clear_and_shrink_vec(&mut buffers.shapes.pending, aux_cap);
            clear_and_shrink_vec(&mut buffers.owned, aux_cap);
            clear_and_shrink_vec(&mut buffers.annotations.class, elem_cap);
            clear_and_shrink_vec(&mut buffers.annotations.bodies, aux_cap);
            clear_and_shrink_vec(&mut buffers.annotations.excluded, elem_cap);
            clear_and_shrink_vec(&mut buffers.annotations.nearest, elem_cap);
            clear_and_shrink_vec(&mut buffers.annotations.done, elem_cap);
            clear_and_shrink_vec(&mut buffers.annotations.chain, aux_cap);
            clear_and_shrink_vec(&mut buffers.annotations.clauses, aux_cap);
            clear_and_shrink_vec(&mut buffers.positions.0, aux_cap);
            clear_and_shrink_vec(&mut buffers.open_regions, aux_cap);
            clear_and_shrink_vec(&mut buffers.format_parses, aux_cap);

            let model = &mut scratch.file.model;
            let model_oversized = model.names.entries.capacity() > SOFT_CAP_ELEMENTS
                || model.names.texts.0.capacity() > SOFT_CAP_MODEL_TEXT_BYTES
                || model.names.slots.capacity() > SOFT_CAP_ELEMENTS
                || model.lexical.scope_of.capacity() > SOFT_CAP_ELEMENTS
                || model.schedule.steps.capacity() > SOFT_CAP_ELEMENTS
                || model.flow.events.capacity() > SOFT_CAP_ELEMENTS
                || model.words.get_mut().names.0.capacity() > SOFT_CAP_ELEMENTS
                || model.qualified_path.get_mut().0.capacity() > SOFT_CAP_TEXT_BYTES;
            if model_oversized {
                let declared = std::mem::take(&mut model.words.get_mut().fixed.declared);
                *model = SemanticModel::default();
                model.words.get_mut().fixed.declared = declared;
            }
        };
        Self::Storage::from((self.clone(), PythonWalkScratch::default(), clear))
    }
    fn measure_reset(&self) -> impl ResetGuardServicePort + '_ {
        let (observer, point) = &self.policy;
        BuffersService {
            policy: (observer, observer.enter(*point)),
            state: (),
            reset: (),
        }
    }
}

impl<I: Instruments> ResetGuardServicePort for BuffersService<(&'_ I, I::Start)> {
    fn finish(self) {
        let (observer, start) = self.policy;
        observer.leave(start, &[]);
    }
}
impl<P: BuffersServicePort, B, R> From<(P, B, R)> for BuffersService<P, B, R> {
    fn from((policy, state, reset): (P, B, R)) -> Self {
        Self {
            policy,
            state,
            reset,
        }
    }
}
impl<I, B, R> AsMut<B> for BuffersService<I, B, R> {
    fn as_mut(&mut self) -> &mut B {
        &mut self.state
    }
}
impl<I: BuffersServicePort, B: Send + 'static, R: Fn(&mut B) + Send + 'static>
    WalkScratchServicePort for BuffersService<I, B, R>
{
    fn reset_after_file(&mut self) {
        let guard = self.policy.measure_reset();
        (self.reset)(&mut self.state);
        guard.finish();
    }
}

/// Maximum per-element vector capacity retained in `PythonWalkScratch` across files.
const SOFT_CAP_ELEMENTS: usize = 16_384;

/// Maximum auxiliary vector capacity retained in `PythonWalkScratch` across files.
const SOFT_CAP_AUX: usize = 2_048;

/// Maximum string/path scratch capacity retained in `PythonWalkScratch` across files (`16 KiB`).
const SOFT_CAP_TEXT_BYTES: usize = 16 * 1024;

/// Maximum interned name text byte capacity retained in `SemanticModel` across files (`64 KiB`).
const SOFT_CAP_MODEL_TEXT_BYTES: usize = 64 * 1024;

/// Clears `vec` and shrinks it back to `cap` when oversized.
#[inline]
fn clear_and_shrink_vec<T>(vec: &mut Vec<T>, cap: Count) {
    let limit = usize::from(cap);
    vec.clear();
    if vec.capacity() > limit {
        vec.shrink_to(limit);
    }
}
