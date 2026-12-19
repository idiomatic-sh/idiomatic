//! Bind a fresh language worker with the chosen policy.
use super::interface::BoundWalkServicePort;
use super::types::WalkParts;
use instrumentation::{Instruments, PointName};
/// Worker policy and selected constructors, after the project has been prepared.
pub(super) struct BoundWalkService<I, W, C> {
    /// Registration's shared recorder.
    instruments: I,
    /// Caller-selected roles.
    worker: W,
    /// Selected provider constructors.
    constructors: C,
}

impl<I: Instruments, W, C> BoundWalkService<I, W, C> {
    /// Bind the selected private constructors after project creation.
    pub(super) const fn new(instruments: I, worker: W, constructors: C) -> Self {
        Self {
            instruments,
            worker,
            constructors,
        }
    }
}
impl<I: Instruments, C: Copy, W: Fn(I) -> R, R> BoundWalkServicePort for BoundWalkService<I, W, C> {
    type Roles = R;
    type Constructors = C;
    fn parts(&self) -> WalkParts<R, C> {
        self.instruments.measure_leaf(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(BoundWalkService.parts)
            )),
            || WalkParts {
                roles: (self.worker)(self.instruments.clone()),
                constructors: self.constructors,
            },
        )
    }
}
