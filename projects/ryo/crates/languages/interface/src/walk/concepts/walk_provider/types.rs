//! Storage for walkers that need no scratch.
/// Zero storage for providers without retained parser scratch.
#[derive(Clone, Copy, Debug, Default)]
pub struct EmptyScratchReader;
