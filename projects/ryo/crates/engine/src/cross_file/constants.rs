//! Wire-name byte-slice constants for cross-file measuring points, counts, outcomes, budgets,
//! and diagnostic text constants.

/// Wire name for per-file project population layout construction.
pub(crate) const POINT_PROJECT_POPULATION: &[u8] = b"cross_file.project_population";

/// Wire name for per-rule budget check.
pub(crate) const POINT_BUDGET_CHECK: &[u8] = b"cross_file.budget.check";

/// Wire name for project population file and manifest preparation.
pub(crate) const POINT_POPULATION_FILES: &[u8] = b"cross_file.population.files";

/// Wire name for project population candidate entry gathering.
pub(crate) const POINT_POPULATION_ENTRIES: &[u8] = b"cross_file.population.entries";

/// Wire name for project population entry observation.
pub(crate) const POINT_POPULATION_OBSERVE: &[u8] = b"cross_file.population.observe";

/// Wire name for project population file numbering.
pub(crate) const POINT_POPULATION_NUMBERS: &[u8] = b"cross_file.population.numbers";

/// Wire name for project population provider reads.
pub(crate) const POINT_POPULATION_PROVIDER: &[u8] = b"cross_file.population.provider";

/// Wire name for collecting a validated provider batch into engine rows.
pub(crate) const POINT_POPULATION_COLLECT: &[u8] = b"cross_file.population.collect";

/// Wire name for per-file project table reads during a file visit.
pub(crate) const POINT_POPULATION_FILE_TABLES: &[u8] = b"cross_file.population.file_tables";

/// Wire name for shard handover suffix finalization.
pub(crate) const POINT_RECEIVE: &[u8] = b"cross_file.receive";

/// Wire name for the full coordinator cross-file run.
pub(crate) const POINT_CROSS_FILE: &[u8] = b"cross_file.cross_file";

/// Wire name for joining worker handovers in file order.
pub(crate) const POINT_CARRY_JOIN: &[u8] = b"cross_file.carry.join";

/// Wire name for last-reader reference counting.
pub(crate) const POINT_LAST_READER_COUNT: &[u8] = b"cross_file.last_reader.count";

/// Wire name for delivering joined inputs to a cross-file rule.
pub(crate) const POINT_JOINED_INPUTS: &[u8] = b"cross_file.joined.inputs";

/// Wire name for repeat evaluation memo checks.
pub(crate) const POINT_REPEATS_PRIOR: &[u8] = b"cross_file.repeats.prior";

/// Wire name for numbering a request's inventory in the joined world.
pub(crate) const POINT_JOINED_NUMBER: &[u8] = b"cross_file.joined.number";

/// Wire name for evaluating one cross-file program.
pub(crate) const POINT_EVALUATE_PROGRAM: &[u8] = b"cross_file.evaluate.program";

/// Wire name for binding a request's host tables.
pub(crate) const POINT_EVALUATE_BIND_HOSTED: &[u8] = b"cross_file.evaluate.bind_hosted";

/// Wire name for setting up a cross-file evaluation frame.
pub(crate) const POINT_EVALUATE_SETUP: &[u8] = b"cross_file.evaluate.setup";

/// Wire name for per-node reuse memo hit.
pub(crate) const POINT_EVALUATE_MEMO_HIT: &[u8] = b"cross_file.evaluate.memo_hit";

/// Wire name for per-node reuse memo miss.
pub(crate) const POINT_EVALUATE_MEMO_MISS: &[u8] = b"cross_file.evaluate.memo_miss";

/// Wire name for framing inputs and restricting uncertain partitions.
pub(crate) const POINT_EVALUATE_FRAME: &[u8] = b"cross_file.evaluate.frame";

/// Wire name for publishing cross-file finding rows.
pub(crate) const POINT_EVALUATE_PUBLISH: &[u8] = b"cross_file.evaluate.publish";

/// Wire name for locating cross-file answer rows.
pub(crate) const POINT_LOCATE: &[u8] = b"cross_file.locate";

/// Wire name for releasing a carried table after its last reader.
pub(crate) const POINT_LAST_READER_RELEASE: &[u8] = b"cross_file.last_reader.release";

/// Wire name for spreading cross-file shards.
pub(crate) const POINT_SPREAD: &[u8] = b"cross_file.spread";

/// Wire name for executing one cross-file shard job.
pub(crate) const POINT_SPREAD_JOB: &[u8] = b"cross_file.spread.job";

/// Wire name for sharing the joined dictionary across shards.
pub(crate) const POINT_SHARE: &[u8] = b"cross_file.share";

/// Wire name for advancing a per-file locator to a new file.
pub(crate) const POINT_LOCATE_NEXT_FILE: &[u8] = b"cross_file.locate.next_file";

/// Wire name for input measurement count.
pub(crate) const COUNT_ROWS_IN: &[u8] = b"rows_in";

/// Wire name for output measurement count.
pub(crate) const COUNT_ROWS_OUT: &[u8] = b"rows_out";

/// Wire name for the `fits` budget check outcome.
pub(crate) const WIRE_OUTCOME_FITS: &[u8] = b"fits";

/// Wire name for the `exceeds` budget check outcome.
pub(crate) const WIRE_OUTCOME_EXCEEDS: &[u8] = b"exceeds";

/// Wire name for the `read_error` budget check outcome.
pub(crate) const WIRE_OUTCOME_READ_ERROR: &[u8] = b"read_error";

/// Maximum retained cells permitted for a single repeat memo entry.
pub(crate) const ENTRY_CELL_LIMIT: usize = 4_096;

/// Maximum cumulative retained cells across all repeat memo entries in a session.
pub(crate) const SESSION_CELL_LIMIT: usize = 16_384;

/// Maximum answer rows permitted for a repeat memo entry.
pub(crate) const ANSWER_ROW_LIMIT: usize = 32;

/// Maximum node reuse entries retained per program group.
pub(crate) const REUSE_ENTRY_LIMIT: usize = 512;

/// Maximum cells for a single reusable intermediate node table.
pub(crate) const REUSE_NODE_CELL_LIMIT: usize = 128;

/// Maximum number of retained closed project populations kept in `ClosedPopulations`.
pub(crate) const CLOSED_POPULATION_LIMIT: usize = 64;

/// Maximum retained on-disk source bytes kept per shard in `LocateCache` before FIFO eviction.
pub(crate) const LOCATE_DISK_BYTE_BUDGET: usize = 16_usize * 1024_usize * 1024_usize;

/// Maximum bound host or materialized project tables cached per cross-file shard.
pub(crate) const MAX_SHARD_CACHED_TABLES: usize = 32_usize;

/// Maximum cumulative cell count (`rows * width`) retained across all cached host and project
/// tables in one cross-file shard (`~2 MiB` raw cells), preventing large single-use tables
/// from pinning RAM across unrelated heavy rules.
pub(crate) const MAX_SHARD_CACHED_CELLS: usize = 262_144_usize;

/// Sentinel cell word representing a null cell across all table encodings.
pub(crate) const NULL_WORD: u64 = u64::MAX;

/// Empty byte slice returned for out-of-range file ordinals and source reads in cross-file phase.
pub(crate) const EMPTY_BYTES: &[u8] = &[];

/// Fallback label when formatting missing project population diagnostics.
pub(crate) const PROJECT_RELATION_LABEL: &str = "project";

/// Empty relation name fallback when a relation is absent from a captured catalog snapshot.
pub(crate) const EMPTY_RELATION_NAME: &str = "";

/// Diagnostic emitted for each skipped inventory or syntax-rejected file on a withheld rule.
pub(crate) const MSG_WITHHELD_SKIPPED: &str = "project phase diagnostic emit: named producer is incomplete: every source partition was explicitly skipped";

/// Diagnostic added for an absent listed file read by an uncut `filesystem.file` consumer.
pub(crate) const MSG_ABSENT_FILE: &str =
    "the file is not there: it has no row in the file inventory";

/// Diagnostic prefix when an admitted request path is not in the project inventory.
pub(crate) const MSG_UNDECLARED_PATH_PREFIX: &str = "undeclared path ";

/// Diagnostic when a request admits the same file path more than once.
pub(crate) const MSG_DUPLICATE_ADMITTED_PATH: &str = "duplicate admitted path";

/// Diagnostic prefix when an operator step is unverified in cross-file scope.
pub(crate) const MSG_UNVERIFIED_SCOPE_PREFIX: &str = "project scope is unverified for ";

/// Diagnostic when a language provider's observation receipt differs from the observed input.
pub(crate) const MSG_RECEIPT_DIFFERS: &str = "project observation receipt differs from its input";

/// Diagnostic when a provider emits a file-qualified partial for an out-of-range file index.
pub(crate) const MSG_UNBOUND_PARTIAL_FILE: &str = "unbound partial project file";

/// Diagnostic suffix when a visited path is not found in the sorted project inventory.
pub(crate) const MSG_NOT_IN_INVENTORY_SUFFIX: &str = " is not in the project inventory";

/// Diagnostic prefix when a provider emits a relation not requested for the read.
pub(crate) const MSG_UNREQUESTED_RELATION_PREFIX: &str = "unrequested project relation ";

/// Diagnostic prefix when a project relation row references an out-of-range file id.
pub(crate) const MSG_UNBOUND_PROJECT_FILE_PREFIX: &str = "unbound project file in ";

/// Diagnostic when a required file cut frontier was never dispatched during scanning.
pub(crate) const MSG_MISSING_FRONTIER: &str = "missing file frontier";

/// Diagnostic when a file frontier does not cover every crossing input.
pub(crate) const MSG_INCOMPLETE_FRONTIER: &str = "incomplete file frontier";

/// Diagnostic when a file frontier has not been closed for all crossings.
pub(crate) const MSG_SOURCE_FRONTIER_OPEN: &str = "source frontier has not been closed";

/// Diagnostic when an answer span has `end < start`.
pub(crate) const MSG_REVERSED_SPAN: &str = "reversed span";

/// Diagnostic when a closed rule reads a project relation with no collected population.
pub(crate) const MSG_MISSING_POPULATION_PREFIX: &str = "missing complete project population for ";

/// Diagnostic when all inventory partitions were excluded before reading `filesystem.file`.
pub(crate) const MSG_ALL_EXCLUDED_INVENTORY: &str =
    "all file partitions excluded; no complete inventory contribution";

/// Optional profiling boundary around a single rule binding.
pub(crate) const POINT_CROSS_FILE_EVALUATE_BINDING: &[u8] = b"cross_file.evaluate.binding";

/// Dense binding index shared by file and coordinator work.
pub(crate) const COUNT_RULE_ORDINAL: &[u8] = b"rule_ordinal";
