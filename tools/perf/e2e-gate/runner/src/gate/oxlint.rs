//! Pure-Rust native Oxlint oracle generator for the E2E parity gate.

use super::{format_error, has_byte, read_bounded_string, sha256_file_hex, which_binary};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::fs;
use std::io::{BufWriter, Write};
use std::path::Path;
use std::process::Command;

// ---------------------------------------------------------------------------
// Pure-Rust native oxlint oracle (replaces tools/perf/e2e-gate/oxlint_oracle.py)
// ---------------------------------------------------------------------------

#[cfg(test)]
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct OracleFinding {
    pub(super) rule: String,
    pub(super) file: String,
    pub(super) start: usize,
    pub(super) end: usize,
}

#[derive(Serialize)]
pub(super) struct OracleFindingRef<'a> {
    pub(super) rule: &'a str,
    pub(super) file: &'a str,
    pub(super) start: usize,
    pub(super) end: usize,
}

#[derive(Debug, Deserialize)]
pub(crate) struct WorkloadInventoryItem {
    files: Vec<String>,
    rules: Vec<String>,
}

enum OxlintParseError {
    Unclassified,
    MissingFilename,
    MissingSpan,
    InvalidSpan,
}

fn extract_oxlint_finding(
    diagnostic: &serde_json::Value,
) -> Result<(&str, &str, &str, usize, usize), OxlintParseError> {
    let Some(code) = diagnostic.get("code").and_then(serde_json::Value::as_str) else {
        return Err(OxlintParseError::Unclassified);
    };
    let Some((prefix, inner)) = code
        .split_once('(')
        .and_then(|(left, right)| right.strip_suffix(')').map(|name| (left, name)))
        .filter(|(left, name)| {
            !left.is_empty()
                && !name.is_empty()
                && !has_byte(left, b')')
                && !has_byte(name, b'(')
                && !has_byte(name, b')')
        })
    else {
        return Err(OxlintParseError::Unclassified);
    };
    let Some(file) = diagnostic
        .get("filename")
        .and_then(serde_json::Value::as_str)
    else {
        return Err(OxlintParseError::MissingFilename);
    };
    let Some(span) = diagnostic
        .get("labels")
        .and_then(serde_json::Value::as_array)
        .and_then(|labels| labels.first())
        .and_then(|label| label.get("span"))
    else {
        return Err(OxlintParseError::MissingSpan);
    };
    let Some(start_i64) = span.get("offset").and_then(serde_json::Value::as_i64) else {
        return Err(OxlintParseError::InvalidSpan);
    };
    let Some(len_i64) = span.get("length").and_then(serde_json::Value::as_i64) else {
        return Err(OxlintParseError::InvalidSpan);
    };
    if start_i64 < 0 || len_i64 < 0 {
        return Err(OxlintParseError::InvalidSpan);
    }
    let Ok(start) = usize::try_from(start_i64) else {
        return Err(OxlintParseError::InvalidSpan);
    };
    let Ok(length) = usize::try_from(len_i64) else {
        return Err(OxlintParseError::InvalidSpan);
    };
    Ok((prefix, inner, file, start, start + length))
}

#[cfg(test)]
pub(crate) fn parse_oxlint_finding(
    diagnostic: &serde_json::Value,
    files: &BTreeSet<String>,
    rules: &BTreeSet<String>,
) -> Result<OracleFinding, String> {
    let (prefix, inner, file, start, end) =
        extract_oxlint_finding(diagnostic).map_err(|kind| match kind {
            OxlintParseError::Unclassified => format_error(format_args!(
                "oxlint returned an unclassified diagnostic: {diagnostic}"
            )),
            OxlintParseError::MissingFilename => format_error(format_args!(
                "oxlint diagnostic missing filename: {diagnostic}"
            )),
            OxlintParseError::MissingSpan => format_error(format_args!(
                "oxlint diagnostic missing primary label span: {diagnostic}"
            )),
            OxlintParseError::InvalidSpan => {
                let span = diagnostic
                    .get("labels")
                    .and_then(serde_json::Value::as_array)
                    .and_then(|labels| labels.first())
                    .and_then(|label| label.get("span"));
                match span {
                    Some(s) => format_error(format_args!("invalid oxlint span: {s}")),
                    None => format_error(format_args!("invalid oxlint span: {diagnostic}")),
                }
            }
        })?;
    let mut rule = String::with_capacity(prefix.len() + 1 + inner.len());
    rule.push_str(prefix);
    rule.push('.');
    rule.push_str(inner);
    if !rules.contains(&rule) || !files.contains(file) {
        return Err(format_error(format_args!(
            "oxlint reported a finding outside the workload: {file} {rule}"
        )));
    }
    Ok(OracleFinding {
        rule,
        file: file.to_owned(),
        start,
        end,
    })
}

pub(crate) fn generate_oxlint_oracle(
    pack: &Path,
    root: &Path,
    output: &Path,
    inventory: &[WorkloadInventoryItem],
    error_fixture: Option<&Path>,
) -> Result<(), String> {
    let manifest_raw = read_bounded_string(&pack.join("benchmark.toml")).map_err(|err| {
        format_error(format_args!(
            "failed to read {}/benchmark.toml: {err}",
            pack.display()
        ))
    })?;
    let manifest: toml::Table = toml::from_str(&manifest_raw).map_err(|err| {
        format_error(format_args!(
            "invalid {}/benchmark.toml: {err}",
            pack.display()
        ))
    })?;
    let expected_shas: Vec<&str> = manifest
        .get("sha256")
        .and_then(toml::Value::as_array)
        .map(|arr| arr.iter().filter_map(toml::Value::as_str).collect())
        .unwrap_or_default();
    let version = manifest
        .get("version")
        .and_then(toml::Value::as_str)
        .unwrap_or("unknown");
    let binary = which_binary("oxlint").ok_or_else(|| {
        format_error(format_args!(
            "install oxlint {version} pinned by {}/benchmark.toml",
            pack.display()
        ))
    })?;
    let actual_sha = sha256_file_hex(&binary)?;
    if !expected_shas.iter().any(|sha| *sha == actual_sha) {
        return Err(format_error(format_args!(
            "install oxlint {version} pinned by {}/benchmark.toml",
            pack.display()
        )));
    }
    let [workload] = inventory else {
        return Err(format_error(format_args!(
            "expected 1 workload inventory entry, got {}",
            inventory.len()
        )));
    };
    let files: BTreeSet<String> = workload.files.iter().cloned().collect();
    let rules: BTreeSet<String> = workload.rules.iter().cloned().collect();
    let manifest_defaults: BTreeSet<String> = manifest
        .get("defaults")
        .and_then(toml::Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(toml::Value::as_str)
                .map(ToOwned::to_owned)
                .collect()
        })
        .unwrap_or_default();
    if rules != manifest_defaults {
        return Err(String::from(
            "resolved workload differs from the pinned oxlint rule inventory",
        ));
    }
    if files.is_empty()
        || rules.is_empty()
        || files.len() != workload.files.len()
        || rules.len() != workload.rules.len()
    {
        return Err(String::from(
            "expected a nonempty inventory with unique files and rules",
        ));
    }

    let config_path = output.with_extension("oxlintrc.json");
    let mut oxlint_rules = serde_json::Map::new();
    for rule in &rules {
        let stripped = rule.strip_prefix("eslint.").unwrap_or(rule);
        let key = stripped.replacen('.', "/", 1);
        oxlint_rules.insert(key, serde_json::Value::from("warn"));
    }
    let config_json = serde_json::json!({
        "categories": { "correctness": "off" },
        "rules": oxlint_rules,
    });
    fs::write(
        &config_path,
        serde_json::to_string(&config_json).map_err(|err| err.to_string())?,
    )
    .map_err(|err| {
        format_error(format_args!(
            "failed to write {}: {err}",
            config_path.display()
        ))
    })?;
    let resolved_config = config_path.canonicalize().unwrap_or(config_path);
    let base_args = [
        String::from("-c"),
        resolved_config.display().to_string(),
        String::from("--disable-nested-config"),
        String::from("--no-ignore"),
    ];

    let print_cfg = Command::new(&binary)
        .args(&base_args)
        .arg("--print-config")
        .current_dir(root)
        .output()
        .map_err(|err| format_error(format_args!("oxlint --print-config failed: {err}")))?;
    if !print_cfg.status.success() {
        return Err(format_error(format_args!(
            "oxlint --print-config exited {}: {}",
            print_cfg.status,
            String::from_utf8_lossy(&print_cfg.stderr)
        )));
    }
    let settings: serde_json::Value = serde_json::from_slice(&print_cfg.stdout)
        .map_err(|err| format_error(format_args!("invalid oxlint --print-config JSON: {err}")))?;
    let mut enabled = BTreeSet::new();
    let mut norm_buf = String::with_capacity(64);
    if let Some(map) = settings.get("rules").and_then(serde_json::Value::as_object) {
        for (key, severity) in map {
            if severity.as_str() != Some("off") {
                norm_buf.clear();
                if let Some((prefix, rest)) = key.split_once('/') {
                    norm_buf.push_str(prefix);
                    norm_buf.push('.');
                    norm_buf.push_str(rest);
                } else {
                    norm_buf.push_str("eslint.");
                    norm_buf.push_str(key);
                }
                enabled.insert(std::mem::take(&mut norm_buf));
            }
        }
    }
    if enabled != rules {
        let diff: Vec<&String> = enabled.symmetric_difference(&rules).collect();
        return Err(format_error(format_args!(
            "oxlint enabled a different rule set: {diff:?}"
        )));
    }

    let sorted_files: Vec<&String> = files.iter().collect();
    let debug_files = Command::new(&binary)
        .args(&base_args)
        .arg("--debug=files")
        .arg("--")
        .args(&sorted_files)
        .current_dir(root)
        .output()
        .map_err(|err| format_error(format_args!("oxlint --debug=files failed: {err}")))?;
    if !debug_files.status.success() {
        return Err(format_error(format_args!(
            "oxlint --debug=files exited {}: {}",
            debug_files.status,
            String::from_utf8_lossy(&debug_files.stderr)
        )));
    }
    let mut listed: Vec<String> = String::from_utf8_lossy(&debug_files.stdout)
        .lines()
        .map(ToOwned::to_owned)
        .collect();
    listed.sort_unstable();
    let expected_sorted: Vec<String> = files.iter().cloned().collect();
    if listed != expected_sorted {
        return Err(String::from("oxlint selected different files"));
    }

    let proc_out = Command::new(&binary)
        .args(&base_args)
        .arg("--format=json")
        .arg("--")
        .args(&sorted_files)
        .current_dir(root)
        .output()
        .map_err(|err| format_error(format_args!("oxlint --format=json failed: {err}")))?;
    let rc = proc_out.status.code().unwrap_or(2);
    if rc != 0 && rc != 1 {
        return Err(format_error(format_args!(
            "oxlint failed ({rc}): {}",
            String::from_utf8_lossy(&proc_out.stderr)
        )));
    }
    let result: serde_json::Value = serde_json::from_slice(&proc_out.stdout)
        .map_err(|err| format_error(format_args!("invalid oxlint JSON output: {err}")))?;
    let num_files = result
        .get("number_of_files")
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(0) as usize;
    let num_rules = result
        .get("number_of_rules")
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(0) as usize;
    if (num_files, num_rules) != (files.len(), rules.len()) {
        return Err(String::from(
            "oxlint execution counts differ from the resolved workload",
        ));
    }

    let mut input_errors: Vec<String> = Vec::with_capacity(16);
    let out_raw = fs::File::create(output).map_err(|err| {
        format_error(format_args!("failed to create {}: {err}", output.display()))
    })?;
    let mut out_file = BufWriter::new(out_raw);
    let mut rule_buf = String::with_capacity(64);
    let mut err_buf = String::with_capacity(128);
    let mut json_buf: Vec<u8> = Vec::with_capacity(256);
    if let Some(diags) = result
        .get("diagnostics")
        .and_then(serde_json::Value::as_array)
    {
        for diag in diags {
            let has_code = diag
                .get("code")
                .and_then(serde_json::Value::as_str)
                .is_some_and(|c| !c.is_empty());
            if !has_code
                && diag.get("severity").and_then(serde_json::Value::as_str) == Some("error")
            {
                let fname = diag
                    .get("filename")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("");
                if !BTreeSet::contains(&files, fname) {
                    err_buf.clear();
                    write!(
                        &mut err_buf,
                        "unexpected input error outside workload: {diag}"
                    )
                    .unwrap_or(());
                    return Err(err_buf);
                }
                let spans: Vec<[i64; 2]> = diag
                    .get("labels")
                    .and_then(serde_json::Value::as_array)
                    .map(|labels| {
                        labels
                            .iter()
                            .filter_map(|label| label.get("span"))
                            .filter_map(|span| {
                                Some([span.get("offset")?.as_i64()?, span.get("length")?.as_i64()?])
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                let err_val = serde_json::json!({
                    "file": fname,
                    "message": diag.get("message").and_then(serde_json::Value::as_str).unwrap_or(""),
                    "spans": spans,
                });
                json_buf.clear();
                if let Err(err) = serde_json::to_writer(&mut json_buf, &err_val) {
                    err_buf.clear();
                    write!(&mut err_buf, "{err}").unwrap_or(());
                    return Err(err_buf);
                }
                match String::from_utf8(std::mem::take(&mut json_buf)) {
                    Ok(line) => input_errors.push(line),
                    Err(err) => {
                        err_buf.clear();
                        write!(&mut err_buf, "{err}").unwrap_or(());
                        return Err(err_buf);
                    }
                }
            } else {
                let (prefix, inner, file, start, end) = match extract_oxlint_finding(diag) {
                    Ok(parsed) => parsed,
                    Err(OxlintParseError::Unclassified) => {
                        err_buf.clear();
                        write!(
                            &mut err_buf,
                            "oxlint returned an unclassified diagnostic: {diag}"
                        )
                        .unwrap_or(());
                        return Err(err_buf);
                    }
                    Err(OxlintParseError::MissingFilename) => {
                        err_buf.clear();
                        write!(&mut err_buf, "oxlint diagnostic missing filename: {diag}")
                            .unwrap_or(());
                        return Err(err_buf);
                    }
                    Err(OxlintParseError::MissingSpan) => {
                        err_buf.clear();
                        write!(
                            &mut err_buf,
                            "oxlint diagnostic missing primary label span: {diag}"
                        )
                        .unwrap_or(());
                        return Err(err_buf);
                    }
                    Err(OxlintParseError::InvalidSpan) => {
                        err_buf.clear();
                        write!(&mut err_buf, "invalid oxlint span: {diag}").unwrap_or(());
                        return Err(err_buf);
                    }
                };
                rule_buf.clear();
                rule_buf.push_str(prefix);
                rule_buf.push('.');
                rule_buf.push_str(inner);
                if !BTreeSet::contains(&rules, &rule_buf) || !BTreeSet::contains(&files, file) {
                    err_buf.clear();
                    write!(
                        &mut err_buf,
                        "oxlint reported a finding outside the workload: {file} {rule_buf}"
                    )
                    .unwrap_or(());
                    return Err(err_buf);
                }
                let row = OracleFindingRef {
                    rule: &rule_buf,
                    file,
                    start,
                    end,
                };
                if let Err(err) = serde_json::to_writer(&mut out_file, &row) {
                    err_buf.clear();
                    write!(&mut err_buf, "{err}").unwrap_or(());
                    return Err(err_buf);
                }
                if let Err(err) = writeln!(out_file) {
                    err_buf.clear();
                    write!(&mut err_buf, "failed writing oracle: {err}").unwrap_or(());
                    return Err(err_buf);
                }
            }
        }
    }
    out_file
        .flush()
        .map_err(|err| format_error(format_args!("failed flushing oracle: {err}")))?;
    input_errors.sort_unstable();
    let mut expected_errors: Vec<String> = match error_fixture {
        Some(path) => read_bounded_string(path)?
            .lines()
            .map(ToOwned::to_owned)
            .collect(),
        None => Vec::new(),
    };
    expected_errors.sort_unstable();
    if input_errors != expected_errors {
        return Err(format_error(format_args!(
            "oxlint input errors differ from the corpus fixture: {input_errors:?}"
        )));
    }
    Ok(())
}
