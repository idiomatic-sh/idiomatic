//! Pure-SDK Canonical Pack Hygiene & Compile-Time Perf-Gate Auditor (`e2e-shootout pack-hygiene`).
//!
//! Audits all 18 canonical benchmark linter packs (or a custom `--pack-dir`) strictly through the
//! public `ryo_binding_starlark` + `ryo_sdk` boundary:
//!   1. Discovers every `rules/<name>/query.star` rule and loads pack libraries + rules via
//!      `ryo_binding_starlark::factory::new()`.
//!   2. Compiles every pack via `ryo_sdk::factory::new(...)` so all 6 hard compile-time perf gates
//!      (forbidding unkeyed sibling scans, up-then-fan-out, except-root, nearest-nesting, nested
//!      descendant scans, and unbounded multi-descendant scans) are enforced structurally.
//!   3. Executes each compiled pack against a valid smoke input via `Program::query(Files::Memory(...))`
//!      and verifies zero parser rejections.

use crate::gate::locate_repo_root;
use crate::{discover_rule_names, load_starlark_libraries, load_starlark_rules};
use instrumentation::Off as InstrumentsOff;
use ryo_python::settings::{Settings as PythonSettings, TargetVersion};
use ryo_sdk::query::{
    Cache, Client as _, FileBytes, FilePath, Files, Program as _, Rule, Settings, SourceFile,
    Workers,
};
use std::fmt::Write as _;
use std::fs;
use std::io::Read as _;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};

const MAX_QUERY_FILE_BYTES: u64 = 16 * 1024 * 1024;
const MAX_SCRATCH_BYTES: usize = 64 * 1024;
const MAX_SCRATCH_ITEMS: usize = 1024;

struct CanonicalPack {
    lang_dir: &'static str,
    linter_dir: &'static str,
    mode: &'static str,
    smoke_ext: &'static str,
    smoke_content: &'static str,
}

#[cfg(test)]
pub(crate) fn canonical_modes() -> impl Iterator<Item = &'static str> {
    CANONICAL_PACKS.iter().map(|pack| pack.mode)
}

const CANONICAL_PACKS: [CanonicalPack; 18] = [
    CanonicalPack {
        lang_dir: "bash",
        linter_dir: "shellcheck",
        mode: "bash",
        smoke_ext: "sh",
        smoke_content: "echo ok\n",
    },
    CanonicalPack {
        lang_dir: "css",
        linter_dir: "stylelint",
        mode: "css",
        smoke_ext: "css",
        smoke_content: "a { color: red; }\n",
    },
    CanonicalPack {
        lang_dir: "elixir",
        linter_dir: "credo",
        mode: "elixir",
        smoke_ext: "ex",
        smoke_content: "defmodule M do end\n",
    },
    CanonicalPack {
        lang_dir: "go",
        linter_dir: "revive",
        mode: "go",
        smoke_ext: "go",
        smoke_content: "package p\n",
    },
    CanonicalPack {
        lang_dir: "haskell",
        linter_dir: "hlint",
        mode: "haskell",
        smoke_ext: "hs",
        smoke_content: "module M where\n",
    },
    CanonicalPack {
        lang_dir: "html",
        linter_dir: "html-validate",
        mode: "html",
        smoke_ext: "html",
        smoke_content: "<!DOCTYPE html><html><body></body></html>\n",
    },
    CanonicalPack {
        lang_dir: "json",
        linter_dir: "eslint-json",
        mode: "json",
        smoke_ext: "json",
        smoke_content: "{}\n",
    },
    CanonicalPack {
        lang_dir: "json",
        linter_dir: "vacuum",
        mode: "json-vacuum",
        smoke_ext: "json",
        smoke_content: "{}\n",
    },
    CanonicalPack {
        lang_dir: "markdown",
        linter_dir: "markdownlint",
        mode: "markdown",
        smoke_ext: "md",
        smoke_content: "# Title\n",
    },
    CanonicalPack {
        lang_dir: "markdown",
        linter_dir: "vale",
        mode: "vale",
        smoke_ext: "md",
        smoke_content: "# Title\n",
    },
    CanonicalPack {
        lang_dir: "python",
        linter_dir: "ruff",
        mode: "python",
        smoke_ext: "py",
        smoke_content: "x = 1\n",
    },
    CanonicalPack {
        lang_dir: "rust",
        linter_dir: "clippy",
        mode: "rust",
        smoke_ext: "rs",
        smoke_content: "fn f() {}\n",
    },
    CanonicalPack {
        lang_dir: "rust",
        linter_dir: "tastemaker",
        mode: "tastemaker",
        smoke_ext: "rs",
        smoke_content: "fn f() {}\n",
    },
    CanonicalPack {
        lang_dir: "sql",
        linter_dir: "sqlfluff",
        mode: "sql",
        smoke_ext: "sql",
        smoke_content: "SELECT 1;\n",
    },
    CanonicalPack {
        lang_dir: "toml",
        linter_dir: "taplo",
        mode: "toml",
        smoke_ext: "toml",
        smoke_content: "a = 1\n",
    },
    CanonicalPack {
        lang_dir: "typescript",
        linter_dir: "oxlint",
        mode: "typescript",
        smoke_ext: "ts",
        smoke_content: "export const x = 1;\n",
    },
    CanonicalPack {
        lang_dir: "yaml",
        linter_dir: "vacuum",
        mode: "yaml-vacuum",
        smoke_ext: "yaml",
        smoke_content: "a: 1\n",
    },
    CanonicalPack {
        lang_dir: "yaml",
        linter_dir: "yamllint",
        mode: "yaml",
        smoke_ext: "yaml",
        smoke_content: "a: 1\n",
    },
];

#[inline]
fn format_msg(args: std::fmt::Arguments<'_>) -> String {
    let mut buf = String::with_capacity(96);
    if buf.write_fmt(args).is_err() {
        unreachable!("writing to String is infallible");
    }
    buf
}

struct PackHygieneCli {
    pack_dir: Option<PathBuf>,
    mode: Option<String>,
    ratchet: bool,
    enforce: bool,
}

fn parse_pack_hygiene_cli(args: &[String]) -> Result<PackHygieneCli, String> {
    let mut pack_dir: Option<&str> = None;
    let mut mode: Option<&str> = None;
    let mut ratchet = false;
    let mut enforce = false;
    let mut missing_err: Option<&'static str> = None;
    let mut unknown_arg: Option<&str> = None;
    let mut i = 0_usize;
    while i < args.len() {
        match args[i].as_str() {
            "--ratchet" => ratchet = true,
            "--enforce" => enforce = true,
            "--pack-dir" => {
                i += 1;
                let Some(val) = args.get(i) else {
                    missing_err = Some("missing value for --pack-dir");
                    break;
                };
                pack_dir = Some(val.as_str());
            }
            "--mode" => {
                i += 1;
                let Some(val) = args.get(i) else {
                    missing_err = Some("missing value for --mode");
                    break;
                };
                mode = Some(val.as_str());
            }
            "--timeout" => {
                i += 1;
                if args.get(i).is_none() {
                    missing_err = Some("missing value for --timeout");
                    break;
                }
            }
            "--help" | "-h" => {
                println!(
                    "Usage: e2e-shootout pack-hygiene [--ratchet] [--enforce] [--pack-dir <dir> --mode <mode>]"
                );
                std::process::exit(0);
            }
            other => {
                unknown_arg = Some(other);
                break;
            }
        }
        i += 1;
    }
    if let Some(msg) = missing_err {
        return Err(String::from(msg));
    }
    if let Some(other) = unknown_arg {
        return Err(format_msg(format_args!(
            "unknown pack-hygiene argument: {other}"
        )));
    }
    if pack_dir.is_some() && mode.is_none() {
        return Err(String::from("--pack-dir requires --mode <mode>"));
    }
    Ok(PackHygieneCli {
        pack_dir: pack_dir.map(PathBuf::from),
        mode: mode.map(String::from),
        ratchet,
        enforce,
    })
}

struct PackAuditReport {
    pack_id: String,
    mode: String,
    rule_count: usize,
    smoke_hits: usize,
    error: Option<String>,
}

fn compile_and_smoke(
    mode: &str,
    rules: Vec<Rule>,
    smoke_file: &str,
    smoke_content: &str,
) -> Result<usize, String> {
    let settings = Settings {
        workers: Workers(NonZeroUsize::MIN),
        cache: Cache::Off,
    };
    let files = Files::Memory(vec![SourceFile::from((
        FilePath::from(smoke_file),
        FileBytes(smoke_content.as_bytes().to_vec()),
    ))]);
    macro_rules! check_provider {
        ($provider_expr:expr) => {{
            let provider = $provider_expr;
            let client = ryo_sdk::factory::new(settings, &provider);
            let program = client
                .compile(rules)
                .map_err(|err| format_msg(format_args!("compile failed: {err}")))?;
            let report = program
                .query(files)
                .map_err(|err| format_msg(format_args!("smoke query failed: {err}")))?;
            if !report.rejected_files.is_empty() {
                return Err(String::from("smoke file was syntax-rejected"));
            }
            Ok(report.results.len())
        }};
    }
    match mode {
        "bash" => check_provider!(ryo_bash::factory::new(
            InstrumentsOff,
            ryo_bash::settings::Settings::latest(),
        )),
        "css" => check_provider!(ryo_css::factory::new(InstrumentsOff)),
        "elixir" => check_provider!(ryo_elixir::factory::new(InstrumentsOff)),
        "go" => check_provider!(ryo_go::factory::new(InstrumentsOff)),
        "haskell" => check_provider!(ryo_haskell::factory::new(
            InstrumentsOff,
            ryo_haskell::settings::Settings::latest(),
        )),
        "html" => check_provider!(ryo_html::factory::new(InstrumentsOff)),
        "json" | "json-vacuum" => check_provider!(ryo_json::factory::new(InstrumentsOff)),
        "markdown" | "vale" => check_provider!(ryo_markdown::factory::new(InstrumentsOff)),
        "python" => check_provider!(ryo_python::factory::new(
            InstrumentsOff,
            PythonSettings::new(TargetVersion::Py312),
        )),
        "rust" | "tastemaker" => check_provider!(ryo_rust::factory::new(InstrumentsOff)),
        "sql" => check_provider!(ryo_sql::factory::new(InstrumentsOff)),
        "toml" => check_provider!(ryo_toml::factory::new(InstrumentsOff)),
        "typescript" => check_provider!(ryo_typescript::factory::new(InstrumentsOff)),
        "yaml" | "yaml-vacuum" => check_provider!(ryo_yaml::factory::new(InstrumentsOff)),
        other => Err(format_msg(format_args!("unsupported pack mode: {other}"))),
    }
}

struct PackAuditor {
    path_buf: PathBuf,
    err_buf: String,
    source_arena: String,
    source_spans: Vec<(usize, usize)>,
}

impl PackAuditor {
    fn new() -> Self {
        Self {
            path_buf: PathBuf::with_capacity(256),
            err_buf: String::with_capacity(256),
            source_arena: String::with_capacity(64 * 1024),
            source_spans: Vec::with_capacity(128),
        }
    }

    fn load_rule_sources(&mut self, pack_dir: &Path, rule_names: &[String]) -> Result<(), String> {
        self.source_arena.clear();
        self.source_arena.shrink_to(MAX_SCRATCH_BYTES);
        self.source_spans.clear();
        self.source_spans.shrink_to(MAX_SCRATCH_ITEMS);
        self.path_buf.clear();
        self.path_buf.shrink_to(MAX_SCRATCH_BYTES);
        self.path_buf.push(pack_dir);
        self.path_buf.push("rules");

        for rule_name in rule_names {
            self.path_buf.push(rule_name);
            self.path_buf.push("query.star");
            let meta = match fs::metadata(&self.path_buf) {
                Ok(m) => m,
                Err(err) => {
                    self.err_buf.clear();
                    self.err_buf.shrink_to(MAX_SCRATCH_BYTES);
                    if write!(
                        &mut self.err_buf,
                        "failed to read {}: {err}",
                        self.path_buf.display()
                    )
                    .is_err()
                    {
                        unreachable!("writing to String is infallible");
                    }
                    return Err(std::mem::take(&mut self.err_buf));
                }
            };
            if meta.len() > MAX_QUERY_FILE_BYTES {
                self.err_buf.clear();
                self.err_buf.shrink_to(MAX_SCRATCH_BYTES);
                if write!(
                    &mut self.err_buf,
                    "query file {} exceeds max size ({} > {MAX_QUERY_FILE_BYTES} bytes)",
                    self.path_buf.display(),
                    meta.len()
                )
                .is_err()
                {
                    unreachable!("writing to String is infallible");
                }
                return Err(std::mem::take(&mut self.err_buf));
            }
            let file = match fs::File::open(&self.path_buf) {
                Ok(f) => f,
                Err(err) => {
                    self.err_buf.clear();
                    self.err_buf.shrink_to(MAX_SCRATCH_BYTES);
                    if write!(
                        &mut self.err_buf,
                        "failed to read {}: {err}",
                        self.path_buf.display()
                    )
                    .is_err()
                    {
                        unreachable!("writing to String is infallible");
                    }
                    return Err(std::mem::take(&mut self.err_buf));
                }
            };
            let start = self.source_arena.len();
            let mut limited = file.take(MAX_QUERY_FILE_BYTES);
            if let Err(err) = limited.read_to_string(&mut self.source_arena) {
                self.err_buf.clear();
                self.err_buf.shrink_to(MAX_SCRATCH_BYTES);
                if write!(
                    &mut self.err_buf,
                    "failed to read {}: {err}",
                    self.path_buf.display()
                )
                .is_err()
                {
                    unreachable!("writing to String is infallible");
                }
                return Err(std::mem::take(&mut self.err_buf));
            }
            self.source_spans.push((start, self.source_arena.len()));
            self.path_buf.pop();
            self.path_buf.pop();
        }
        Ok(())
    }

    fn audit_pack(
        &mut self,
        pack_id: &str,
        mode: &str,
        pack_dir: &Path,
        smoke_ext: &str,
        smoke_content: &str,
    ) -> Result<PackAuditReport, String> {
        let rule_names = discover_rule_names(pack_dir)?;
        if rule_names.is_empty() {
            return Ok(PackAuditReport {
                pack_id: pack_id.to_owned(),
                mode: mode.to_owned(),
                rule_count: 0,
                smoke_hits: 0,
                error: Some(String::from("pack contains zero rules")),
            });
        }
        self.load_rule_sources(pack_dir, &rule_names)?;
        let libraries = load_starlark_libraries(pack_dir, None, Some(pack_id))?;
        let rules = load_starlark_rules(
            rule_names
                .iter()
                .zip(self.source_spans.iter())
                .map(|(name, &(start, end))| (name.as_str(), &self.source_arena[start..end])),
            libraries,
        )?;
        let smoke_name = format_msg(format_args!("smoke.{smoke_ext}"));
        match compile_and_smoke(mode, rules, &smoke_name, smoke_content) {
            Ok(smoke_hits) => Ok(PackAuditReport {
                pack_id: pack_id.to_owned(),
                mode: mode.to_owned(),
                rule_count: rule_names.len(),
                smoke_hits,
                error: None,
            }),
            Err(err) => Ok(PackAuditReport {
                pack_id: pack_id.to_owned(),
                mode: mode.to_owned(),
                rule_count: rule_names.len(),
                smoke_hits: 0,
                error: Some(err),
            }),
        }
    }
}

fn smoke_defaults_for_mode(mode: &str) -> (&'static str, &'static str) {
    for pack in &CANONICAL_PACKS {
        if pack.mode == mode {
            return (pack.smoke_ext, pack.smoke_content);
        }
    }
    ("txt", "\n")
}

/// Entry point for `e2e-shootout pack-hygiene`.
pub(crate) fn run_pack_hygiene(args: &[String]) -> Result<(), String> {
    let cli = parse_pack_hygiene_cli(args)?;
    let mut auditor = PackAuditor::new();
    let mut reports = Vec::with_capacity(CANONICAL_PACKS.len());

    if let Some(pack_dir) = cli.pack_dir.as_deref() {
        let mode = cli.mode.as_deref().unwrap_or("rust");
        let (smoke_ext, smoke_content) = smoke_defaults_for_mode(mode);
        let pack_id = pack_dir
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("custom");
        reports.push(auditor.audit_pack(pack_id, mode, pack_dir, smoke_ext, smoke_content)?);
    } else {
        let repo_root = locate_repo_root()?;
        let adapters_dir = repo_root.join("projects/ryo/crates/languages/providers/adapters");
        let mut pack_id = String::with_capacity(64);
        let mut pack_dir = PathBuf::with_capacity(256);
        for pack in &CANONICAL_PACKS {
            pack_id.clear();
            if write!(&mut pack_id, "{}/{}", pack.lang_dir, pack.linter_dir).is_err() {
                unreachable!("writing to String is infallible");
            }
            pack_dir.clear();
            pack_dir.push(&adapters_dir);
            pack_dir.push(pack.lang_dir);
            pack_dir.push("benchmarks/linters");
            pack_dir.push(pack.linter_dir);
            reports.push(auditor.audit_pack(
                &pack_id,
                pack.mode,
                &pack_dir,
                pack.smoke_ext,
                pack.smoke_content,
            )?);
        }
    }

    println!("## Pack Hygiene & Compile-Time Perf-Gate Audit");
    println!();
    println!("| Pack | Mode | Rules | Smoke Hits | Status |");
    println!("|---|---|---:|---:|---|");
    let mut total_rules = 0_usize;
    let mut failure_count = 0_usize;
    for r in &reports {
        total_rules += r.rule_count;
        match &r.error {
            None => {
                println!(
                    "| {} | {} | {} | {} | OK |",
                    r.pack_id, r.mode, r.rule_count, r.smoke_hits
                );
            }
            Some(err) => {
                println!(
                    "| {} | {} | {} | — | **ERR**: {err} |",
                    r.pack_id, r.mode, r.rule_count
                );
                failure_count += 1;
            }
        }
    }
    println!();
    println!(
        "Audited {} pack(s), {total_rules} total rules, {failure_count} failure(s).",
        reports.len(),
    );

    if failure_count > 0 && (cli.enforce || cli.ratchet) {
        return Err(format_msg(format_args!(
            "pack-hygiene failed ({failure_count} pack error(s))"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn parse_pack_hygiene_cli_flags() {
        let args: Vec<String> = ["--ratchet", "--enforce"]
            .into_iter()
            .map(str::to_owned)
            .collect();
        let cli = parse_pack_hygiene_cli(&args).unwrap();
        assert!(cli.ratchet);
        assert!(cli.enforce);
    }

    #[test]
    fn compile_time_perf_gates_reject_unkeyed_sibling_and_up_then_fanout() {
        let provider =
            ryo_python::factory::new(InstrumentsOff, PythonSettings::new(TargetVersion::Py312));
        let client = ryo_sdk::factory::new(
            Settings {
                workers: Workers(NonZeroUsize::MIN),
                cache: Cache::Off,
            },
            &provider,
        );
        for (label, script) in [
            (
                "unkeyed-sibling",
                r#"QUERY = query(select.ast("import").has(after("import")))"#,
            ),
            (
                "up-then-fanout",
                r#"QUERY = query(select.ast("name").has(nearest("dict").has(field("keys", "constant"))))"#,
            ),
        ] {
            let rules =
                load_starlark_rules([(label, script)], BTreeMap::new()).expect("load starlark");
            let err = match client.compile(rules) {
                Ok(_) => panic!("{label} must be rejected at compile time"),
                Err(err) => err,
            };
            assert!(
                matches!(err, ryo_sdk::query::Error::Compile(_)),
                "{label}: expected Compile error, got {err:?}"
            );
        }
    }

    #[test]
    fn canonical_packs_compile_and_smoke_pass_under_public_sdk() {
        let repo_root = locate_repo_root().expect("locate repo root");
        let adapters_dir = repo_root.join("projects/ryo/crates/languages/providers/adapters");
        let mut auditor = PackAuditor::new();
        let mut total_rules = 0_usize;
        let mut failures = Vec::new();
        for pack in &CANONICAL_PACKS {
            let pack_id = format!("{}/{}", pack.lang_dir, pack.linter_dir);
            let pack_dir = adapters_dir
                .join(pack.lang_dir)
                .join("benchmarks/linters")
                .join(pack.linter_dir);
            let rep = auditor
                .audit_pack(
                    &pack_id,
                    pack.mode,
                    &pack_dir,
                    pack.smoke_ext,
                    pack.smoke_content,
                )
                .unwrap_or_else(|e| panic!("{pack_id}: audit failed: {e}"));
            total_rules += rep.rule_count;
            if let Some(err) = rep.error {
                failures.push(format!("{pack_id}: {err}"));
            }
        }
        assert!(
            failures.is_empty(),
            "canonical pack hygiene failures:\n{}",
            failures.join("\n")
        );
        assert!(
            total_rules >= 1_575,
            "expected >= 1575 canonical rules across 18 packs, got {total_rules}"
        );
    }
}
