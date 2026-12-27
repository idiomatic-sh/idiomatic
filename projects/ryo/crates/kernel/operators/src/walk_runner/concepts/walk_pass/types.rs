//! Passive inputs and scratch state for `walk_pass`.

use crate::direct_match::schema::{DirectProgram, MatcherBreakdown, Nanos, SourceBytes};
use crate::walk_runner::types::WalkProfile;
use ryo_language::walk::concepts::syntax_tree::schema::KindMask;
use ryo_language::{ByteSpan, Flag, KindBits};

/// One AST node's kind and source byte span collected for line spatial filtering.
#[derive(Clone, Copy, Debug)]
pub(super) struct SpatialSpan {
    /// Syntax kind of the collected node.
    pub(super) kind: KindBits,
    /// Source byte span of the collected node.
    pub(super) span: ByteSpan,
}

/// Active AST-kind mask and enablement flag for line spatial filtering.
pub(super) struct SpatialMask {
    /// Mask of syntax kinds whose spans must be collected during the preorder walk.
    pub(super) mask: KindMask,
    /// Raised when at least one active line clause applies a spatial filter.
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
    /// `begin_node` has not yet been called for the current node.
    Idle,
    /// `begin_node` has already been called for the current node.
    Begun,
}

/// Optional nanosecond timestamp captured only when `WalkProfile::Profiled` is active.
#[derive(Clone, Copy)]
pub(super) enum PassStamp {
    /// No timestamp was recorded (quiet mode).
    Unobserved,
    /// Nanosecond start timestamp recorded in profiled mode.
    Recorded(Nanos),
}

/// Per-node matcher timing state active only when `WalkProfile::Profiled` is active.
pub(super) enum PassClock {
    /// Matcher breakdown timing is disabled (quiet mode).
    Unobserved,
    /// Matcher breakdown accumulator active in profiled mode.
    Recorded(MatcherBreakdown),
}
