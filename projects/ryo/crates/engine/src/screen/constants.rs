//! Wire-name byte-slice constants for screen measuring points, counts, and per-binding outcomes.

/// Wire name for owner-side screen preparation (`ScreenService::prepare_screens`).
pub(crate) const POINT_PREPARE_SCREENS: &[u8] = b"screen.prepare_screens";

/// Wire name for live-root discovery during preparation.
pub(crate) const POINT_PREPARE_LIVE: &[u8] = b"screen.prepare.live";

/// Wire name for exact certificate finalization during preparation.
pub(crate) const POINT_PREPARE_PROOF: &[u8] = b"screen.prepare.proof";

/// Wire name for rows-and-skips demand collection (`asked_first` and `tree_needs`).
pub(crate) const POINT_PREPARE_ROWS_AND_SKIPS: &[u8] = b"screen.prepare.rows_and_skips";

/// Wire name for witness root compilation during preparation.
pub(crate) const POINT_PREPARE_ROOTS: &[u8] = b"screen.prepare.roots";

/// Wire name for witness test-pricing arrangement (`CostServicePort::arrange`).
pub(crate) const POINT_PREPARE_ARRANGE: &[u8] = b"screen.prepare.arrange";

/// Wire name for content-clause requirement derivation during preparation.
pub(crate) const POINT_PREPARE_BIND_CLAUSES: &[u8] = b"screen.prepare.bind_clauses";

/// Wire name for content-clause atom interning during preparation.
pub(crate) const POINT_PREPARE_BIND_ATOMS: &[u8] = b"screen.prepare.bind_atoms";

/// Wire name for the per-file contents pass (`ClausesService::contents`).
pub(crate) const POINT_SCREEN_CONTENTS: &[u8] = b"screen.screen.contents";

/// Wire name for populating file projections during contents screening.
pub(crate) const POINT_CONTENTS_POPULATE: &[u8] = b"screen.contents.populate";

/// Wire name for the per-file witness checks pass (`WitnessRunService::checks`).
pub(crate) const POINT_SCREEN_CHECKS: &[u8] = b"screen.screen.checks";

/// Wire name for row-guard evaluation during checks.
pub(crate) const POINT_CHECKS_ROW_GUARDS: &[u8] = b"screen.checks.row_guards";

/// Wire name for witness expression evaluation during checks.
pub(crate) const POINT_CHECKS_WITNESS: &[u8] = b"screen.checks.witness";

/// Wire name for exact certificate evaluation during checks.
pub(crate) const POINT_CHECKS_EXACT: &[u8] = b"screen.checks.exact";

/// Wire name for input binding or rule count.
pub(crate) const COUNT_ROWS_IN: &[u8] = b"rows_in";

/// Wire name for surviving binding or prepared rule count.
pub(crate) const COUNT_ROWS_OUT: &[u8] = b"rows_out";

/// Wire name for the `Run` per-binding verdict outcome.
pub(crate) const OUTCOME_RUN: &[u8] = b"run";

/// Wire name for the `Absent` per-binding verdict outcome.
pub(crate) const OUTCOME_ABSENT: &[u8] = b"absent";

/// Wire name for the `Skip` per-binding verdict outcome.
pub(crate) const OUTCOME_SKIP: &[u8] = b"skip";

/// Wire name for the `ExactCandidate` per-binding verdict outcome.
pub(crate) const OUTCOME_EXACT_CANDIDATE: &[u8] = b"exact_candidate";

/// Wire name for the `DeferredEmpty` per-binding verdict outcome.
pub(crate) const OUTCOME_DEFERRED_EMPTY: &[u8] = b"deferred_empty";

/// Canonical UTF-8 bytes spelling a true `CellKind::Flag` literal.
pub(crate) const FLAG_TRUE_BYTES: &[u8] = b"true";

/// Canonical UTF-8 bytes spelling a false `CellKind::Flag` literal.
pub(crate) const FLAG_FALSE_BYTES: &[u8] = b"false";

/// Empty byte slice constant used for absent-text comparisons without inline byte-string literals.
pub(crate) const EMPTY_BYTES: &[u8] = b"";

/// Reachability compaction after scheduling.
pub(crate) const POINT_PREPARE_COMPACT: &[u8] = b"screen.prepare.compact";
/// Compile or retrieve a compiled pattern.
pub(crate) const POINT_PREPARE_PATTERN: &[u8] = b"screen.prepare.pattern";

/// Match a pattern against words in one fact column.
pub(crate) const POINT_CHECKS_FACT_WORDS: &[u8] = b"screen.checks.fact_words";

/// Number of rules grouped into each lazily allocated `ScreenRequirements` page.
pub(crate) const REQUIREMENT_PAGE_RULES: usize = 64_usize;

/// Number of dense rule pages in `ScreenRequirements`, covering rule ordinals `0..4096` in O(1).
pub(crate) const REQUIREMENT_RULE_PAGES: usize = 64_usize;

/// Inline per-rule target language slots before falling back to sparse overflow storage.
pub(crate) const REQUIREMENT_LANGUAGE_SLOTS: usize = 16_usize;

/// Radix fan-out per node in wait-free requirement overflow tries (`2^4 = 16`).
pub(crate) const OVERFLOW_RADIX_SLOTS: usize = 16_usize;

/// Bit shift per radix nibble in wait-free requirement overflow tries.
pub(crate) const OVERFLOW_RADIX_BITS: u32 = 4_u32;

/// Low-nibble mask selecting one slot inside a radix-16 overflow node.
pub(crate) const OVERFLOW_RADIX_MASK: u32 = 0xF_u32;
