//! Native Rust verifier for Ryo component replays, wrong-answer audits, operator baselines, and tool dependencies.

pub mod runner;
pub mod tool_deps;

use crate::ReplayError;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

pub use runner::{
    CallgrindMetrics, Selection, base_revision_from_event, callgrind_benchmark_name,
    default_base_revision, format_callgrind_bmf, locate_repo_root, parse_callgrind_summary,
    run_audit, run_baseline, run_callgrind, run_check, run_cli, run_verify,
};

/// Verified manifest contract for one `(operation, capture digest)` pair.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Contract {
    /// Required named oracle outputs declared under `[expected_outputs]`.
    pub outputs: BTreeSet<String>,
    /// Exact required check stage -> detail suffix mappings.
    pub receipts: BTreeMap<String, String>,
    /// Expected logical operation count declared under `[operations]`.
    pub operations: u64,
    /// Expected non-zero timed points mapped to their required metric key/value pairs.
    pub points: BTreeMap<String, BTreeMap<String, String>>,
    /// Expected `(point, outcome_name)` -> `"count=<n>"` mappings.
    pub outcomes: BTreeMap<(String, String), String>,
    /// Whether `component-dispatch-count` is optionally emitted by multi-point single-op runs.
    pub optional_dispatch: bool,
    /// Point name supplying the inclusive batch clock when `[batch_clocks]` is declared.
    pub batch_clock: Option<String>,
}

/// One component capture entry discovered from a package's `tests/fixtures/**/case.toml`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComponentCapture {
    /// SHA-256 hex digest of the raw `case.toml` bytes.
    pub digest: String,
    /// SHA-256 hex digest of the logical workload (`format`, `operations`, logical `files`).
    pub workload: String,
    /// Optional SHA-256 hex digest using physical stored file paths when `literal_path` is present.
    pub stored_workload: Option<String>,
    /// Crate-relative production source path declared under `[components]`.
    pub source: String,
    /// Single production point whose clock must match the replay sample clock, if any.
    pub single_point: Option<String>,
    /// Whether this capture declares any `.fill_key` point.
    pub keyed: bool,
    /// Non-zero `(point, calls)` pairs in manifest order.
    pub point_calls: Vec<(String, u64)>,
    /// Verified manifest contract.
    pub contract: Contract,
    /// Explicit enclosing span declared under `[entry_clocks]`, if any.
    pub entry_clock: Option<String>,
}

/// One-based slot selected in a production `KeyedFillItem::KEYS` slice.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct DispatchedKey {
    /// Total declared keys in the slice.
    pub count: u64,
    /// One-based slot ordinal exercised by this selector.
    pub ordinal: u64,
}

/// Separated component and workflow contracts discovered for a package.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PackageInventory {
    /// Component captures grouped by operation name and fixture-relative manifest path.
    pub operations: BTreeMap<String, BTreeMap<String, ComponentCapture>>,
    /// Non-component workflow contracts grouped by operation name and manifest digest.
    pub workflows: BTreeMap<String, BTreeMap<String, Contract>>,
}

/// Key/value metric map paired with `(wall_ns, thread_cpu_ns)` clock readings.
type ParsedMetrics<'a> = (BTreeMap<String, String>, (&'a str, &'a str));

/// Per-capture verification context passed to [`verify_one_capture`].
struct CaptureContext<'a> {
    /// Logical operation selector name.
    operation: &'a str,
    /// Optional corpus name from the capture check detail.
    corpus: Option<&'a str>,
    /// 64-char SHA-256 manifest digest.
    digest: &'a str,
    /// Manifest contract expected for this capture.
    contract: &'a Contract,
    /// Expected detail prefix (`"[corpus=<name> ]sample=1 "`).
    context: &'a str,
    /// Whether this operation is a component (requires `component-entry`).
    component: bool,
    /// Whether this capture requires `component-clock = matched`.
    require_enclosure: bool,
    /// Single production point name that must match the sample clock, if any.
    single: Option<&'a str>,
}

/// Build the point, counter, outcome, and component-clock contract for one operation.
///
/// # Errors
///
/// Returns [`ReplayError`] when point declarations, clock declarations, or output names are invalid.
pub fn contract_for(
    path: &Path,
    capture: &toml::Table,
    operation: &str,
) -> Result<Contract, ReplayError> {
    let names = capture
        .get("expected_outputs")
        .and_then(toml::Value::as_table)
        .and_then(|table| table.get(operation))
        .and_then(toml::Value::as_array)
        .ok_or_else(|| {
            ReplayError::new(format!(
                "{}: invalid output names for {operation}",
                path.display()
            ))
        })?;
    if names.is_empty() {
        return Err(ReplayError::new(format!(
            "{}: invalid output names for {operation}",
            path.display()
        )));
    }
    let mut outputs = BTreeSet::new();
    for entry in names {
        let Some(name) = entry.as_str() else {
            return Err(ReplayError::new(format!(
                "{}: invalid output names for {operation}",
                path.display()
            )));
        };
        if name.trim().is_empty() || name.contains(',') || !outputs.insert(name.to_owned()) {
            return Err(ReplayError::new(format!(
                "{}: invalid output names for {operation}",
                path.display()
            )));
        }
    }
    recording_contract(capture, operation, outputs)
}

/// Accumulated point expectations parsed from `[[points]]`.
struct PointReceipts {
    /// Exact required check stage -> detail suffix mappings.
    receipts: BTreeMap<String, String>,
    /// Declared call count per point name.
    calls: BTreeMap<String, u64>,
    /// Expected non-zero timed points mapped to their required metric key/value pairs.
    points: BTreeMap<String, BTreeMap<String, String>>,
    /// Expected `(point, outcome_name)` -> `"count=<n>"` mappings.
    outcomes: BTreeMap<(String, String), String>,
}

/// Parse all `[[points]]` rows matching `operation`.
fn collect_point_receipts(
    capture: &toml::Table,
    operation: &str,
) -> Result<PointReceipts, ReplayError> {
    let mut state = PointReceipts {
        receipts: BTreeMap::new(),
        calls: BTreeMap::new(),
        points: BTreeMap::new(),
        outcomes: BTreeMap::new(),
    };
    if let Some(points_val) = capture.get("points") {
        let entries = points_val
            .as_array()
            .ok_or_else(|| ReplayError::new(format!("{operation}: points must be an array")))?;
        for point_value in entries {
            let point = point_value.as_table().ok_or_else(|| {
                ReplayError::new(format!("{operation}: point entry must be a table"))
            })?;
            if table_str(point, "operation", operation)? != operation {
                continue;
            }
            record_point_entry(&mut state, point, operation)?;
        }
    }
    if state.calls.is_empty() {
        drop(state.receipts.insert(
            "points".to_owned(),
            "no points expected or observed".to_owned(),
        ));
    }
    Ok(state)
}

/// Validate and record a single `[[points]]` table entry into `state`.
fn record_point_entry(
    state: &mut PointReceipts,
    point: &toml::Table,
    operation: &str,
) -> Result<(), ReplayError> {
    let name = table_str(point, "point", operation)?;
    if state.calls.contains_key(name) {
        return Err(ReplayError::new(format!(
            "{operation}: duplicate point {name}"
        )));
    }
    let call_count = table_u64(point, "calls", operation)?;
    let _prev: Option<u64> = state.calls.insert(name.to_owned(), call_count);

    let mut quantities: Vec<(String, String)> = vec![
        ("present".to_owned(), "true".to_owned()),
        ("calls".to_owned(), call_count.to_string()),
    ];
    let counts = extract_counts(point, operation)?;
    if call_count > 0 {
        let mut metrics = BTreeMap::new();
        drop(metrics.insert("calls".to_owned(), call_count.to_string()));
        for (key, val) in &counts {
            drop(metrics.insert(key.clone(), val.to_string()));
        }
        drop(state.points.insert(name.to_owned(), metrics));
    }
    for (key, val) in &counts {
        quantities.push((format!("count.{key}"), val.to_string()));
    }
    if let Some(outcome_table) = point.get("outcomes").and_then(toml::Value::as_table) {
        for (key, val) in outcome_table {
            let count = value_u64(val, operation, key)?;
            drop(
                state
                    .outcomes
                    .insert((name.to_owned(), key.clone()), format!("count={count}")),
            );
            quantities.push((format!("outcome.{key}"), count.to_string()));
        }
    }
    for (quantity, val) in quantities {
        let receipt_key = format!("point.{name}.{quantity}");
        if state.receipts.contains_key(&receipt_key) {
            return Err(ReplayError::new(format!(
                "{operation}: ambiguous point check {receipt_key}"
            )));
        }
        drop(
            state
                .receipts
                .insert(receipt_key, format!("expected={val} observed={val}")),
        );
    }
    Ok(())
}

/// Build the recording contract from a parsed manifest table and validated output names.
///
/// # Errors
///
/// Returns [`ReplayError`] if duplicate points, ambiguous stages, or invalid clocks are declared.
pub fn recording_contract(
    capture: &toml::Table,
    operation: &str,
    outputs: BTreeSet<String>,
) -> Result<Contract, ReplayError> {
    let mut state = collect_point_receipts(capture, operation)?;
    let component = match capture.get("components") {
        None => false,
        Some(val) => val
            .as_table()
            .ok_or_else(|| ReplayError::new(format!("{operation}: components must be a table")))?
            .contains_key(operation),
    };
    let entry = optional_clock_string(capture, "entry_clocks", operation)?;
    if let Some(clock) = &entry {
        if !component || state.calls.get(clock).copied() != Some(1) {
            return Err(ReplayError::new(format!(
                "{operation}: invalid enclosing clock {clock}"
            )));
        }
        drop(
            state
                .receipts
                .insert("component-clock".to_owned(), "matched".to_owned()),
        );
    }

    let ops_table = capture
        .get("operations")
        .and_then(toml::Value::as_table)
        .ok_or_else(|| ReplayError::new(format!("{operation}: operations must be a table")))?;
    let count = ops_table
        .get(operation)
        .ok_or_else(|| ReplayError::new(format!("{operation}: missing operation count")))
        .and_then(|val| value_u64(val, operation, "operations"))?;

    let batch = optional_clock_string(capture, "batch_clocks", operation)?;
    if let Some(batch_point) = &batch {
        let matches_sole =
            state.calls.len() == 1 && state.calls.get(batch_point).copied() == Some(count);
        if !component || entry.is_some() || count < 2 || !matches_sole {
            return Err(ReplayError::new(format!(
                "{operation}: invalid batch clock {batch_point}"
            )));
        }
        drop(
            state
                .receipts
                .insert("component-batch-clock".to_owned(), "matched".to_owned()),
        );
        drop(
            state
                .receipts
                .insert("component-dispatch-count".to_owned(), "matched".to_owned()),
        );
    }

    let mut optional_dispatch = false;
    if component {
        if !state.calls.values().any(|&val| val > 0) {
            return Err(ReplayError::new(format!(
                "{operation}: component has no recorded calls"
            )));
        }
        drop(
            state
                .receipts
                .insert("component-entry".to_owned(), "matched".to_owned()),
        );
        let sole_single_call =
            state.calls.len() == 1 && state.calls.values().next().copied() == Some(1);
        if entry.is_some() || sole_single_call {
            if count != 1 {
                return Err(ReplayError::new(format!(
                    "{operation}: a single dispatch requires one operation"
                )));
            }
            drop(
                state
                    .receipts
                    .insert("component-dispatch-count".to_owned(), "matched".to_owned()),
            );
        } else {
            optional_dispatch = count == 1 && state.calls.len() > 1;
        }
    }

    Ok(Contract {
        outputs,
        receipts: state.receipts,
        operations: count,
        points: state.points,
        outcomes: state.outcomes,
        optional_dispatch,
        batch_clock: batch,
    })
}

/// Read an optional clock table entry (`entry_clocks` / `batch_clocks`), failing on non-table or non-string values.
fn optional_clock_string(
    capture: &toml::Table,
    table_key: &str,
    operation: &str,
) -> Result<Option<String>, ReplayError> {
    let Some(table_val) = capture.get(table_key) else {
        return Ok(None);
    };
    let table = table_val
        .as_table()
        .ok_or_else(|| ReplayError::new(format!("{operation}: {table_key} must be a table")))?;
    match table.get(operation) {
        None => Ok(None),
        Some(val) => val
            .as_str()
            .map(|text| Some(text.to_owned()))
            .ok_or_else(|| {
                ReplayError::new(format!(
                    "{operation}: {table_key}.{operation} must be a string"
                ))
            }),
    }
}

/// Extract either named `counts` or legacy `rows_in`/`rows_out` from a `[[points]]` entry.
fn extract_counts(
    point: &toml::Table,
    operation: &str,
) -> Result<BTreeMap<String, u64>, ReplayError> {
    let mut result = BTreeMap::new();
    if let Some(counts_val) = point.get("counts") {
        let counts_table = counts_val
            .as_table()
            .ok_or_else(|| ReplayError::new(format!("{operation}: counts must be a table")))?;
        for (key, val) in counts_table {
            let _prev: Option<u64> = result.insert(key.clone(), value_u64(val, operation, key)?);
        }
        return Ok(result);
    }
    for key in ["rows_in", "rows_out"] {
        let val = point
            .get(key)
            .ok_or_else(|| ReplayError::new(format!("{operation}: missing {key} in point")))?;
        let _prev: Option<u64> = result.insert(key.to_owned(), value_u64(val, operation, key)?);
    }
    Ok(result)
}

/// Validate `literal_path` and logical artifact uniqueness for a manifest's `[[files]]`.
///
/// # Errors
///
/// Returns [`ReplayError`] when a `literal_path` suffix or logical path uniqueness check fails.
pub fn validate_workload_files(manifest: &Path, capture: &toml::Table) -> Result<(), ReplayError> {
    let files = capture
        .get("files")
        .and_then(toml::Value::as_array)
        .ok_or_else(|| ReplayError::new(format!("{}: missing files array", manifest.display())))?;
    let mut seen = BTreeSet::new();
    for entry in files {
        let table = entry.as_table().ok_or_else(|| {
            ReplayError::new(format!(
                "{}: file entry must be a table",
                manifest.display()
            ))
        })?;
        let path = table
            .get("path")
            .and_then(toml::Value::as_str)
            .ok_or_else(|| {
                ReplayError::new(format!("{}: file entry missing path", manifest.display()))
            })?;
        let logical = if let Some(lit) = table.get("literal_path") {
            let Some(name) = lit.as_str() else {
                return Err(ReplayError::new(format!(
                    "{}: invalid literal_path for {path}",
                    manifest.display()
                )));
            };
            let has_capture_ext = Path::new(name)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("capture"));
            if name.is_empty()
                || name.ends_with('/')
                || has_capture_ext
                || path != format!("{name}.capture")
            {
                return Err(ReplayError::new(format!(
                    "{}: invalid literal_path for {path}",
                    manifest.display()
                )));
            }
            name
        } else {
            path
        };
        if !seen.insert(logical.to_owned()) {
            return Err(ReplayError::new(format!(
                "{}: ambiguous workload artifact {logical}",
                manifest.display()
            )));
        }
    }
    Ok(())
}

/// Verify the `fill.*` clock contract for provider fill selectors.
///
/// # Errors
///
/// Returns [`ReplayError`] when a `fill.*` selector does not declare exactly one fill clock.
pub fn fill_clock(
    operation: &str,
    count: u64,
    points: &[(&str, u64)],
    entry: Option<&str>,
) -> Result<Option<String>, ReplayError> {
    if !operation.starts_with("fill.") {
        return Ok(None);
    }
    let fills: Vec<(&str, u64)> = points
        .iter()
        .copied()
        .filter(|(name, _)| {
            name.strip_suffix(".fill").is_some() || name.strip_suffix(".fill_key").is_some()
        })
        .collect();
    let [sole] = fills.as_slice() else {
        return Err(ReplayError::new(format!(
            "{operation}: expected one production fill clock"
        )));
    };
    if count != 1 || sole.1 != 1 || entry.is_some_and(|clock| clock != sole.0) {
        return Err(ReplayError::new(format!(
            "{operation}: expected one production fill clock"
        )));
    }
    Ok(Some(sole.0.to_owned()))
}

/// Verify one capture's `CHECK` rows against its manifest contract.
///
/// # Errors
///
/// Returns [`ReplayError`] on any missing, duplicate, failed, or unexpected check row.
pub fn verify_checks<'a>(
    contract: &Contract,
    context: &str,
    rows: &[(&'a str, &'a str, &'a str)],
    audit: bool,
) -> Result<BTreeMap<&'a str, &'a str>, ReplayError> {
    let mut checks = BTreeMap::new();
    for &(status, stage, detail) in rows {
        if status != "PASS" {
            return Err(ReplayError::new(format!("{stage} {detail}")));
        }
        if stage.trim().is_empty() || checks.contains_key(stage) {
            return Err(ReplayError::new(format!(
                "duplicate or empty check {stage}"
            )));
        }
        let Some(rest) = detail.strip_prefix(context) else {
            return Err(ReplayError::new(format!("wrong context for {stage}")));
        };
        if rest.trim().is_empty() {
            return Err(ReplayError::new(format!("wrong context for {stage}")));
        }
        let _prev: Option<&str> = checks.insert(stage, rest);
    }
    for stage in ["prepare", "run"] {
        if checks.get(stage).copied() != Some("completed") {
            return Err(ReplayError::new(format!("incomplete {stage}")));
        }
    }
    for (stage, required) in &contract.receipts {
        if checks.get(stage.as_str()).copied() != Some(required.as_str()) {
            return Err(ReplayError::new(format!("missing or incorrect {stage}")));
        }
    }
    for (&stage, &val) in &checks {
        if contract.receipts.contains_key(stage) || stage == "prepare" || stage == "run" {
            continue;
        }
        if audit && stage == "audit.wrong-answer" {
            continue;
        }
        if stage.starts_with("oracle.") || stage.starts_with("prepare.") {
            continue;
        }
        if contract.optional_dispatch && stage == "component-dispatch-count" && val == "matched" {
            continue;
        }
        return Err(ReplayError::new(format!("unexpected check {stage}")));
    }
    let mut outputs = BTreeSet::new();
    for (&stage, &val) in &checks {
        if let Some(name) = stage.strip_prefix("oracle.") {
            if val != "matched" {
                return Err(ReplayError::new("incomplete named output checks"));
            }
            let _inserted: bool = outputs.insert(name.to_owned());
        }
    }
    if outputs != contract.outputs {
        return Err(ReplayError::new("incomplete named output checks"));
    }
    Ok(checks)
}

/// Verify a measured component replay stdout transcript against its contracts.
///
/// # Errors
///
/// Returns [`ReplayError`] on any transcript mismatch, missing capture, or invalid measurement.
pub fn verify_report(
    operation: &str,
    contracts: &BTreeMap<String, Contract>,
    stdout: &str,
    single_points: &BTreeMap<String, String>,
    required_enclosures: &BTreeSet<String>,
) -> Result<(), ReplayError> {
    verify_samples(
        operation,
        contracts,
        stdout,
        single_points,
        required_enclosures,
        true,
    )
}

/// Verify a workflow replay stdout transcript against its contracts.
///
/// # Errors
///
/// Returns [`ReplayError`] on any transcript mismatch, missing capture, or invalid measurement.
pub fn verify_workflow(
    operation: &str,
    contracts: &BTreeMap<String, Contract>,
    stdout: &str,
) -> Result<(), ReplayError> {
    verify_samples(
        operation,
        contracts,
        stdout,
        &BTreeMap::new(),
        &BTreeSet::new(),
        false,
    )
}

/// Shared sample verifier for component and workflow replays.
fn verify_samples(
    operation: &str,
    contracts: &BTreeMap<String, Contract>,
    stdout: &str,
    single_points: &BTreeMap<String, String>,
    required_enclosures: &BTreeSet<String>,
    component: bool,
) -> Result<(), ReplayError> {
    let lines: Vec<&str> = stdout.lines().collect();
    let passed = lines
        .iter()
        .filter(|line| line.starts_with("CHECK\t"))
        .count();
    let expected_summary = format!("CHECK-SUMMARY\tpassed={passed}\tfailed=0");
    let Some((&last_line, body_lines)) = lines.split_last() else {
        return Err(ReplayError::new(
            "missing or inconsistent final replay summary",
        ));
    };
    if last_line != expected_summary {
        return Err(ReplayError::new(
            "missing or inconsistent final replay summary",
        ));
    }
    let rows: Vec<Vec<&str>> = body_lines
        .iter()
        .map(|line| line.split('\t').collect())
        .collect();
    let mut remaining = contracts.clone();
    let mut index = 0_usize;

    while let Some(capture) = rows.get(index) {
        let ["CHECK", "PASS", op, "capture", detail] = capture.as_slice() else {
            return Err(ReplayError::new(format!(
                "expected capture, got {capture:?}"
            )));
        };
        if *op != operation {
            return Err(ReplayError::new(format!(
                "expected capture, got {capture:?}"
            )));
        }
        let (corpus, digest) = parse_capture_detail(detail)
            .ok_or_else(|| ReplayError::new(format!("malformed capture identity: {detail}")))?;
        let contract = remaining
            .remove(digest)
            .ok_or_else(|| ReplayError::new(format!("unexpected or duplicate capture {digest}")))?;
        index += 1;

        let mut receipts = Vec::new();
        while let Some(row) = rows.get(index) {
            if row.first().copied() != Some("CHECK") {
                break;
            }
            let ["CHECK", "PASS", row_op, stage, row_detail] = row.as_slice() else {
                return Err(ReplayError::new(format!(
                    "failed or malformed replay check: {row:?}"
                )));
            };
            if *row_op != operation {
                return Err(ReplayError::new(format!(
                    "failed or malformed replay check: {row:?}"
                )));
            }
            receipts.push((*row_op, *stage, *row_detail));
            index += 1;
        }
        let context = corpus.map_or_else(
            || "sample=1 ".to_owned(),
            |name| format!("corpus={name} sample=1 "),
        );
        let ctx = CaptureContext {
            operation,
            corpus,
            digest,
            contract: &contract,
            context: &context,
            component,
            require_enclosure: required_enclosures.contains(digest),
            single: single_points.get(digest).map(String::as_str),
        };
        if let Err(error) = verify_one_capture(&ctx, &receipts, &rows, &mut index) {
            return Err(ReplayError::new(format!("capture {digest}: {error}")));
        }
    }
    if !remaining.is_empty() || contracts.is_empty() {
        let missing: Vec<&str> = remaining.keys().map(String::as_str).collect();
        return Err(ReplayError::new(format!("expected captures {missing:?}")));
    }
    Ok(())
}

/// Verify checks, operation count, replay measurement, and points for one capture block.
fn verify_one_capture(
    ctx: &CaptureContext<'_>,
    receipts: &[(&str, &str, &str)],
    rows: &[Vec<&str>],
    index: &mut usize,
) -> Result<(), ReplayError> {
    let check_rows: Vec<(&str, &str, &str)> = receipts
        .iter()
        .map(|&(_op, stage, detail)| ("PASS", stage, detail))
        .collect();
    let checks = verify_checks(ctx.contract, ctx.context, &check_rows, false)?;
    if ctx.component && checks.get("component-entry").copied() != Some("matched") {
        return Err(ReplayError::new("missing component entry"));
    }
    if ctx.require_enclosure && checks.get("component-clock").copied() != Some("matched") {
        return Err(ReplayError::new("missing enclosing span"));
    }
    let expected_ops = format!("count={}", ctx.contract.operations);
    let ops_row = rows
        .get(*index)
        .ok_or_else(|| ReplayError::new("missing or incorrect operation count"))?;
    if ops_row.as_slice() != ["OPERATIONS", ctx.operation, expected_ops.as_str()] {
        return Err(ReplayError::new("missing or incorrect operation count"));
    }
    *index += 1;

    let replay_row = rows
        .get(*index)
        .ok_or_else(|| ReplayError::new("missing measurement"))?;
    if replay_row.get(..2) != Some(["REPLAY", ctx.operation].as_slice()) {
        return Err(ReplayError::new("missing measurement"));
    }
    let (identity, clocks) = parse_metrics(replay_row)?;
    let mut expected_id = BTreeMap::new();
    drop(expected_id.insert("sample".to_owned(), "1".to_owned()));
    drop(expected_id.insert("capture".to_owned(), ctx.digest.to_owned()));
    if let Some(name) = ctx.corpus {
        drop(expected_id.insert("corpus".to_owned(), name.to_owned()));
    }
    if identity != expected_id {
        return Err(ReplayError::new(
            "measured sample does not match the declared capture",
        ));
    }
    *index += 1;
    *index = verify_points(rows, *index, ctx.contract, clocks, ctx.single)?;
    Ok(())
}

/// Verify the `POINT` and `OUTCOME` rows following a `REPLAY` measurement row.
fn verify_points(
    rows: &[Vec<&str>],
    mut index: usize,
    contract: &Contract,
    clocks: (&str, &str),
    single: Option<&str>,
) -> Result<usize, ReplayError> {
    let mut points = contract.points.clone();
    let mut outcomes = contract.outcomes.clone();
    while let Some(row) = rows.get(index) {
        if row.first().copied() != Some("POINT") {
            break;
        }
        let Some(&point_name) = row.get(1) else {
            return Err(ReplayError::new(format!(
                "unexpected point measurement {row:?}"
            )));
        };
        let (values, elapsed) = parse_metrics(row)?;
        let expected = points.remove(point_name);
        if expected.as_ref() != Some(&values) {
            return Err(ReplayError::new(format!(
                "unexpected point measurement {row:?}"
            )));
        }
        if contract.batch_clock.as_deref() == Some(point_name) && elapsed != clocks {
            return Err(ReplayError::new("did not time the production batch"));
        }
        if single == Some(point_name)
            && (values.get("calls").map(String::as_str) != Some("1") || elapsed != clocks)
        {
            return Err(ReplayError::new("did not time the production call"));
        }
        index += 1;
    }
    while let Some(row) = rows.get(index) {
        if row.first().copied() != Some("OUTCOME") {
            break;
        }
        let ["OUTCOME", point_name, outcome_name, observed] = row.as_slice() else {
            return Err(ReplayError::new(format!("unexpected outcome {row:?}")));
        };
        if outcomes
            .remove(&((*point_name).to_owned(), (*outcome_name).to_owned()))
            .as_deref()
            != Some(*observed)
        {
            return Err(ReplayError::new(format!("unexpected outcome {row:?}")));
        }
        index += 1;
    }
    let missing_single = single.is_some_and(|name| !contract.points.contains_key(name));
    if !points.is_empty() || !outcomes.is_empty() || missing_single {
        return Err(ReplayError::new(format!(
            "incomplete point measurements {:?} {:?}",
            points.keys().collect::<Vec<_>>(),
            outcomes.keys().collect::<Vec<_>>()
        )));
    }
    Ok(index)
}

/// Extract and validate `wall_ns` / `thread_cpu_ns` plus remaining `key=value` fields.
fn parse_metrics<'a>(row: &[&'a str]) -> Result<ParsedMetrics<'a>, ReplayError> {
    let mut values = BTreeMap::new();
    let mut wall = None;
    let mut cpu = None;
    let fields = row
        .get(2..)
        .ok_or_else(|| ReplayError::new(format!("malformed measurement row {row:?}")))?;
    for &field in fields {
        let (key, val) = field
            .split_once('=')
            .ok_or_else(|| ReplayError::new(format!("malformed measurement field in {row:?}")))?;
        if key == "wall_ns" {
            if wall.replace(val).is_some() {
                return Err(ReplayError::new(format!(
                    "duplicate measurement field in {row:?}"
                )));
            }
        } else if key == "thread_cpu_ns" {
            if cpu.replace(val).is_some() {
                return Err(ReplayError::new(format!(
                    "duplicate measurement field in {row:?}"
                )));
            }
        } else if values.insert(key.to_owned(), val.to_owned()).is_some() {
            return Err(ReplayError::new(format!(
                "duplicate measurement field in {row:?}"
            )));
        } else {
            // Newly inserted key/value pair recorded in `values`.
        }
    }
    let (Some(wall_ns), Some(cpu_ns)) = (wall, cpu) else {
        return Err(ReplayError::new(format!("invalid clocks in {row:?}")));
    };
    if wall_ns.is_empty()
        || !wall_ns.bytes().all(|byte| byte.is_ascii_digit())
        || cpu_ns.is_empty()
        || !cpu_ns.bytes().all(|byte| byte.is_ascii_digit())
    {
        return Err(ReplayError::new(format!("invalid clocks in {row:?}")));
    }
    Ok((values, (wall_ns, cpu_ns)))
}

/// Parse `"case [corpus=<name> ]digest=<64 hex>"` capture details.
fn parse_capture_detail(detail: &str) -> Option<(Option<&str>, &str)> {
    let rest = detail.strip_prefix("case ")?;
    if let Some(after_corpus) = rest.strip_prefix("corpus=") {
        let (corpus, after_space) = after_corpus.split_once(' ')?;
        if corpus.is_empty() || corpus.chars().any(char::is_whitespace) {
            return None;
        }
        let digest = after_space.strip_prefix("digest=")?;
        is_sha256_hex(digest).then_some((Some(corpus), digest))
    } else {
        let digest = rest.strip_prefix("digest=")?;
        is_sha256_hex(digest).then_some((None, digest))
    }
}

/// Check whether `value` is a 64-character lowercase hexadecimal SHA-256 digest.
fn is_sha256_hex(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

/// Verify keyed provider fill dispatch across every sample in a replay transcript.
///
/// # Errors
///
/// Returns [`ReplayError`] when keyed counters are misplaced, inconsistent, or missing.
pub fn dispatched_key(
    transcript: &str,
    required: bool,
) -> Result<Option<DispatchedKey>, ReplayError> {
    let mut observed: BTreeSet<Option<DispatchedKey>> = BTreeSet::new();
    let mut metrics: Option<BTreeMap<&str, &str>> = None;
    let mut points: Vec<(&str, BTreeMap<&str, &str>)> = Vec::new();

    for line in transcript.lines() {
        let fields: Vec<&str> = line.split('\t').collect();
        match fields.first().copied() {
            Some("REPLAY" | "CHECK-SUMMARY") => {
                if let Some(sample_metrics) = &metrics {
                    let _inserted: bool = observed.insert(sample_key(sample_metrics, &points)?);
                }
                if fields.first().copied() == Some("REPLAY") {
                    let mut map = BTreeMap::new();
                    for &item in fields.get(2..).unwrap_or_default() {
                        if let Some((key, val)) = item.split_once('=') {
                            let _prev: Option<&str> = map.insert(key, val);
                        }
                    }
                    metrics = Some(map);
                } else {
                    metrics = None;
                }
                points.clear();
            }
            Some("POINT") => {
                if metrics.is_none() {
                    return Err(ReplayError::new("production point has no replay sample"));
                }
                let Some(&name) = fields.get(1) else {
                    return Err(ReplayError::new("malformed POINT row"));
                };
                let mut map = BTreeMap::new();
                for &item in fields.get(2..).unwrap_or_default() {
                    if let Some((key, val)) = item.split_once('=') {
                        let _prev: Option<&str> = map.insert(key, val);
                    }
                }
                points.push((name, map));
            }
            _ => {}
        }
    }
    if metrics.is_some() {
        return Err(ReplayError::new(
            "key evidence is missing a completed sample",
        ));
    }
    if observed.len() > 1 {
        return Err(ReplayError::new(
            "one selector dispatched different production key slots across captures",
        ));
    }
    let key = observed.into_iter().next().flatten();
    if required && key.is_none() {
        return Err(ReplayError::new(
            "declared keyed operation did not dispatch a key",
        ));
    }
    Ok(key)
}

/// Extract and validate the `DispatchedKey` for one completed sample.
fn sample_key(
    metrics: &BTreeMap<&str, &str>,
    points: &[(&str, BTreeMap<&str, &str>)],
) -> Result<Option<DispatchedKey>, ReplayError> {
    let mut keyed = Vec::new();
    for (name, values) in points {
        if (values.contains_key("key_count") || values.contains_key("key_ordinal"))
            && !name.ends_with(".fill_key")
        {
            return Err(ReplayError::new(
                "key counters must belong to the production keyed fill",
            ));
        }
        if name.ends_with(".fill_key") {
            keyed.push((*name, values));
        }
    }
    if keyed.is_empty() {
        return Ok(None);
    }
    let [sole] = keyed.as_slice() else {
        return Err(ReplayError::new(
            "expected one keyed fill per selected sample",
        ));
    };
    if points
        .iter()
        .any(|(name, _)| name.strip_suffix(".fill").is_some())
    {
        return Err(ReplayError::new(
            "expected one keyed fill per selected sample",
        ));
    }
    let interval = sole.1;
    for clock in ["wall_ns", "thread_cpu_ns"] {
        if interval.get(clock) != metrics.get(clock) {
            return Err(ReplayError::new(
                "keyed replay did not time the production call",
            ));
        }
    }
    let count = interval
        .get("key_count")
        .and_then(|val| val.parse::<u64>().ok())
        .ok_or_else(|| ReplayError::new("missing or invalid key_count"))?;
    let ordinal = interval
        .get("key_ordinal")
        .and_then(|val| val.parse::<u64>().ok())
        .ok_or_else(|| ReplayError::new("missing or invalid key_ordinal"))?;
    let key = DispatchedKey { count, ordinal };
    if interval.get("calls").copied() != Some("1") || !(1..=count).contains(&ordinal) {
        return Err(ReplayError::new(format!(
            "invalid production key dispatch {key:?}"
        )));
    }
    Ok(Some(key))
}

/// Verify that keyed selectors for `source` cover every key slot `1..=count` exactly once.
///
/// # Errors
///
/// Returns [`ReplayError`] when selectors disagree on key count or omit/duplicate a slot.
pub fn verify_complete(
    source: &str,
    operations: &BTreeMap<String, DispatchedKey>,
) -> Result<(), ReplayError> {
    let sizes: BTreeSet<u64> = operations.values().map(|item| item.count).collect();
    if sizes.len() != 1 {
        return Err(ReplayError::new(format!(
            "{source}: selectors disagree about the declared key count"
        )));
    }
    let Some(&size) = sizes.iter().next() else {
        return Err(ReplayError::new(format!("{source}: no keyed operations")));
    };
    // Check cardinality before examining slots to avoid any O(size) allocation on huge erroneous key_count.
    if size == 0 || usize::try_from(size).ok() != Some(operations.len()) {
        return Err(ReplayError::new(format!(
            "{source}: expected each of {size} key slots exactly once, observed {} operations",
            operations.len()
        )));
    }
    let mut slots: Vec<u64> = operations.values().map(|item| item.ordinal).collect();
    slots.sort_unstable();
    let complete = slots.iter().enumerate().all(|(idx, &slot)| {
        u64::try_from(idx).ok().and_then(|val| val.checked_add(1)) == Some(slot)
    });
    if !complete {
        return Err(ReplayError::new(format!(
            "{source}: expected each of {size} key slots exactly once, observed {slots:?}"
        )));
    }
    Ok(())
}

/// Verify an `--audit --samples 1` stdout transcript against all expected `(operation, digest)` contracts.
#[must_use]
pub fn verify_audit_report(
    contracts: &BTreeMap<(String, String), Contract>,
    stdout: &str,
) -> Vec<String> {
    let lines: Vec<&str> = stdout.lines().collect();
    let mut errors = Vec::new();
    let mut seen: BTreeSet<(String, String)> = BTreeSet::new();
    let mut passed = 0_usize;
    let mut failed = 0_usize;
    let mut current: Option<(String, String)> = None;
    let mut context = String::new();
    let mut rows: Vec<(&str, &str, &str)> = Vec::new();

    let body = lines.split_last().map_or(&[][..], |(_, prefix)| prefix);
    for &line in body {
        let fields: Vec<&str> = line.split('\t').collect();
        let [
            "CHECK",
            status @ ("PASS" | "FAIL"),
            operation,
            stage,
            detail,
        ] = fields.as_slice()
        else {
            let preview: String = line.chars().take(100).collect();
            errors.push(format!("unexpected output {preview}"));
            continue;
        };
        if *status == "PASS" {
            passed += 1;
        } else {
            failed += 1;
        }
        if *stage == "capture" {
            finish_audit_capture(contracts, current.as_ref(), &context, &rows, &mut errors);
            current = None;
            rows.clear();
            let Some((corpus, digest)) = parse_capture_detail(detail).filter(|_| *status == "PASS")
            else {
                let preview: String = detail.chars().take(100).collect();
                errors.push(format!("{operation} invalid capture {preview}"));
                continue;
            };
            let identity = ((*operation).to_owned(), digest.to_owned());
            if !contracts.contains_key(&identity) || seen.contains(&identity) {
                errors.push(format!(
                    "{operation}@{} unexpected or duplicate capture",
                    short_digest(digest)
                ));
                continue;
            }
            let _inserted: bool = seen.insert(identity.clone());
            current = Some(identity);
            context = corpus.map_or_else(
                || "sample=1 ".to_owned(),
                |name| format!("corpus={name} sample=1 "),
            );
        } else if current
            .as_ref()
            .is_none_or(|(op, _)| op.as_str() != *operation)
        {
            errors.push(format!("{operation} orphan check {stage}"));
        } else {
            rows.push((*status, *stage, *detail));
        }
    }
    finish_audit_capture(contracts, current.as_ref(), &context, &rows, &mut errors);
    for (operation, digest) in contracts.keys() {
        if !seen.contains(&(operation.clone(), digest.clone())) {
            errors.push(format!(
                "{operation}@{} missing capture",
                short_digest(digest)
            ));
        }
    }
    let expected_summary = format!("CHECK-SUMMARY\tpassed={passed}\tfailed=0");
    if failed > 0 || lines.last().copied() != Some(expected_summary.as_str()) {
        errors.push(format!(
            "inconsistent or failed summary ({failed} failed checks)"
        ));
    }
    errors
}

/// Flush one completed capture block inside `verify_audit_report`.
fn finish_audit_capture(
    contracts: &BTreeMap<(String, String), Contract>,
    current: Option<&(String, String)>,
    context: &str,
    rows: &[(&str, &str, &str)],
    errors: &mut Vec<String>,
) {
    let Some((operation, digest)) = current else {
        return;
    };
    if let Some(contract) = contracts.get(&(operation.clone(), digest.clone()))
        && let Err(error) = verify_audit_sample(contract, context, rows)
    {
        errors.push(format!("{operation}@{} {error}", short_digest(digest)));
    }
}

/// Return the 10-character display prefix of a SHA-256 hex digest.
fn short_digest(digest: &str) -> &str {
    digest.get(..10).unwrap_or(digest)
}

/// Verify a single audit capture's positive control followed by a valid `audit.wrong-answer` verdict.
fn verify_audit_sample(
    contract: &Contract,
    context: &str,
    rows: &[(&str, &str, &str)],
) -> Result<(), ReplayError> {
    let checks = verify_checks(contract, context, rows, true)?;
    if rows.last().map(|row| row.1) != Some("audit.wrong-answer") {
        return Err(ReplayError::new("missing final wrong-answer verdict"));
    }
    let verdict = checks
        .get("audit.wrong-answer")
        .copied()
        .ok_or_else(|| ReplayError::new("missing final wrong-answer verdict"))?;
    let Some(names) = verdict.strip_prefix("rejected=") else {
        return Err(ReplayError::new("invalid rejected outputs"));
    };
    let rejected: Vec<&str> = names.split(',').collect();
    let unique: BTreeSet<&str> = rejected.iter().copied().collect();
    if unique.len() != rejected.len() || !unique.iter().all(|name| contract.outputs.contains(*name))
    {
        return Err(ReplayError::new("invalid rejected outputs"));
    }
    Ok(())
}

/// Extract operator identifiers from a parsed `case.toml`.
///
/// # Errors
///
/// Returns [`ReplayError`] if `[operations]` is missing or not a TOML table.
pub fn operator_identities(capture: &toml::Table) -> Result<BTreeSet<String>, ReplayError> {
    let ops = capture
        .get("operations")
        .and_then(toml::Value::as_table)
        .ok_or_else(|| ReplayError::new("case.toml must declare an [operations] table"))?;
    let mut out = BTreeSet::new();
    for (key, val) in ops {
        if val.is_integer() && is_operator_ident(key) {
            let _inserted: bool = out.insert(key.clone());
        }
    }
    Ok(out)
}

/// Check `[a-z][a-z0-9_]*(\.[a-z][a-z0-9_]*)*` operator identifier syntax.
fn is_operator_ident(name: &str) -> bool {
    !name.is_empty() && name.split('.').all(is_ident_segment)
}

/// Check `[a-z][a-z0-9_]*` syntax for a single dot-separated identifier segment.
fn is_ident_segment(segment: &str) -> bool {
    let mut bytes = segment.bytes();
    let Some(first) = bytes.next() else {
        return false;
    };
    first.is_ascii_lowercase()
        && bytes.all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
}

/// Read a required string field from a TOML table.
pub(super) fn table_str<'a>(
    table: &'a toml::Table,
    key: &str,
    operation: &str,
) -> Result<&'a str, ReplayError> {
    table
        .get(key)
        .and_then(toml::Value::as_str)
        .ok_or_else(|| ReplayError::new(format!("{operation}: missing or non-string {key}")))
}

/// Read a required non-negative integer field from a TOML table.
pub(super) fn table_u64(
    table: &toml::Table,
    key: &str,
    operation: &str,
) -> Result<u64, ReplayError> {
    let val = table
        .get(key)
        .ok_or_else(|| ReplayError::new(format!("{operation}: missing {key}")))?;
    value_u64(val, operation, key)
}

/// Convert a TOML integer value to `u64`.
pub(super) fn value_u64(
    value: &toml::Value,
    operation: &str,
    key: &str,
) -> Result<u64, ReplayError> {
    let integer = value
        .as_integer()
        .ok_or_else(|| ReplayError::new(format!("{operation}: {key} must be an integer")))?;
    u64::try_from(integer).map_err(|error| {
        ReplayError::new(format!("{operation}: {key} must be non-negative ({error})"))
    })
}
