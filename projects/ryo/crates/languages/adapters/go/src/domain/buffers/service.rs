//! Measure reset work on the same kit as the reader that owns the buffers.

use super::interface::BuffersServicePort;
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
    fn measure_reset(&self) -> impl Drop + '_ {
        let (observer, point) = &self.policy;
        observer.span(*point)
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
        let _span = self.policy.measure_reset();
        (self.reset)(&mut self.state);
    }
}
