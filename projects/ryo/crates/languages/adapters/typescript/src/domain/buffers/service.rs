//! Restore empty data and release oversized buffers between file visits.
use super::constants::{SOFT_CAP_PATTERNS, SOFT_CAP_TEXT_BYTES, SOFT_CAP_WALK_ITEMS};
use super::interface::BuffersServicePort;
use super::types::TypeScriptBuffers;
use crate::domain::file_view::types::WalkBuffers;
use ryo_language::walk::concepts::walk_provider::interface::WalkScratchServicePort;
use ryo_language::{Count, CountName, Instruments, MeasurementCount, PointName};
/// Reset policy with storage and parser release bound at worker admission.
#[derive(Clone)]
pub(super) struct BuffersService<I, B = (), R = ()> {
    /// Recorder or shared policy.
    policy: I,
    /// Reader-local buffers.
    storage: B,
    /// OXC release operation or a test parser's equivalent.
    release: R,
}
impl<I: Instruments> BuffersService<I> {
    /// Capture the observer once.
    pub(super) const fn new(instruments: I) -> Self {
        Self {
            policy: instruments,
            storage: (),
            release: (),
        }
    }
}
impl<I: Instruments> BuffersServicePort for BuffersService<I> {
    type Instruments = I;
    type Storage<P: Send + 'static> = BuffersService<Self, TypeScriptBuffers<P>, fn(&mut P)>;
    fn instruments(&self) -> &Self::Instruments {
        &self.policy
    }
}
impl<I: BuffersServicePort, B, R> From<(I, B, R)> for BuffersService<I, B, R> {
    fn from((policy, storage, release): (I, B, R)) -> Self {
        Self {
            policy,
            storage,
            release,
        }
    }
}
impl<I, B, R> AsMut<B> for BuffersService<I, B, R> {
    fn as_mut(&mut self) -> &mut B {
        &mut self.storage
    }
}
/// Shrink an already-cleared `Vec` back to `cap` only when its capacity exceeds `cap`.
#[inline]
fn shrink_vec<T>(vec: &mut Vec<T>, cap: Count) {
    let limit = usize::from(cap);
    if vec.capacity() > limit {
        vec.shrink_to(limit);
    }
}

/// Clears per-file syntax walk buffers and shrinks any buffer that grew past its soft cap.
fn clear_and_shrink_walk_buffers(buffers: &mut WalkBuffers) {
    let items_cap = Count::from(SOFT_CAP_WALK_ITEMS);
    let patterns_cap = Count::from(SOFT_CAP_PATTERNS);
    buffers.semantics.references.clear();
    shrink_vec(&mut buffers.semantics.references, items_cap);
    buffers.semantics.redeclarations.clear();
    shrink_vec(&mut buffers.semantics.redeclarations, items_cap);
    buffers.semantics.diagnostics.clear();
    shrink_vec(&mut buffers.semantics.diagnostics, patterns_cap);
    buffers.flow.blocks.clear();
    shrink_vec(&mut buffers.flow.blocks, items_cap);
    buffers.flow.edges.clear();
    shrink_vec(&mut buffers.flow.edges, items_cap);
    buffers.flow.steps.clear();
    shrink_vec(&mut buffers.flow.steps, items_cap);
    buffers.flow.members.clear();
    shrink_vec(&mut buffers.flow.members, items_cap);
    buffers.patterns.carriers.clear();
    shrink_vec(&mut buffers.patterns.carriers, patterns_cap);
    buffers.patterns.elements.clear();
    shrink_vec(&mut buffers.patterns.elements, items_cap);
    buffers.decoded.texts.0.clear();
    if buffers.decoded.texts.0.capacity() > SOFT_CAP_TEXT_BYTES {
        buffers.decoded.texts.0.shrink_to(SOFT_CAP_TEXT_BYTES);
    }
    buffers.decoded.places.clear();
    shrink_vec(&mut buffers.decoded.places, items_cap);
    buffers.sibling_pieces.clear();
    shrink_vec(&mut buffers.sibling_pieces, items_cap);
    buffers.open_nodes.clear();
    shrink_vec(&mut buffers.open_nodes, items_cap);
    buffers.sibling_kinds.clear();
    shrink_vec(&mut buffers.sibling_kinds, items_cap);
    buffers.sibling_starts.clear();
    shrink_vec(&mut buffers.sibling_starts, items_cap);
    buffers.sibling_ends.clear();
    shrink_vec(&mut buffers.sibling_ends, items_cap);
}

impl<I: BuffersServicePort, P: Send + 'static, R: Fn(&mut P) + Send + 'static>
    WalkScratchServicePort for BuffersService<I, TypeScriptBuffers<P>, R>
{
    fn reset_after_file(&mut self) {
        let observer = self.policy.instruments();
        let start = observer.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(BuffersService.reset_after_file)
        )));
        let decoded = self.storage.parser.walk.decoded.places.len();

        let buffers = &mut self.storage;
        // The walk releases model indexes while it still has the active worker.
        buffers.blocks.0.clear();
        shrink_vec(&mut buffers.blocks.0, Count::from(SOFT_CAP_WALK_ITEMS));
        buffers.script.0.clear();
        shrink_vec(&mut buffers.script.0, Count::from(SOFT_CAP_TEXT_BYTES));
        clear_and_shrink_walk_buffers(&mut buffers.parser.walk);
        (self.release)(&mut buffers.parser.projection);
        observer.leave(
            start,
            &[
                MeasurementCount {
                    name: CountName::from(stringify!(decoded_spans)),
                    value: u64::try_from(decoded).unwrap_or(u64::MAX).into(),
                },
                MeasurementCount {
                    name: CountName::from(stringify!(remaining_decoded_spans)),
                    value: u64::try_from(buffers.parser.walk.decoded.places.len())
                        .unwrap_or(u64::MAX)
                        .into(),
                },
                MeasurementCount {
                    name: CountName::from(stringify!(remaining_decoded_bytes)),
                    value: u64::try_from(buffers.parser.walk.decoded.texts.0.len())
                        .unwrap_or(u64::MAX)
                        .into(),
                },
            ],
        );
    }
}
