//! Constants for the per-file witness evaluator and 4096-slot tagged pattern cache.

/// Fixed slot count of the per-worker tagged pattern cache (power of two).
pub(crate) const TAG_CACHE_SLOTS: usize = 4096_usize;

/// Bitmask converting a hash into a slot index within [`TAG_CACHE_SLOTS`].
pub(crate) const TAG_CACHE_MASK: usize = TAG_CACHE_SLOTS - 1_usize;

/// Sentinel scope tag marking an empty cache slot or an unsupported scope.
pub(crate) const UNSUPPORTED_SCOPE: u64 = u64::MAX;

/// Mixing multiplier applied to the predicate index in the tagged cache hash.
pub(crate) const PREDICATE_HASH_MUL: usize = 0x9e37_79b9_usize;

/// Mixing multiplier applied to the scope tag in the tagged cache hash.
pub(crate) const SCOPE_HASH_MUL: usize = 0x85eb_ca6b_usize;

/// Sentinel head index indicating the end of a literal-position linked list.
pub(crate) const LITERAL_LIST_END: u32 = u32::MAX;

/// Number of node positions packed into one bitset word.
pub(crate) const BITS_PER_WORD: usize = 64_usize;

/// Safe upper bound for dense fact-key bitmask positions before falling back to `Unconstrained`.
pub(crate) const MAX_FACT_BITMASK_KEY: u32 = 65_536_u32;

/// Soft capacity retained in `LazyFactIndex::columns` between files.
pub(crate) const SOFT_CAP_FACT_COLUMNS: usize = 32_usize;

/// Soft capacity retained in `LiteralPosIndex::heads` between files.
pub(crate) const SOFT_CAP_LITERAL_HEADS: usize = 4_096_usize;

/// Soft capacity retained in `LiteralPosIndex::previous` between files.
pub(crate) const SOFT_CAP_LITERAL_PREVIOUS: usize = 16_384_usize;

/// Soft capacity retained in `DistinctWordScan::unique` between files.
pub(crate) const SOFT_CAP_DISTINCT_UNIQUE: usize = 4_096_usize;

/// Soft word capacity retained in `DistinctWordScan::seen` (`256 × 64 = 16384` bits).
pub(crate) const SOFT_CAP_DISTINCT_SEEN_WORDS: usize = 256_usize;

/// Soft capacity retained in `WitnessEvalState::active_bindings` between files.
pub(crate) const SOFT_CAP_ACTIVE_BINDINGS: usize = 512_usize;

/// Soft capacity retained in per-file clause scratch sets (`present_fields`, `deferred_excluded`).
pub(crate) const SOFT_CAP_CLAUSE_SCRATCH: usize = 256_usize;

/// Soft capacity retained in `ScreenScratch::{absent, exact}` maps between files.
pub(crate) const SOFT_CAP_VERDICT_MAPS: usize = 64_usize;

/// Safe upper bound for dense `TextId` deduplication bitsets in `LazyFactWordCache` (128 KiB cap).
pub(crate) const MAX_FACT_WORD_BITSET_ID: u32 = 1_048_576_u32;

/// Inline literal union capacity.
pub(super) const INLINE_LITERAL_IDS: usize = 16_usize;
