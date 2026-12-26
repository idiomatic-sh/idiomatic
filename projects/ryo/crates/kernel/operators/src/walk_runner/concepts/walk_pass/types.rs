//! Passive inputs and scratch state for `walk_pass`.

use crate::direct_match::schema::{DirectProgram, MatcherBreakdown, Nanos, SourceBytes};
use crate::walk_runner::types::WalkProfile;
use ryo_language::walk::concepts::syntax_tree::schema::KindMask;
use ryo_language::{ByteSpan, Flag, KindBits};

/// One AST node's kind and source byte span collected for line spatial filtering.
#[derive(Clone, Copy, Debug)]
pub(super) struct SpatialSpan {
    pub(super) kind: KindBits,
    pub(super) span: ByteSpan,
}

/// Active AST-kind mask and enablement flag for line spatial filtering.
pub(super) struct SpatialMask {
    pub(super) mask: KindMask,
    pub(super) active: Flag,
}

/// Per-pass borrowed inputs for one preorder walk over a syntax tree.
#[derive(Debug)]
pub struct WalkPassInput<'a, 'p> {
    /// Compiled pack program.
    pub program: &'a DirectProgram,
    /// Raw UTF-8 source bytes.
    pub source: SourceBytes<'a>,
    /// Optional granular profiling accumulator.
    pub profile: &'p mut WalkProfile<'a>,
}

/// Whether `MatcherSession::begin_node` has already been invoked on the current node.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum PassNodeSession {
    Idle,
    Begun,
}

/// Optional nanosecond timestamp captured only when `WalkProfile::Profiled` is active.
#[derive(Clone, Copy)]
pub(super) enum PassStamp {
    Unobserved,
    Recorded(Nanos),
}

/// Per-node matcher timing state active only when `WalkProfile::Profiled` is active.
pub(super) enum PassClock {
    Unobserved,
    Recorded(MatcherBreakdown),
}
