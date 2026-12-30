//! Capacity retention bounds and streaming flush thresholds for `walk_pass`.

/// Bounded `HitSlab` hit count threshold triggering an immediate streaming flush to `Evaluator`.
pub(super) const HIT_SLAB_FLUSH_THRESHOLD: usize = 16_384;
/// Retained `HitSlab::headers` capacity between streaming chunks on a mega-hit file.
pub(super) const HIT_SLAB_FLUSH_HEADERS_CAP: usize = 16_384;
/// Retained `HitSlab::bindings` capacity between streaming chunks on a mega-hit file.
pub(super) const HIT_SLAB_FLUSH_BINDINGS_CAP: usize = 32_768;
/// Retained `HitSlab::anc_counts` capacity between streaming chunks on a mega-hit file.
pub(super) const HIT_SLAB_FLUSH_ANC_CAP: usize = 16_384;

/// Maximum retained capacity for reusable line-start offsets across files.
pub(super) const LINE_STARTS_RETAIN_CAP: usize = 8_192;
/// Maximum retained capacity for the active preorder ancestor stack.
pub(super) const ANCESTORS_RETAIN_CAP: usize = 64;
/// Maximum retained capacity for the incremental per-`KindBits` ancestor counter table.
pub(super) const ANC_KIND_COUNTS_RETAIN_CAP: usize = 512;
/// Maximum retained capacity for collected spatial spans per pass.
pub(super) const SPATIAL_SPANS_RETAIN_CAP: usize = 16_384;
/// Maximum retained capacity for active line-clause lists across files.
pub(super) const ACTIVE_LINES_RETAIN_CAP: usize = 64;
/// Maximum retained capacity for reusable per-file line tokens across files.
pub(super) const LINE_TOKENS_RETAIN_CAP: usize = 32_768;
/// Maximum retained capacity for reusable line-bucket live chunk indices across files.
pub(super) const LINE_LIVE_CHUNKS_RETAIN_CAP: usize = 64;
/// Maximum retained capacity for reusable lifetime-free token-root hits across files.
pub(super) const TOKEN_HITS_RETAIN_CAP: usize = 8_192;
/// Maximum retained capacity for reusable lexical token buffers across files.
pub(super) const LEXICAL_TOKENS_RETAIN_CAP: usize = 16_384;
/// Maximum retained capacity for reusable candidate-clause buffers across passes.
pub(super) const CANDIDATES_RETAIN_CAP: usize = 64;
/// Maximum retained capacity for reusable DAG-resume buffers across passes.
pub(super) const DAG_RESUMES_RETAIN_CAP: usize = 64;
/// Maximum retained capacity for indexed binding-root node buffers across passes.
pub(super) const BINDING_NODES_RETAIN_CAP: usize = 1_024;
/// Maximum retained capacity for indexed binding-root group slices across passes.
pub(super) const BINDING_GROUPS_RETAIN_CAP: usize = 32;
/// Maximum retained capacity for the scoped-guard unwind stack across files.
pub(super) const GUARD_UNDO_RETAIN_CAP: usize = 64;
/// Maximum retained capacity for reusable CSR spatial span buffers across files.
pub(super) const SPATIAL_CSR_RETAIN_CAP: usize = 4_096;
/// Maximum retained capacity for reusable `SpatialSetCache` slots across files.
pub(super) const SPATIAL_SETS_RETAIN_CAP: usize = 128;

/// Maximum retained capacity for reusable lexical VM register files across files.
pub(super) const LEX_REGS_RETAIN_CAP: usize = 64;
/// Maximum retained capacity for reusable lexical VM binding stacks across files.
pub(super) const LEX_BINDINGS_RETAIN_CAP: usize = 64;
/// Maximum retained capacity for reusable lexical VM tuple encoding buffers across files.
pub(super) const LEX_TUPLE_BUF_RETAIN_CAP: usize = 1_024;
/// Maximum retained capacity for reusable lexical VM frame stacks across files.
pub(super) const LEX_FRAMES_RETAIN_CAP: usize = 64;
/// Maximum retained capacity for reusable lexical VM descendant token buffers across files.
pub(super) const LEX_FRAME_TOKS_RETAIN_CAP: usize = 4_096;
/// Maximum retained capacity for reusable lexical VM regex capture span buffers across files.
pub(super) const LEX_GROUP_SPANS_RETAIN_CAP: usize = 256;
/// Maximum retained capacity for reusable lexical VM slot lookup tables across files.
pub(super) const LEX_SLOT_POS_RETAIN_CAP: usize = 64;
/// Maximum retained capacity for reusable lexical direct token-root entries across files.
pub(super) const LEX_DIRECT_ENTRIES_RETAIN_CAP: usize = 64;
/// Maximum retained capacity for reusable lexical direct token buffers across files.
pub(super) const LEX_DIRECT_TOKS_RETAIN_CAP: usize = 16_384;
/// Maximum retained capacity for reusable pending lexical clause queue across files.
pub(super) const LEX_PENDING_RETAIN_CAP: usize = 256;
/// Maximum retained capacity for recycled lexical hit headers across files.
pub(super) const LEX_HIT_HEADERS_RETAIN_CAP: usize = 2_048;
/// Maximum retained capacity for recycled lexical hit bindings across files.
pub(super) const LEX_HIT_BINDINGS_RETAIN_CAP: usize = 4_096;
/// Maximum retained capacity for recycled lexical hit ancestor counts across files.
pub(super) const LEX_HIT_ANC_RETAIN_CAP: usize = 2_048;
