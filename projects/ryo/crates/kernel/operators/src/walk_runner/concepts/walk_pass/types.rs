//! Passive inputs and reusable per-worker scratch state for `walk_pass`.

use super::service::lines::SpatialSetCache;
use crate::direct_match::concepts::screener::types::ScreenerScratch;
use crate::direct_match::concepts::token_roots::interface::{TokenRootHit, TokenRootsScratch};
use crate::direct_match::schema::{ClauseId, DirectProgram, SourceBytes};
use ryo_language::walk::concepts::syntax_tree::schema::{KindMask, SyntaxToken};
use ryo_language::{ByteSpan, Count, Flag, KindBits};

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

/// Per-pass borrowed inputs for one preorder or lexical pass over a file.
#[derive(Debug)]
pub struct WalkPassInput<'a, 'p, O> {
    /// Compiled pack program.
    pub program: &'a DirectProgram,
    /// Raw UTF-8 source bytes.
    pub source: SourceBytes<'a>,
    /// Monomorphized zero-cost execution observer (`QuietObserver` or `ProfiledObserver`).
    pub observer: &'p mut O,
}

/// Whether `MatcherSession::begin_node` has already been invoked on the current node.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum PassNodeSession {
    /// `begin_node` has not yet been called for the current node.
    Idle,
    /// `begin_node` has already been called for the current node.
    Begun,
}

/// Reusable per-worker scratch buffers owned outside stateless [`super::interface::WalkPassServicePort`].
pub struct WalkPassScratch {
    /// Reusable screener worker scratch.
    pub(super) screener: ScreenerScratch,
    /// Reusable token-roots worker scratch.
    pub(super) token_roots: TokenRootsScratch,
    /// Reusable per-file line-start byte offset cache.
    pub(super) line_starts: Vec<Count>,
    /// Reusable candidate clause buffer populated by trie dispatch.
    pub(super) candidates: Vec<ClauseId>,
    /// Reusable active line-clause buffer populated once per pass.
    pub(super) active_lines: Vec<ClauseId>,
    /// Reusable incremental O(1) per-`KindBits` ancestor counts persisted across files.
    pub(super) anc_kind_counts: Vec<u32>,
    /// Reusable collected AST spans used for line spatial filtering across files.
    pub(super) spatial_spans: Vec<SpatialSpan>,
    /// Reusable per-file line tokens buffer avoiding per-file `Vec<SyntaxToken>` allocations.
    pub(super) line_tokens: Vec<SyntaxToken>,
    /// Reusable live regex chunk indices for `line_dispatch`.
    pub(super) line_live_cur: Vec<usize>,
    /// Reusable live regex chunk indices for `line_prev_dispatch`.
    pub(super) line_live_prev: Vec<usize>,
    /// Reusable live regex chunk indices for `line_next_dispatch`.
    pub(super) line_live_next: Vec<usize>,
    /// Reusable lifetime-free token-root hit buffer persisted across files on this worker.
    pub(super) token_hits: Vec<TokenRootHit>,
    /// Reusable spatial containment CSR cache avoiding per-file spatial allocation churn.
    pub(super) spatial_cache: SpatialSetCache,
    /// Reusable lexical token buffer for `LexicalWalk` descendant token axes.
    pub(super) lexical_tokens: Vec<SyntaxToken>,
}

impl std::fmt::Debug for WalkPassScratch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WalkPassScratch").finish_non_exhaustive()
    }
}

impl WalkPassScratch {
    /// Allocate fresh reusable per-worker walk-pass scratch buffers.
    #[must_use]
    pub fn new(screener: ScreenerScratch, token_roots: TokenRootsScratch) -> Self {
        Self {
            screener,
            token_roots,
            line_starts: Vec::new(),
            candidates: Vec::with_capacity(16),
            active_lines: Vec::new(),
            anc_kind_counts: Vec::new(),
            spatial_spans: Vec::new(),
            line_tokens: Vec::new(),
            line_live_cur: Vec::new(),
            line_live_prev: Vec::new(),
            line_live_next: Vec::new(),
            token_hits: Vec::new(),
            spatial_cache: SpatialSetCache::empty(),
            lexical_tokens: Vec::new(),
        }
    }
}
