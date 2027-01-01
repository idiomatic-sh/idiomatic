//! BMF, Markdown, JSON report output, and terminal table rendering for the E2E gate.

use super::{GateRow, format_error};
use std::env;
use std::fmt::Write as _;
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

// ---------------------------------------------------------------------------
// BMF, Markdown, JSON report output & table rendering
// ---------------------------------------------------------------------------

fn round_decimals(value: f64, decimals: i32) -> f64 {
    let factor = 10_f64.powi(decimals);
    (value.max(0.0) * factor).round() / factor
}

/// Encode gate measurements in Asymptote Bencher Metric Format (BMF).
pub fn format_bmf(rows: &[GateRow]) -> serde_json::Value {
    let mut doc = serde_json::Map::new();
    let mut bench_name = String::with_capacity(64);
    for row in rows {
        let pass_slug = row.pass.replace(' ', "-");
        bench_name.clear();
        write!(&mut bench_name, "{}/{pass_slug}", row.target).unwrap_or(());
        doc.insert(
            std::mem::take(&mut bench_name),
            serde_json::json!({
                "cpu_s": { "value": round_decimals(row.cpu_s, 6) },
                "peak_rss_mb": { "value": round_decimals(row.rss_mb, 3) },
                "process_cpu_s": { "value": round_decimals(row.process_cpu_s, 6) },
                "process_wall_s": { "value": round_decimals(row.process_wall_s, 6) },
                "wall_s": { "value": round_decimals(row.wall_s, 6) },
            }),
        );
    }
    serde_json::Value::Object(doc)
}

/// Render a structured Markdown summary report for nightly artifacts and step summaries.
pub fn format_markdown_report(
    mode: &str,
    corpus_source: &str,
    rows: &[GateRow],
    failures: &[String],
    total_wall_s: f64,
) -> String {
    let verdict = if failures.is_empty() { "PASS" } else { "FAIL" };
    let cpus = std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get);
    let passed = rows.iter().filter(|r| r.ok).count();
    let mut out = String::with_capacity(1024);
    writeln!(out, "# Ryo E2E Ecosystem Parity & Perf Report ({verdict})").unwrap_or(());
    writeln!(out).unwrap_or(());
    writeln!(out, "- **Mode**: `{mode}`").unwrap_or(());
    writeln!(out, "- **Corpus source**: `{corpus_source}`").unwrap_or(());
    writeln!(
        out,
        "- **Host**: `{}/{}` (`{cpus}` CPUs)",
        env::consts::OS,
        env::consts::ARCH
    )
    .unwrap_or(());
    writeln!(out, "- **Total gate wall time**: `{total_wall_s:.2}s`").unwrap_or(());
    writeln!(out, "- **Checks**: `{passed}/{}` passed", rows.len()).unwrap_or(());
    writeln!(out).unwrap_or(());
    writeln!(
        out,
        "| Target | Pass | Files | Rules | Parity | Lint wall (s) | Lint CPU (s) | Peak RSS (MB) | Determinism | Status |"
    ).unwrap_or(());
    writeln!(
        out,
        "| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | --- | --- |"
    )
    .unwrap_or(());
    for row in rows {
        let status = if row.ok { "PASS" } else { "FAIL" };
        writeln!(
            out,
            "| `{}` | {} | {} | {} | {} | {:.3} / {:.2} | {:.3} | {:.1} / {:.0} | {} | {} |",
            row.target,
            row.pass,
            row.files,
            row.rules,
            row.parity,
            row.wall_s,
            row.wall_budget_s,
            row.cpu_s,
            row.rss_mb,
            row.rss_budget_mb,
            row.det,
            status
        )
        .unwrap_or(());
    }
    let oracle_rows: Vec<&GateRow> = rows.iter().filter(|r| r.oracle.is_some()).collect();
    if !oracle_rows.is_empty() {
        writeln!(out).unwrap_or(());
        writeln!(out, "## Diagnostic Oracle Parity").unwrap_or(());
        writeln!(out).unwrap_or(());
        for row in oracle_rows {
            if let Some(ref ora) = row.oracle {
                writeln!(
                    out,
                    "- **`{}`**: actual=`{}`, oracle=`{}`, exact_match=`{}`, missing=`{}`, extra=`{}`",
                    row.target,
                    ora.actual_count,
                    ora.oracle_count,
                    ora.exact_match,
                    ora.missing,
                    ora.extra
                ).unwrap_or(());
            }
        }
    }
    if !failures.is_empty() {
        writeln!(out).unwrap_or(());
        writeln!(out, "## Failures").unwrap_or(());
        writeln!(out).unwrap_or(());
        for msg in failures {
            writeln!(out, "- {msg}").unwrap_or(());
        }
    }
    out
}

/// Persist structured JSON, Markdown, and BMF reports into `report_dir` (and `$GITHUB_STEP_SUMMARY`).
pub fn write_reports(
    report_dir: &Path,
    mode: &str,
    corpus_source: &str,
    rows: &[GateRow],
    failures: &[String],
    total_wall_s: f64,
) -> Result<(), String> {
    let summary_path = env::var("GITHUB_STEP_SUMMARY")
        .ok()
        .filter(|path| !path.is_empty())
        .map(PathBuf::from);
    write_reports_with_summary(
        report_dir,
        mode,
        corpus_source,
        rows,
        failures,
        total_wall_s,
        summary_path.as_deref(),
    )
}

pub(super) fn write_reports_with_summary(
    report_dir: &Path,
    mode: &str,
    corpus_source: &str,
    rows: &[GateRow],
    failures: &[String],
    total_wall_s: f64,
    step_summary: Option<&Path>,
) -> Result<(), String> {
    fs::create_dir_all(report_dir).map_err(|err| {
        format_error(format_args!(
            "failed to create {}: {err}",
            report_dir.display()
        ))
    })?;
    let cpus = std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get);
    let generated_unix_s = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let payload = serde_json::json!({
        "generated_unix_s": generated_unix_s,
        "mode": mode,
        "corpus_source": corpus_source,
        "platform": {
            "os": env::consts::OS,
            "arch": env::consts::ARCH,
            "cpu_count": cpus,
        },
        "total_wall_s": round_decimals(total_wall_s, 3),
        "ok": failures.is_empty(),
        "rows": rows,
        "failures": failures,
    });
    let mut json_text = serde_json::to_string_pretty(&payload)
        .map_err(|err| format_error(format_args!("failed to serialize report.json: {err}")))?;
    json_text.push('\n');
    fs::write(report_dir.join("report.json"), &json_text)
        .map_err(|err| format_error(format_args!("failed to write report.json: {err}")))?;

    let markdown = format_markdown_report(mode, corpus_source, rows, failures, total_wall_s);
    fs::write(report_dir.join("report.md"), &markdown)
        .map_err(|err| format_error(format_args!("failed to write report.md: {err}")))?;

    let mut bmf_text = serde_json::to_string_pretty(&format_bmf(rows))
        .map_err(|err| format_error(format_args!("failed to serialize bmf.json: {err}")))?;
    bmf_text.push('\n');
    fs::write(report_dir.join("bmf.json"), &bmf_text)
        .map_err(|err| format_error(format_args!("failed to write bmf.json: {err}")))?;

    if let Some(summary_path) = step_summary
        && let Ok(mut file) = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(summary_path)
    {
        writeln!(file, "\n{markdown}").unwrap_or(());
    }
    Ok(())
}

pub(super) fn print_table(rows: &[GateRow], total_wall_s: f64) {
    let mut header = String::with_capacity(140);
    write!(
        &mut header,
        "{:<18} {:<9} {:>6} {:>5} {:>13} {:>16} {:>8} {:>10} {:>8} {:>18} {:>9} {:>6}",
        "Target",
        "Pass",
        "Files",
        "Rules",
        "Parity",
        "Lint wall (s)",
        "Lint CPU",
        "Proc wall",
        "Proc CPU",
        "Peak RSS (MB)",
        "Det",
        "Status"
    )
    .unwrap_or(());
    let sep = "-".repeat(header.len());
    println!("{sep}");
    println!("{header}");
    println!("{sep}");
    let mut wall_col = String::with_capacity(24);
    let mut rss_col = String::with_capacity(24);
    for row in rows {
        wall_col.clear();
        write!(&mut wall_col, "{:.3}/{:.2}", row.wall_s, row.wall_budget_s).unwrap_or(());
        rss_col.clear();
        write!(&mut rss_col, "{:.1}/{:.0}", row.rss_mb, row.rss_budget_mb).unwrap_or(());
        let status = if row.ok { "PASS" } else { "FAIL" };
        println!(
            "{:<18} {:<9} {:>6} {:>5} {:>13} {:>16} {:>8.3} {:>10.3} {:>8.3} {:>18} {:>9} {:>6}",
            row.target,
            row.pass,
            row.files,
            row.rules,
            row.parity,
            wall_col,
            row.cpu_s,
            row.process_wall_s,
            row.process_cpu_s,
            rss_col,
            row.det,
            status
        );
    }
    println!("{sep}");
    println!("Total gate wall time: {total_wall_s:.2}s (units: seconds, MB = 1024 KiB)");
}

pub(super) fn nightly_effective_workers(rows: &[GateRow], requested: usize) -> usize {
    rows.iter()
        .filter(|row| row.pass.starts_with("cold ") && row.pass != "cold 1w")
        .filter_map(|row| row.effective_workers)
        .min()
        .unwrap_or(requested)
}

pub(super) fn nightly_determinism(workers: usize) -> String {
    if workers <= 1 {
        String::from("cold 1w==warm 1w")
    } else {
        format_error(format_args!("1w=={workers}w==warm"))
    }
}
