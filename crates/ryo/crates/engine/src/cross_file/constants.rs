//! Measuring points, budget outcome labels, cell-budget limits, and diagnostic text constants
//! for cross-file evaluation.

use instrumentation::{
    CountName, OutcomeName, PointName, count_literal, outcome_literal, point_literal,
};

/// Measuring point for per-file project population layout construction.
pub(crate) const CROSS_FILE_PROJECT_POPULATION: PointName =
    point_literal(b"cross_file.project_population");

/// Measuring point for per-rule budget check.
pub(crate) const CROSS_FILE_BUDGET_CHECK: PointName = point_literal(b"cross_file.budget.check");

/// Measuring point for project population file and manifest preparation.
pub(crate) const CROSS_FILE_POPULATION_FILES: PointName =
    point_literal(b"cross_file.population.files");

/// Measuring point for project population candidate entry gathering.
pub(crate) const CROSS_FILE_POPULATION_ENTRIES: PointName =
    point_literal(b"cross_file.population.entries");

/// Measuring point for project population entry observation.
pub(crate) const CROSS_FILE_POPULATION_OBSERVE: PointName =
    point_literal(b"cross_file.population.observe");

/// Measuring point for project population file numbering.
pub(crate) const CROSS_FILE_POPULATION_NUMBERS: PointName =
    point_literal(b"cross_file.population.numbers");

/// Measuring point for project population provider reads.
pub(crate) const CROSS_FILE_POPULATION_PROVIDER: PointName =
    point_literal(b"cross_file.population.provider");

/// Measuring point for per-file project table reads during a file visit.
pub(crate) const CROSS_FILE_POPULATION_FILE_TABLES: PointName =
    point_literal(b"cross_file.population.file_tables");

/// Measuring point for shard handover suffix finalization.
pub(crate) const CROSS_FILE_RECEIVE: PointName = point_literal(b"cross_file.receive");

/// Measuring point for the full coordinator cross-file run.
pub(crate) const CROSS_FILE_CROSS_FILE: PointName = point_literal(b"cross_file.cross_file");

/// Measuring point for joining worker handovers in file order.
pub(crate) const CROSS_FILE_CARRY_JOIN: PointName = point_literal(b"cross_file.carry.join");

/// Measuring point for last-reader reference counting.
pub(crate) const CROSS_FILE_LAST_READER_COUNT: PointName =
    point_literal(b"cross_file.last_reader.count");

/// Measuring point for delivering joined inputs to a cross-file rule.
pub(crate) const CROSS_FILE_JOINED_INPUTS: PointName = point_literal(b"cross_file.joined.inputs");

/// Measuring point for repeat evaluation memo checks.
pub(crate) const CROSS_FILE_REPEATS_PRIOR: PointName = point_literal(b"cross_file.repeats.prior");

/// Measuring point for numbering a request's inventory in the joined world.
pub(crate) const CROSS_FILE_JOINED_NUMBER: PointName = point_literal(b"cross_file.joined.number");

/// Measuring point for evaluating one cross-file program.
pub(crate) const CROSS_FILE_EVALUATE_PROGRAM: PointName =
    point_literal(b"cross_file.evaluate.program");

/// Measuring point for binding a request's host tables.
pub(crate) const CROSS_FILE_EVALUATE_BIND_HOSTED: PointName =
    point_literal(b"cross_file.evaluate.bind_hosted");

/// Measuring point for setting up a cross-file evaluation frame.
pub(crate) const CROSS_FILE_EVALUATE_SETUP: PointName = point_literal(b"cross_file.evaluate.setup");

/// Measuring point for per-node reuse memo hit.
pub(crate) const CROSS_FILE_EVALUATE_MEMO_HIT: PointName =
    point_literal(b"cross_file.evaluate.memo_hit");

/// Measuring point for per-node reuse memo miss.
pub(crate) const CROSS_FILE_EVALUATE_MEMO_MISS: PointName =
    point_literal(b"cross_file.evaluate.memo_miss");

/// Measuring point for framing inputs and restricting uncertain partitions.
pub(crate) const CROSS_FILE_EVALUATE_FRAME: PointName = point_literal(b"cross_file.evaluate.frame");

/// Measuring point for publishing cross-file finding rows.
pub(crate) const CROSS_FILE_EVALUATE_PUBLISH: PointName =
    point_literal(b"cross_file.evaluate.publish");

/// Measuring point for locating cross-file answer rows.
pub(crate) const CROSS_FILE_LOCATE: PointName = point_literal(b"cross_file.locate");

/// Measuring point for releasing a carried table after its last reader.
pub(crate) const CROSS_FILE_LAST_READER_RELEASE: PointName =
    point_literal(b"cross_file.last_reader.release");

/// Measuring point for spreading cross-file shards.
pub(crate) const CROSS_FILE_SPREAD: PointName = point_literal(b"cross_file.spread");

/// Measuring point for executing one cross-file shard job.
pub(crate) const CROSS_FILE_SPREAD_JOB: PointName = point_literal(b"cross_file.spread.job");

/// Measuring point for sharing the joined dictionary across shards.
pub(crate) const CROSS_FILE_SHARE: PointName = point_literal(b"cross_file.share");

/// Measuring point for advancing a per-file locator to a new file.
pub(crate) const CROSS_FILE_LOCATE_NEXT_FILE: PointName =
    point_literal(b"cross_file.locate.next_file");

/// Measurement count name for input items.
pub(crate) const ROWS_IN: CountName = count_literal(b"rows_in");

/// Measurement count name for output items.
pub(crate) const ROWS_OUT: CountName = count_literal(b"rows_out");

/// Budget check outcome when the rule fits within budget.
pub const OUTCOME_FITS: OutcomeName = outcome_literal(b"fits");

/// Budget check outcome when the rule exceeds budget.
pub const OUTCOME_EXCEEDS: OutcomeName = outcome_literal(b"exceeds");

/// Budget check outcome when reading the budget measurement fails.
pub const OUTCOME_READ_ERROR: OutcomeName = outcome_literal(b"read_error");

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

/// Sentinel cell word representing a null cell across all table encodings.
pub(crate) const NULL_WORD: u64 = u64::MAX;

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

/// Diagnostic when a cut rule is missing one of its file frontiers.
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
