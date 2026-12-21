//! Wire-name byte-slice constants for per-file scanning measuring points, counts, outcomes,
//! engine filesystem relation spellings, and diagnostic text constants.

/// Wire name for worker opening.
pub(crate) const POINT_EXECUTE_OPEN: &[u8] = b"execute.open";

/// Wire name for host table population during worker open.
pub(crate) const POINT_EXECUTE_OPEN_HOST_TABLES: &[u8] = b"execute.open.host_tables";

/// Wire name for seeding worker dictionaries during open.
pub(crate) const POINT_EXECUTE_OPEN_SEEDED: &[u8] = b"execute.open.seeded";

/// Wire name for tree scratch initialization during open.
pub(crate) const POINT_EXECUTE_OPEN_TREE: &[u8] = b"execute.open.tree";

/// Wire name for owner-side shared call preparation.
pub(crate) const POINT_EXECUTE_SHARE: &[u8] = b"execute.share";

/// Wire name for scanning one file.
pub(crate) const POINT_EXECUTE_SCAN: &[u8] = b"execute.scan";

/// Wire name for binding programs and screens per compatible load and target.
pub(crate) const POINT_EXECUTE_SCAN_BIND: &[u8] = b"execute.scan.bind";

/// Wire name for computing per-file selection demand.
pub(crate) const POINT_EXECUTE_SCAN_DEMAND: &[u8] = b"execute.scan.demand";

/// Wire name for lending and reading the file walk.
pub(crate) const POINT_EXECUTE_SCAN_READ_PARSE: &[u8] = b"execute.scan.read_parse";

/// Wire name for the pre-fill contents screening pass.
pub(crate) const POINT_EXECUTE_SCAN_CONTENTS: &[u8] = b"execute.scan.contents";

/// Wire name for up-front fact filling between screening passes.
pub(crate) const POINT_EXECUTE_SCAN_FILL: &[u8] = b"execute.scan.fill";

/// Wire name for the post-fill witness checks screening pass.
pub(crate) const POINT_EXECUTE_SCAN_CHECKS: &[u8] = b"execute.scan.checks";

/// Wire name for certified exact-candidate answer publication.
pub(crate) const POINT_EXECUTE_SCAN_PUBLISH: &[u8] = b"execute.scan.publish";

/// Wire name for reading language-declared named relations.
pub(crate) const POINT_EXECUTE_SCAN_NAMED: &[u8] = b"execute.scan.named";

/// Wire name for the outer per-file rule evaluation window.
pub(crate) const POINT_EXECUTE_SCAN_EVALUATION: &[u8] = b"execute.scan.evaluation";

/// Wire name for populating selected project layouts during the visit.
pub(crate) const POINT_EXECUTE_SCAN_PROJECT_TABLES: &[u8] = b"execute.scan.project_tables";

/// Wire name for clearing per-file symbol buffers at file boundary.
pub(crate) const POINT_EXECUTE_SCAN_CLEAR: &[u8] = b"execute.scan.clear";

/// Wire name for resetting the line locator between files.
pub(crate) const POINT_EXECUTE_SCAN_NEXT_FILE: &[u8] = b"execute.scan.next_file";

/// Wire name for preparing a rule's evaluation frame.
pub(crate) const POINT_EXECUTE_RULE_FRAME: &[u8] = b"execute.rule.frame";

/// Wire name for collecting a rule's partial coverage.
pub(crate) const POINT_EXECUTE_RULE_COVERAGE: &[u8] = b"execute.rule.coverage";

/// Wire name for evaluating one rule on one file.
pub(crate) const POINT_EXECUTE_RULE_EVALUATE: &[u8] = b"execute.rule.evaluate";

/// Wire name for carrying one cut rule's crossing blocks.
pub(crate) const POINT_EXECUTE_RULE_CARRY: &[u8] = b"execute.rule.carry";

/// Wire name for gathering one crossing step's rows.
pub(crate) const POINT_EXECUTE_CARRY_GATHER: &[u8] = b"execute.carry.gather";

/// Wire name for locating published finding rows on lines and columns.
pub(crate) const POINT_EXECUTE_RULE_LOCATE: &[u8] = b"execute.rule.locate";

/// Wire name for worker closing and scratch release.
pub(crate) const POINT_EXECUTE_CLOSE: &[u8] = b"execute.close";

/// Wire name for input measurement count.
pub(crate) const COUNT_ROWS_IN: &[u8] = b"rows_in";

/// Wire name for output measurement count.
pub(crate) const COUNT_ROWS_OUT: &[u8] = b"rows_out";

/// Wire name for skipped rules outcome.
pub(crate) const WIRE_OUTCOME_SKIPPED: &[u8] = b"skipped";

/// Wire name for certified rules outcome.
pub(crate) const WIRE_OUTCOME_CERTIFIED: &[u8] = b"certified";

/// Wire name for productive rules outcome.
pub(crate) const WIRE_OUTCOME_PRODUCTIVE: &[u8] = b"productive";

/// Wire name for empty rules outcome.
pub(crate) const WIRE_OUTCOME_EMPTY: &[u8] = b"empty";

/// Wire name for refused rules outcome.
pub(crate) const WIRE_OUTCOME_REFUSED: &[u8] = b"refused";

/// Sentinel cell word representing a null cell across all table encodings.
pub(crate) const NULL_WORD: u64 = u64::MAX;

/// Empty byte slice returned when a file cell falls outside the run's path table.
pub(crate) const EMPTY_BYTES: &[u8] = &[];

/// Column name bytes for a table's primary node identity column.
pub(crate) const NODE_COL_ID_BYTES: &[u8] = b"id";

/// Column name bytes for an edge table's child node column.
pub(crate) const NODE_COL_CHILD_BYTES: &[u8] = b"child";

/// Diagnostic when a provider returns a mismatched number of named relation answers.
pub(crate) const WRONG_NAMED_TABLE_COUNT: &str =
    "provider returned the wrong number of named tables";

/// Diagnostic when a node cell references a file index outside the run inventory.
pub(crate) const NODE_NO_SOURCE_ORIGIN: &str = "node has no source origin";

/// Diagnostic when a certified finding's file index is outside the run inventory.
pub(crate) const FINDING_NO_SOURCE_ORIGIN: &str = "finding has no source origin";

/// Diagnostic when a file-only render request has no active numbered file.
pub(crate) const NO_NUMBERED_FILE_RENDER: &str = "no numbered file to render from";

/// Column name checked for file-extent validation.
pub(crate) const FILE_COLUMN_NAME: &str = "file";

/// Column name emitted for certified location file column.
pub(crate) const LOCATION_FILE_COLUMN: &str = "file";

/// Column name emitted for certified location span column.
pub(crate) const LOCATION_SPAN_COLUMN: &str = "span";

/// Column name emitted for certified location node column.
pub(crate) const LOCATION_NODE_COLUMN: &str = "id";

/// Provider fault description for an unvisited file cell.
pub(crate) const FAULT_FILE_NOT_VISITED: &str =
    "file column contains a file other than the visited file";

/// Provider fault description for a node belonging to another file.
pub(crate) const FAULT_NODE_OTHER_FILE: &str =
    "node cell refers to a file other than the visited file";

/// Provider fault description for a node position outside the file tree.
pub(crate) const FAULT_NODE_OUTSIDE_TABLE: &str =
    "node position exceeds the file tree element table";

/// Provider fault description for a byte span outside the source bytes.
pub(crate) const FAULT_SPAN_OUTSIDE_FILE: &str = "span offset exceeds the file byte length";

/// Demand refusal message when a binding place is out of range.
pub(crate) const MSG_BINDING_OUT_OF_RANGE: &str = "binding place out of range";

/// Demand refusal message when a target group was not prepared.
pub(crate) const MSG_TARGET_NOT_PREPARED: &str = "target group not prepared";

/// Demand refusal message when a binding is missing from its prepared target group.
pub(crate) const MSG_BINDING_MISSING: &str = "binding missing from target";

/// Soft capacity retained in `ScanScratchCore::position_words` between files (`16384 × 4 B = 64 KiB`).
pub(crate) const SOFT_CAP_POSITION_WORDS: usize = 16_384_usize;

/// Soft capacity retained in `ScanScratchCore::file_field_words` between files.
pub(crate) const SOFT_CAP_FILE_FIELD_WORDS: usize = 1_024_usize;

/// Soft capacity retained in `WordTranslationCache::own_words` between files (`8192 × 4 B = 32 KiB`).
pub(crate) const SOFT_CAP_OWN_WORD_CACHE: usize = 8_192_usize;

/// Soft capacity retained in `WordTranslationCache::base_words` when reset (`16384 × 4 B = 64 KiB`).
pub(crate) const SOFT_CAP_BASE_WORD_CACHE: usize = 16_384_usize;

/// Source byte threshold above which `ScanScratchCore::visit_symbols` is replaced after a file visit
/// so oversized per-file symbol tables are freed immediately without touching small-file reuse.
pub(crate) const LARGE_FILE_SYMBOLS_SHRINK_BYTES: usize = 64 * 1024;

/// Capture relation metadata once for all workers in a scan.
pub(crate) const POINT_EXECUTE_SHARE_CATALOG: &[u8] = b"execute.share.catalog";

/// Index the relations needed before group screening.
pub(crate) const POINT_EXECUTE_SHARE_UPFRONT: &[u8] = b"execute.share.upfront";

/// Register the shared crossing outputs of a split binding.
pub(crate) const POINT_EXECUTE_SHARE_CROSSINGS: &[u8] = b"execute.share.crossings";

/// Group admitted file entries by load and language before screening.
pub(crate) const POINT_EXECUTE_SCAN_GROUP_ENTRIES: &[u8] = b"execute.scan.group_entries";

/// No partial reads were reported when carrying a split rule.
pub(crate) const WIRE_OUTCOME_COMPLETE: &[u8] = b"complete";
/// A split rule returned partial reads alongside its carried frontier.
pub(crate) const WIRE_OUTCOME_PARTIAL: &[u8] = b"partial";

/// No materialized emit table was available for row location.
pub(crate) const WIRE_OUTCOME_NO_TABLE: &[u8] = b"no_table";

/// Release the preceding file tables and reset lazy fill state for this group.
pub(crate) const POINT_EXECUTE_SCAN_RESET_FACTS: &[u8] = b"execute.scan.reset_facts";

/// First use of a worker selection.
pub(crate) const WIRE_OUTCOME_COMPUTED: &[u8] = b"computed";
/// Selection already interned by this worker.
pub(crate) const WIRE_OUTCOME_REUSED: &[u8] = b"reused";

/// Publish one split rule frontier and account for its local answer.
pub(crate) const POINT_EXECUTE_RULE_FRONTIER: &[u8] = b"execute.rule.frontier";

/// Fill one uncached catalog relation from a lent fact source.
pub(crate) const POINT_EXECUTE_FACTS_FILL: &[u8] = b"execute.facts.fill";

/// Optional profiling boundary around a single rule binding.
pub(crate) const POINT_EXECUTE_RULE_BINDING: &[u8] = b"execute.rule.binding";

/// Dense binding index shared by file and coordinator work.
pub(crate) const COUNT_RULE_ORDINAL: &[u8] = b"rule_ordinal";
