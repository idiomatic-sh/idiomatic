//! Measuring points, count/outcome labels, and diagnostic text constants for per-file scanning.

use instrumentation::{
    CountName, OutcomeName, PointName, count_literal, outcome_literal, point_literal,
};

/// Measuring point for worker opening.
pub(crate) const EXECUTE_OPEN: PointName = point_literal(b"execute.open");

/// Measuring point for host table population during worker open.
pub(crate) const EXECUTE_OPEN_HOST_TABLES: PointName = point_literal(b"execute.open.host_tables");

/// Measuring point for seeding worker dictionaries during open.
pub(crate) const EXECUTE_OPEN_SEEDED: PointName = point_literal(b"execute.open.seeded");

/// Measuring point for tree scratch initialization during open.
pub(crate) const EXECUTE_OPEN_TREE: PointName = point_literal(b"execute.open.tree");

/// Measuring point for owner-side shared call preparation.
pub(crate) const EXECUTE_SHARE: PointName = point_literal(b"execute.share");

/// Measuring point for scanning one file.
pub(crate) const EXECUTE_SCAN: PointName = point_literal(b"execute.scan");

/// Measuring point for binding programs and screens per compatible load and target.
pub(crate) const EXECUTE_SCAN_BIND: PointName = point_literal(b"execute.scan.bind");

/// Measuring point for computing per-file selection demand.
pub(crate) const EXECUTE_SCAN_DEMAND: PointName = point_literal(b"execute.scan.demand");

/// Measuring point for lending and reading the file walk.
pub(crate) const EXECUTE_SCAN_READ_PARSE: PointName = point_literal(b"execute.scan.read_parse");

/// Measuring point for the pre-fill contents screening pass.
pub(crate) const EXECUTE_SCAN_CONTENTS: PointName = point_literal(b"execute.scan.contents");

/// Measuring point for up-front fact filling between screening passes.
pub(crate) const EXECUTE_SCAN_FILL: PointName = point_literal(b"execute.scan.fill");

/// Measuring point for the post-fill witness checks screening pass.
pub(crate) const EXECUTE_SCAN_CHECKS: PointName = point_literal(b"execute.scan.checks");

/// Measuring point for certified exact-candidate answer publication.
pub(crate) const EXECUTE_SCAN_PUBLISH: PointName = point_literal(b"execute.scan.publish");

/// Measuring point for reading language-declared named relations.
pub(crate) const EXECUTE_SCAN_NAMED: PointName = point_literal(b"execute.scan.named");

/// Measuring point for the outer per-file rule evaluation window.
pub(crate) const EXECUTE_SCAN_EVALUATION: PointName = point_literal(b"execute.scan.evaluation");

/// Measuring point for populating selected project layouts during the visit.
pub(crate) const EXECUTE_SCAN_PROJECT_TABLES: PointName =
    point_literal(b"execute.scan.project_tables");

/// Measuring point for clearing per-file symbol buffers at file boundary.
pub(crate) const EXECUTE_SCAN_CLEAR: PointName = point_literal(b"execute.scan.clear");

/// Measuring point for resetting the line locator between files.
pub(crate) const EXECUTE_SCAN_NEXT_FILE: PointName = point_literal(b"execute.scan.next_file");

/// Measuring point for preparing a rule's evaluation frame.
pub(crate) const EXECUTE_RULE_FRAME: PointName = point_literal(b"execute.rule.frame");

/// Measuring point for collecting a rule's partial coverage.
pub(crate) const EXECUTE_RULE_COVERAGE: PointName = point_literal(b"execute.rule.coverage");

/// Measuring point for evaluating one rule on one file.
pub(crate) const EXECUTE_RULE_EVALUATE: PointName = point_literal(b"execute.rule.evaluate");

/// Measuring point for carrying one cut rule's crossing blocks.
pub(crate) const EXECUTE_RULE_CARRY: PointName = point_literal(b"execute.rule.carry");

/// Measuring point for gathering one crossing step's rows.
pub(crate) const EXECUTE_CARRY_GATHER: PointName = point_literal(b"execute.carry.gather");

/// Measuring point for filtering reachable partial reads on a cut rule.
pub(crate) const EXECUTE_RULE_REACHABLE_PARTIALS: PointName =
    point_literal(b"execute.rule.reachable_partials");

/// Measuring point for checking whether an empty rule is covered by complete empty inputs.
pub(crate) const EXECUTE_RULE_COVERED_EMPTY: PointName =
    point_literal(b"execute.rule.covered_empty");

/// Measuring point for locating published finding rows on lines and columns.
pub(crate) const EXECUTE_RULE_LOCATE: PointName = point_literal(b"execute.rule.locate");

/// Measurement count name for input items.
pub(crate) const ROWS_IN: CountName = count_literal(b"rows_in");

/// Measurement count name for output items.
pub(crate) const ROWS_OUT: CountName = count_literal(b"rows_out");

/// Outcome label for skipped rules.
pub(crate) const OUTCOME_SKIPPED: OutcomeName = outcome_literal(b"skipped");

/// Outcome label for certified rules.
pub(crate) const OUTCOME_CERTIFIED: OutcomeName = outcome_literal(b"certified");

/// Outcome label for productive rules.
pub(crate) const OUTCOME_PRODUCTIVE: OutcomeName = outcome_literal(b"productive");

/// Outcome label for empty rules.
pub(crate) const OUTCOME_EMPTY: OutcomeName = outcome_literal(b"empty");

/// Outcome label for refused rules.
pub(crate) const OUTCOME_REFUSED: OutcomeName = outcome_literal(b"refused");

/// Sentinel cell word representing a null cell across all table encodings.
pub(crate) const NULL_WORD: u64 = u64::MAX;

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
