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
