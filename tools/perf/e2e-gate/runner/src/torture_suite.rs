//! Pure-Rust Adversarial Torture Suite & N-vs-4N Linearity Gate (`e2e-shootout torture`).
//!
//! Replaces `generate_torture_fixtures.py` and `run_torture_suite.sh` with a single
//! zero-Python, zero-Bash Rust implementation that generates all 35 synthetic adversarial
//! shapes across all 14 languages plus all 8 empirical `(N, 4N)` linearity pairs in a
//! temporary directory, executes each case in an isolated child process (`current_exe()`)
//! with strict timeout enforcement and per-case `getrusage` Peak RSS measurement, and
//! optionally runs the Engine-Edge Stress Gate (Part 3) in the same invocation.

use crate::edge_gate;
use serde::Deserialize;
use std::env;
use std::fmt::Write as _;
use std::fs;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

const DEFAULT_TIMEOUT_SECS: u64 = 30;
const DEFAULT_CORPORA_DIR: &str = "/workspaces/corpora";
const LINEARITY_MIN_MS: f64 = 50.0;
const LINEARITY_MAX_RATIO: f64 = 6.5;
const REAL_MIN_MBPS: f64 = 2.0;
const SYNTH_MIN_MB: f64 = 0.25;
const SYNTH_MIN_MBPS: f64 = 0.25;
const SYNTH_WARN_MBPS: f64 = 1.0;
const SYNTH_ALLOC_MIN_BYTES: u64 = 256 * 1024;
const SYNTH_MAX_ALLOC_BYTES_PER_SOURCE_BYTE: f64 = 5_000.0;
const SMALL_FILE_MAX_MB: f64 = 1.0;
const SMALL_FILE_MAX_RSS_MB: f64 = 200.0;
const LARGE_FILE_MIN_MB: f64 = 5.0;
const LARGE_FILE_MAX_RSS_RATIO: f64 = 20.0;
const PARALLEL_MAX_WALL_RATIO: f64 = 0.85;
const PARALLEL_MAX_RSS_RATIO: f64 = 3.0;
const WARM_CACHE_MIN_SPEEDUP: f64 = 2.5;
const WARM_CACHE_FAST_FLOOR_MS: f64 = 250.0;

/// Raw JSON summary emitted on stdout by a child `e2e-shootout --profile-stages` run.
#[derive(Debug, Deserialize)]
pub(crate) struct TortureChildMetrics {
    pub(crate) rules_loaded: usize,
    pub(crate) tally_evaluated: usize,
    pub(crate) canonical_dedup_findings: usize,
    pub(crate) tally_refused_files: usize,
    #[serde(default)]
    pub(crate) refused_error: Option<String>,
    pub(crate) sha256_dedup: String,
    pub(crate) cache_replayed: usize,
    #[serde(default)]
    pub(crate) total_alloc_count: u64,
    #[serde(default)]
    pub(crate) total_alloc_bytes: u64,
    pub(crate) peak_rss_mb: f64,
    pub(crate) wall_ms: f64,
    pub(crate) proc_wall_s: f64,
    #[serde(default)]
    pub(crate) bind_ms: f64,
    #[serde(default)]
    pub(crate) compile_ms: f64,
    #[serde(default)]
    pub(crate) parse_ms: f64,
    #[serde(default)]
    pub(crate) projection_ms: f64,
    #[serde(default)]
    pub(crate) semantic_ms: f64,
    #[serde(default)]
    pub(crate) screen_ms: f64,
    #[serde(default)]
    pub(crate) match_ms: f64,
    #[serde(default)]
    pub(crate) publish_ms: f64,
    #[serde(default)]
    pub(crate) flow_ms: f64,
}

impl TortureChildMetrics {
    pub(crate) fn run_ms(&self) -> f64 {
        (self.wall_ms - self.bind_ms - self.compile_ms).max(0.1)
    }

    pub(crate) fn other_ms(&self) -> f64 {
        let run_ms = self.run_ms();
        (run_ms
            - self.parse_ms
            - self.projection_ms
            - self.semantic_ms
            - self.screen_ms
            - self.match_ms
            - self.publish_ms
            - self.flow_ms)
            .max(0.0)
    }

    pub(crate) fn alloc_kb(&self) -> f64 {
        self.total_alloc_bytes as f64 / 1_024.0
    }
}

/// Outcome of executing a child process under a wall-clock timeout.
pub(crate) enum ChildOutcome {
    Finished {
        rc: i32,
        stdout: String,
        stderr: String,
    },
    TimedOut,
}

/// Spawn `binary` with `args`, drain stdout/stderr concurrently, and kill it if `timeout` elapses.
pub(crate) fn run_child_with_timeout(
    binary: &Path,
    args: &[String],
    timeout: Duration,
) -> Result<ChildOutcome, String> {
    let mut child = Command::new(binary)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|err| format!("failed to spawn {}: {err}", binary.display()))?;

    let mut stdout_pipe = child
        .stdout
        .take()
        .ok_or_else(|| String::from("missing piped child stdout"))?;
    let mut stderr_pipe = child
        .stderr
        .take()
        .ok_or_else(|| String::from("missing piped child stderr"))?;

    let stdout_handle = thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stdout_pipe.read_to_end(&mut buf);
        String::from_utf8_lossy(&buf).into_owned()
    });
    let stderr_handle = thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stderr_pipe.read_to_end(&mut buf);
        String::from_utf8_lossy(&buf).into_owned()
    });

    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) => {
                if start.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    break None;
                }
                thread::sleep(Duration::from_millis(10));
            }
            Err(err) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("wait failed for {}: {err}", binary.display()));
            }
        }
    };

    let stdout = stdout_handle.join().unwrap_or_default();
    let stderr = stderr_handle.join().unwrap_or_default();

    match status {
        Some(st) => Ok(ChildOutcome::Finished {
            rc: st.code().unwrap_or(1),
            stdout,
            stderr,
        }),
        None => Ok(ChildOutcome::TimedOut),
    }
}

/// Extract the final JSON summary object line from child stdout.
pub(crate) fn parse_child_metrics(stdout: &str) -> Result<TortureChildMetrics, String> {
    let line = stdout
        .lines()
        .rev()
        .find(|line| line.trim_start().starts_with('{'))
        .ok_or_else(|| String::from("no_json"))?;
    let metrics = serde_json::from_str::<TortureChildMetrics>(line.trim())
        .map_err(|err| format!("bad_json:{err}"))?;
    if !metrics.wall_ms.is_finite()
        || metrics.wall_ms < 0.0
        || !metrics.proc_wall_s.is_finite()
        || metrics.proc_wall_s < 0.0
        || !metrics.peak_rss_mb.is_finite()
        || metrics.peak_rss_mb < 0.0
    {
        return Err(String::from("bad_json:non_finite_or_negative_metrics"));
    }
    Ok(metrics)
}

/// Scale a fixture item count while clamping to at least 1.
pub(crate) fn scaled(base: usize, scale: f64) -> usize {
    ((base as f64) * scale).round().max(1.0) as usize
}

fn write_fixture(root: &Path, rel: &str, content: &str) -> Result<(), String> {
    let path = root.join(rel);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|err| format!("failed to create {}: {err}", parent.display()))?;
    }
    fs::write(&path, content).map_err(|err| format!("failed to write {}: {err}", path.display()))
}

fn gen_json_wide_members(n: usize) -> String {
    let mut out = String::with_capacity(n * 68 + 160);
    out.push_str(
        "{\n  \"openapi\": \"3.0.3\",\n  \"info\": {\"title\": \"Wide\", \"version\": \"1.0\"},\n  \"paths\": {},\n  \"components\": {\"schemas\": {\n",
    );
    for i in 0..n {
        if i > 0 {
            out.push_str(",\n");
        }
        let _ = write!(
            &mut out,
            "  \"prop_{i}\": {{\"type\": \"string\", \"description\": \"val {i}\"}}"
        );
    }
    out.push_str("\n  }}\n}\n");
    out
}

fn gen_yaml_wide_schemas(n: usize) -> String {
    let mut out = String::with_capacity(n * 64 + 128);
    out.push_str(
        "openapi: 3.0.3\ninfo:\n  title: Wide\n  version: '1.0'\npaths: {}\ncomponents:\n  schemas:\n",
    );
    for i in 0..n {
        let _ = writeln!(
            &mut out,
            "    Schema{i}:\n      type: object\n      description: desc {i}"
        );
    }
    out
}

fn gen_yaml_swagger2_schemas(n: usize) -> String {
    let mut out = String::with_capacity(n * 60 + 128);
    out.push_str(
        "swagger: \"2.0\"\ninfo:\n  title: WideSwagger2\n  version: '1.0'\npaths: {}\ndefinitions:\n",
    );
    for i in 0..n {
        let _ = writeln!(
            &mut out,
            "  Schema{i}:\n    type: object\n    description: desc {i}"
        );
    }
    out
}

fn gen_py_wide_dict(n: usize) -> String {
    let mut out = String::with_capacity(n * 24 + 16);
    out.push_str("D = {\n");
    for i in 0..n {
        let _ = writeln!(&mut out, "    \"k{i}\": {i},");
    }
    out.push_str("}\n");
    out
}

fn gen_py_tuple_dict(n: usize) -> String {
    let mut out = String::with_capacity(n * 36 + 16);
    out.push_str("META = {\n");
    for i in 0..n {
        let _ = writeln!(&mut out, "    ({i}, {}): ({}, {}),", i + 1, i + 1, i + 2);
    }
    out.push_str("}\n");
    out
}

fn gen_ts_wide_obj(n: usize) -> String {
    let fn_count = (n / 4).max(1);
    let mut out = String::with_capacity(n * 24 + fn_count * 96 + 64);
    out.push_str("export const BIG = {\n");
    for i in 0..n {
        let _ = writeln!(&mut out, "  k{i}: {i},");
    }
    out.push_str("};\n");
    for i in 0..fn_count {
        if i % 16 == 0 {
            // Exercises void-path flow analysis (`function-declaration` with `flow_path = void()`).
            let _ = writeln!(
                &mut out,
                "export function fn_{i}(c: number) {{ if (c === {i}) {{ return {i}; }} }}"
            );
        } else if i % 16 == 1 {
            // Exercises unreachable return flow analysis (`return-statement` with `flow_reachable = 0`).
            let _ = writeln!(
                &mut out,
                "export function fn_{i}(c: number): number {{ return c + {i}; return {i}; }}"
            );
        } else {
            let _ = writeln!(
                &mut out,
                "export function fn_{i}(c: number): number {{ if (c === {i}) {{ return {i}; }} return c + 1; }}"
            );
        }
    }
    out
}

fn gen_go_wide_var(n: usize) -> String {
    let mut out = String::with_capacity(n * 40 + 48);
    out.push_str("package p\n\nimport \"fmt\"\n\nvar (\n");
    for i in 0..n {
        let _ = writeln!(&mut out, "    v{i} = fmt.Sprintf(\"%d\", {i})");
    }
    out.push_str(")\n");
    out
}

fn gen_html_wide_elements(n: usize) -> String {
    let pairs = (n / 2).max(1);
    let mut out = String::with_capacity(pairs * 72 + 96);
    out.push_str("<!DOCTYPE html><html lang=\"en\"><head><title>T</title></head><body>\n");
    for i in 0..pairs {
        let _ = writeln!(
            &mut out,
            "<div class=\"c{}\" data-id=\"{i}\"><span>item {i}</span></div>",
            i % 16
        );
    }
    out.push_str("</body></html>\n");
    out
}

fn gen_css_wide_decls(n: usize) -> String {
    let rules = (n / 4).max(1);
    let mut out = String::with_capacity(rules * 84);
    for i in 0..rules {
        let _ = writeln!(
            &mut out,
            ".cls-{i} {{ color: #123456; margin: 4px 8px; padding: 2px; display: flex; }}"
        );
    }
    out
}

/// Specification for one `(N, 4N)` empirical linearity shape.
#[derive(Clone, Copy)]
pub(crate) struct LinearitySpec {
    pub(crate) shape: &'static str,
    pub(crate) mode: &'static str,
    pub(crate) ext: &'static str,
    pub(crate) n_small: usize,
    pub(crate) n_large: usize,
    generator: fn(usize) -> String,
}

pub(crate) const LINEARITY_SPECS: [LinearitySpec; 8] = [
    LinearitySpec {
        shape: "py_tuple_dict",
        mode: "python",
        ext: "py",
        n_small: 2000,
        n_large: 8000,
        generator: gen_py_tuple_dict,
    },
    LinearitySpec {
        shape: "py_wide_dict",
        mode: "python",
        ext: "py",
        n_small: 2500,
        n_large: 10000,
        generator: gen_py_wide_dict,
    },
    LinearitySpec {
        shape: "ts_wide_obj",
        mode: "typescript",
        ext: "ts",
        n_small: 3000,
        n_large: 12000,
        generator: gen_ts_wide_obj,
    },
    LinearitySpec {
        shape: "go_wide_var",
        mode: "go",
        ext: "go",
        n_small: 2000,
        n_large: 8000,
        generator: gen_go_wide_var,
    },
    LinearitySpec {
        shape: "yaml_wide_schemas",
        mode: "yaml-vacuum",
        ext: "yaml",
        n_small: 1000,
        n_large: 4000,
        generator: gen_yaml_wide_schemas,
    },
    LinearitySpec {
        shape: "json_wide_members",
        mode: "json-vacuum",
        ext: "json",
        n_small: 5000,
        n_large: 20000,
        generator: gen_json_wide_members,
    },
    LinearitySpec {
        shape: "html_wide_elements",
        mode: "html",
        ext: "html",
        n_small: 5000,
        n_large: 20000,
        generator: gen_html_wide_elements,
    },
    LinearitySpec {
        shape: "css_wide_decls",
        mode: "css",
        ext: "css",
        n_small: 4000,
        n_large: 16000,
        generator: gen_css_wide_decls,
    },
];

/// Generate all 35 synthetic adversarial torture fixtures across all 14 languages
/// plus all 8 `(N, 4N)` empirical linearity pairs inside `out`.
pub(crate) fn generate_synthetic_torture_fixtures(out: &Path, scale: f64) -> Result<(), String> {
    if !scale.is_finite() || scale <= 0.0 {
        return Err(format!("--scale must be positive and finite (got {scale})"));
    }

    // --- JSON ---
    write_fixture(
        out,
        "json/wide_50k_members.json",
        &gen_json_wide_members(scaled(25_000, scale)),
    )?;
    {
        let depth = 100_usize;
        let mut s = String::with_capacity(depth * 6 + 32);
        for _ in 0..depth {
            s.push_str("{\"a\":");
        }
        s.push_str("{\"type\":\"string\"}");
        for _ in 0..depth {
            s.push('}');
        }
        s.push('\n');
        write_fixture(out, "json/deep_100_nest.json", &s)?;
    }
    {
        let n = scaled(40_000, scale);
        let mut s = String::with_capacity(n * 72 + 128);
        s.push_str("{\"openapi\":\"3.0.3\",\"info\":{\"title\":\"M\",\"version\":\"1\"},\"paths\":{},\"components\":{\"schemas\":{");
        for i in 0..n {
            if i > 0 {
                s.push(',');
            }
            let _ = write!(
                &mut s,
                "\"p{i}\":{{\"type\":\"string\",\"enum\":[\"a\",\"b\",\"c\"],\"description\":\"d{i}\"}}"
            );
        }
        s.push_str("}}}\n");
        write_fixture(out, "json/minified_1line.json", &s)?;
    }

    // --- YAML ---
    {
        let mut s = String::with_capacity(181 * 200);
        for i in 0..180_usize {
            for _ in 0..i {
                s.push_str("  ");
            }
            let _ = writeln!(&mut s, "k{i}:");
        }
        for _ in 0..180_usize {
            s.push_str("  ");
        }
        s.push_str("leaf: ok\n");
        write_fixture(out, "yaml/deep_180_nest.yaml", &s)?;
    }
    write_fixture(
        out,
        "yaml/wide_5k_schemas.yaml",
        &gen_yaml_wide_schemas(scaled(5_000, scale)),
    )?;
    write_fixture(
        out,
        "yaml/swagger2_5k_schemas.yaml",
        &gen_yaml_swagger2_schemas(scaled(5_000, scale)),
    )?;

    // --- Python ---
    write_fixture(
        out,
        "python/wide_20k_dict.py",
        &gen_py_wide_dict(scaled(20_000, scale)),
    )?;
    write_fixture(
        out,
        "python/wide_15k_tuple_dict.py",
        &gen_py_tuple_dict(scaled(15_000, scale)),
    )?;
    {
        let n = scaled(30_000, scale);
        let mut s = String::with_capacity(n * 36 + 16);
        s.push_str("def f(obj):\n");
        for i in 0..n {
            let _ = writeln!(&mut s, "    obj.alpha_{}.beta_{}(1, 2)", i % 64, i % 32);
        }
        write_fixture(out, "python/near_miss_30k_calls.py", &s)?;
    }
    {
        let n = scaled(5_000, scale);
        let mut s = String::with_capacity(n * 24 + 48);
        s.push_str("def chain(seed):\n    v0 = seed\n");
        for i in 1..n {
            let _ = writeln!(&mut s, "    v{i} = v{}", i - 1);
        }
        let _ = writeln!(&mut s, "    return v{}", n - 1);
        write_fixture(out, "python/long_5k_chain.py", &s)?;
    }
    {
        let n = scaled(500, scale);
        let mut s = String::with_capacity(n * 64 + 48);
        s.push_str("def diamonds(c):\n    x = 0\n");
        for i in 0..n {
            let _ = writeln!(
                &mut s,
                "    if c == {i}:\n        x = {i}\n    else:\n        x = {}",
                i + 1
            );
        }
        s.push_str("    return x\n");
        write_fixture(out, "python/cfg_500_diamonds.py", &s)?;
    }
    {
        let n = scaled(15_000, scale);
        let mut s = String::with_capacity(n * 24);
        for i in 0..n {
            let _ = writeln!(&mut s, "import os as os_{i}");
        }
        write_fixture(out, "python/hit_storm_15k_unused.py", &s)?;
    }
    {
        let n = scaled(10_000, scale);
        let mut s = String::with_capacity(n * 36);
        for i in 0..n {
            let _ = writeln!(&mut s, "x_{i} = 1 == None  # noqa: E711");
        }
        write_fixture(out, "python/noqa_storm_10k.py", &s)?;
    }
    {
        let n_ident = scaled(3_000, scale);
        let n_rep = scaled(160_000, scale);
        let chunk = "eval(foo) <script> TODO FIXME ";
        let mut s = String::with_capacity(n_ident * 40 + n_rep * chunk.len() + 16);
        for i in 0..n_ident {
            let _ = writeln!(&mut s, "café_{i} = 'αβγδεζηθ_{i}'");
        }
        s.push_str("BIG = \"");
        for _ in 0..n_rep {
            s.push_str(chunk);
        }
        s.push_str("\"\n");
        write_fixture(out, "python/unicode_and_5mb_literal.py", &s)?;
    }
    {
        let n = scaled(45_000, scale);
        let mut s = String::with_capacity(n * 48 + 16);
        for i in 0..n {
            let _ = writeln!(&mut s, "def fn_{i}(a, b):\n    return a + b + {i}");
        }
        s.push_str("def broken(:\n");
        write_fixture(out, "python/syntax_err_at_end_2mb.py", &s)?;
    }

    // --- TypeScript ---
    {
        let n = scaled(5_000, scale);
        let mut s = String::with_capacity(n * 24 + 48);
        s.push_str("const a0 = /abc/;\n");
        for i in 1..n {
            let _ = writeln!(&mut s, "const a{i} = a{};", i - 1);
        }
        let _ = writeln!(&mut s, "export {{ a{} }};", n - 1);
        write_fixture(out, "ts/long_5k_init_chain.ts", &s)?;
    }
    {
        let n = scaled(500, scale);
        let mut s = String::with_capacity(n * 64 + 64);
        s.push_str("export function diamonds(c: number): number {\n  let x = 0;\n");
        for i in 0..n {
            let _ = writeln!(
                &mut s,
                "  if (c === {i}) {{ x = {i}; }} else {{ x = {}; }}",
                i + 1
            );
        }
        s.push_str("  return x;\n}\n");
        write_fixture(out, "ts/cfg_500_diamonds.ts", &s)?;
    }
    {
        let n = scaled(40_000, scale);
        let mut s = String::with_capacity(n * 16 + 32);
        s.push_str("export function m(o: any) {");
        for i in 0..n {
            let _ = write!(&mut s, "o.f{}(1,2);", i % 64);
        }
        s.push_str("}\n");
        write_fixture(out, "ts/minified_40k_1line.ts", &s)?;
    }
    write_fixture(
        out,
        "ts/wide_25k_obj.ts",
        &gen_ts_wide_obj(scaled(25_000, scale)),
    )?;
    {
        let n = scaled(10_000, scale);
        let mut s = String::with_capacity(n * 54);
        for _ in 0..n {
            s.push_str("// eslint-disable-next-line no-debugger\ndebugger;\n");
        }
        write_fixture(out, "ts/eslint_disable_10k.ts", &s)?;
    }
    {
        let n = scaled(15_000, scale);
        let mut s = String::with_capacity(n * 64 + 96);
        s.push_str("export function App() {\n  const café = 1;\n  return (\n    <div>\n");
        for i in 0..n {
            let _ = writeln!(
                &mut s,
                "      <Card id=\"{i}\" label=\"αβγ_{i}\" flag={{true}} />"
            );
        }
        s.push_str("    </div>\n  );\n}\n");
        write_fixture(out, "ts/unicode_jsx_storm.tsx", &s)?;
    }

    // --- Go ---
    write_fixture(
        out,
        "go/wide_15k_var_block.go",
        &gen_go_wide_var(scaled(15_000, scale)),
    )?;
    {
        let mut s = String::with_capacity(4096);
        s.push_str("package p\n\nimport \"fmt\"\n\nfunc deep(c bool) {\n");
        for i in 0..100_usize {
            let _ = writeln!(&mut s, "if c {{ v{i} := {i}");
        }
        s.push_str("    fmt.Println(v0)\n");
        for i in 0..100_usize {
            let _ = writeln!(&mut s, "    _ = v{}\n}}", 99 - i);
        }
        s.push_str("}\n");
        write_fixture(out, "go/deep_100_scopes.go", &s)?;
    }

    // --- HTML ---
    write_fixture(
        out,
        "html/wide_60k_elements.html",
        &gen_html_wide_elements(scaled(60_000, scale)),
    )?;
    {
        let n = scaled(25_000, scale);
        let mut s = String::with_capacity(n * 44 + 96);
        s.push_str("<!DOCTYPE html><html lang=\"en\"><head><title>M</title></head><body>");
        for i in 0..n {
            let _ = write!(&mut s, "<div class=\"c{}\"><span>s{i}</span></div>", i % 8);
        }
        s.push_str("</body></html>\n");
        write_fixture(out, "html/minified_1line.html", &s)?;
    }

    // --- CSS ---
    write_fixture(
        out,
        "css/wide_40k_decls.css",
        &gen_css_wide_decls(scaled(40_000, scale)),
    )?;
    {
        let n = scaled(10_000, scale);
        let mut s = String::with_capacity(n * 68);
        for i in 0..n {
            let _ = write!(
                &mut s,
                ".c{i}{{color:#123456;margin:4px 8px;padding:2px;display:flex}}"
            );
        }
        s.push('\n');
        write_fixture(out, "css/minified_1line.css", &s)?;
    }

    // --- Markdown / Vale ---
    {
        let n = scaled(8_000, scale);
        let para = "This engineering document describes deterministic static analysis pipelines, incremental cache verification, and zero-copy abstract syntax tree traversal across fourteen programming languages without quadratic blowups or fallback paths.\n\n";
        let mut s = String::with_capacity(n * para.len() + 16);
        s.push_str("# Title\n\n");
        for _ in 0..n {
            s.push_str(para);
        }
        write_fixture(out, "md/prose_2mb_vale.md", &s)?;
    }
    {
        let n = scaled(10_000, scale);
        let mut s = String::with_capacity(n * 36 + 16);
        s.push_str("# Entities\n\n");
        for i in 0..n {
            let _ = writeln!(&mut s, "- [item {i}](&#95;dest_{i})");
        }
        write_fixture(out, "md/entities_links_10k.md", &s)?;
    }

    // --- Rust ---
    {
        let n = scaled(15_000, scale);
        let mut s = String::with_capacity(n * 40 + 64);
        s.push_str("pub fn big(x: i32) -> i32 {\n    match x {\n");
        for i in 0..n {
            let _ = writeln!(&mut s, "        {i} => x.wrapping_add({i}),");
        }
        s.push_str("        _ => 0,\n    }\n}\n");
        write_fixture(out, "rust/wide_15k_match.rs", &s)?;
    }

    // --- Remaining 5 languages (SQL, TOML, Bash, Elixir, Haskell) ---
    {
        let n = scaled(5_000, scale);
        let mut s = String::with_capacity(n * 56);
        for i in 0..n {
            let _ = writeln!(
                &mut s,
                "SELECT id, name FROM users_{} WHERE status = {i};",
                i % 32
            );
        }
        write_fixture(out, "sql/wide_5k_queries.sql", &s)?;
    }
    {
        let n = scaled(3_500, scale);
        let mut s = String::with_capacity(n * 56);
        for i in 0..n {
            let _ = writeln!(
                &mut s,
                "[section_{i}]\nkey_{i} = \"val_{i}\"\ncount = {i}\n"
            );
        }
        write_fixture(out, "toml/wide_10k_keys.toml", &s)?;
    }
    {
        let n = scaled(5_000, scale);
        let mut s = String::with_capacity(n * 48 + 48);
        s.push_str("#!/usr/bin/env bash\nset -euo pipefail\n");
        for i in 0..n {
            let _ = writeln!(&mut s, "var_{i}=\"hello_{i}\"\necho \"${{var_{i}}}\"");
        }
        write_fixture(out, "bash/wide_10k_cmds.sh", &s)?;
    }
    {
        let n = scaled(5_000, scale);
        let mut s = String::with_capacity(n * 36 + 32);
        s.push_str("defmodule BigMod do\n");
        for i in 0..n {
            let _ = writeln!(&mut s, "  def fn_{i}(x), do: x + {i}");
        }
        s.push_str("end\n");
        write_fixture(out, "elixir/wide_5k_defs.ex", &s)?;
    }
    {
        let n = scaled(5_000, scale);
        let mut s = String::with_capacity(n * 44 + 32);
        s.push_str("module BigMod where\n\n");
        for i in 0..n {
            let _ = writeln!(&mut s, "fn{i} :: Int -> Int\nfn{i} x = x + {i}");
        }
        write_fixture(out, "haskell/wide_5k_defs.hs", &s)?;
    }

    // --- Linearity N vs 4N pairs ---
    for spec in &LINEARITY_SPECS {
        write_fixture(
            out,
            &format!("linearity/{}_1x.{}", spec.shape, spec.ext),
            &(spec.generator)(scaled(spec.n_small, scale)),
        )?;
        write_fixture(
            out,
            &format!("linearity/{}_4x.{}", spec.shape, spec.ext),
            &(spec.generator)(scaled(spec.n_large, scale)),
        )?;
    }

    Ok(())
}

struct RealCaseSpec {
    label: &'static str,
    mode: &'static str,
    repo_sub: &'static str,
    rel_file: &'static str,
}

struct SynthCaseSpec {
    label: &'static str,
    mode: &'static str,
    rel_file: &'static str,
}

const REAL_CASES: [RealCaseSpec; 16] = [
    RealCaseSpec {
        label: "real/json-giant-96mb",
        mode: "json-vacuum",
        repo_sub: "github-rest-api-description",
        rel_file: "descriptions-next/ghec/dereferenced/ghec.deref.json",
    },
    RealCaseSpec {
        label: "real/yaml-giant-1.3mb",
        mode: "yaml-vacuum",
        repo_sub: "openapi-directory",
        rel_file: "APIs/azure.com/web-WebApps/2016-08-01/swagger.yaml",
    },
    RealCaseSpec {
        label: "real/html-giant-9.6mb",
        mode: "html",
        repo_sub: "rust",
        rel_file: "src/doc/rustc-dev-guide/src/queries/example-0.html",
    },
    RealCaseSpec {
        label: "real/rs-parser-7.8mb",
        mode: "rust",
        repo_sub: "rust",
        rel_file: "tests/ui/parser/survive-peano-lesson-queue.rs",
    },
    RealCaseSpec {
        label: "real/rs-compiler-620kb",
        mode: "rust",
        repo_sub: "rust",
        rel_file: "compiler/rustc_codegen_gcc/src/intrinsic/archs.rs",
    },
    RealCaseSpec {
        label: "real/go-k8s-4mb",
        mode: "go",
        repo_sub: "kubernetes",
        rel_file: "pkg/generated/openapi/zz_generated.openapi.go",
    },
    RealCaseSpec {
        label: "real/ts-fourslash-3.8mb",
        mode: "typescript",
        repo_sub: "typescript",
        rel_file: "tests/cases/fourslash/codeFixClassImplementInterfaceNoTruncation.ts",
    },
    RealCaseSpec {
        label: "real/ts-checker-3mb",
        mode: "typescript",
        repo_sub: "typescript",
        rel_file: "src/compiler/checker.ts",
    },
    RealCaseSpec {
        label: "real/py-pytorch-1.3mb",
        mode: "python",
        repo_sub: "pytorch",
        rel_file: "torch/testing/_internal/common_methods_invocations.py",
    },
    RealCaseSpec {
        label: "real/sql-regex-70kb",
        mode: "sql",
        repo_sub: "postgres",
        rel_file: "src/test/modules/test_regex/sql/test_regex.sql",
    },
    RealCaseSpec {
        label: "real/css-wp-230kb",
        mode: "css",
        repo_sub: "WordPress",
        rel_file: "wp-includes/css/dist/editor/style.css",
    },
    RealCaseSpec {
        label: "real/md-vale-130kb",
        mode: "vale",
        repo_sub: "mdn-content",
        rel_file: "files/en-us/web/api/ui_events/keyboard_event_key_values/index.md",
    },
    RealCaseSpec {
        label: "real/toml-triagebot-70kb",
        mode: "toml",
        repo_sub: "rust",
        rel_file: "triagebot.toml",
    },
    RealCaseSpec {
        label: "real/bash-git-154kb",
        mode: "bash",
        repo_sub: "git",
        rel_file: "t/t6423-merge-rename-directories.sh",
    },
    RealCaseSpec {
        label: "real/elixir-blockscout-138kb",
        mode: "elixir",
        repo_sub: "blockscout",
        rel_file: "apps/explorer/lib/explorer/chain/transaction.ex",
    },
    RealCaseSpec {
        label: "real/haskell-ghc-580kb",
        mode: "haskell",
        repo_sub: "ghc",
        rel_file: "testsuite/tests/perf/compiler/parsing001.hs",
    },
];

const SYNTH_CASES: [SynthCaseSpec; 35] = [
    SynthCaseSpec {
        label: "synth/json-wide-50k",
        mode: "json-vacuum",
        rel_file: "json/wide_50k_members.json",
    },
    SynthCaseSpec {
        label: "synth/json-deep-100",
        mode: "json-vacuum",
        rel_file: "json/deep_100_nest.json",
    },
    SynthCaseSpec {
        label: "synth/json-mini-1line",
        mode: "json-vacuum",
        rel_file: "json/minified_1line.json",
    },
    SynthCaseSpec {
        label: "synth/yaml-deep-180",
        mode: "yaml-vacuum",
        rel_file: "yaml/deep_180_nest.yaml",
    },
    SynthCaseSpec {
        label: "synth/yaml-wide-5k",
        mode: "yaml-vacuum",
        rel_file: "yaml/wide_5k_schemas.yaml",
    },
    SynthCaseSpec {
        label: "synth/yaml-swagger2-5k",
        mode: "yaml-vacuum",
        rel_file: "yaml/swagger2_5k_schemas.yaml",
    },
    SynthCaseSpec {
        label: "synth/py-wide-20k-dict",
        mode: "python",
        rel_file: "python/wide_20k_dict.py",
    },
    SynthCaseSpec {
        label: "synth/py-wide-15k-tuple-dict",
        mode: "python",
        rel_file: "python/wide_15k_tuple_dict.py",
    },
    SynthCaseSpec {
        label: "synth/py-miss-30k-calls",
        mode: "python",
        rel_file: "python/near_miss_30k_calls.py",
    },
    SynthCaseSpec {
        label: "synth/py-chain-5k",
        mode: "python",
        rel_file: "python/long_5k_chain.py",
    },
    SynthCaseSpec {
        label: "synth/py-cfg-500-diam",
        mode: "python",
        rel_file: "python/cfg_500_diamonds.py",
    },
    SynthCaseSpec {
        label: "synth/py-hits-15k",
        mode: "python",
        rel_file: "python/hit_storm_15k_unused.py",
    },
    SynthCaseSpec {
        label: "synth/py-noqa-10k",
        mode: "python",
        rel_file: "python/noqa_storm_10k.py",
    },
    SynthCaseSpec {
        label: "synth/py-unicode-5mb",
        mode: "python",
        rel_file: "python/unicode_and_5mb_literal.py",
    },
    SynthCaseSpec {
        label: "synth/py-synerr-2mb",
        mode: "python",
        rel_file: "python/syntax_err_at_end_2mb.py",
    },
    SynthCaseSpec {
        label: "synth/ts-chain-5k",
        mode: "typescript",
        rel_file: "ts/long_5k_init_chain.ts",
    },
    SynthCaseSpec {
        label: "synth/ts-cfg-500-diam",
        mode: "typescript",
        rel_file: "ts/cfg_500_diamonds.ts",
    },
    SynthCaseSpec {
        label: "synth/ts-mini-40k-1line",
        mode: "typescript",
        rel_file: "ts/minified_40k_1line.ts",
    },
    SynthCaseSpec {
        label: "synth/ts-wide-25k-obj",
        mode: "typescript",
        rel_file: "ts/wide_25k_obj.ts",
    },
    SynthCaseSpec {
        label: "synth/ts-disable-10k",
        mode: "typescript",
        rel_file: "ts/eslint_disable_10k.ts",
    },
    SynthCaseSpec {
        label: "synth/ts-unicode-jsx",
        mode: "typescript",
        rel_file: "ts/unicode_jsx_storm.tsx",
    },
    SynthCaseSpec {
        label: "synth/go-wide-15k-var",
        mode: "go",
        rel_file: "go/wide_15k_var_block.go",
    },
    SynthCaseSpec {
        label: "synth/go-deep-100-scope",
        mode: "go",
        rel_file: "go/deep_100_scopes.go",
    },
    SynthCaseSpec {
        label: "synth/html-wide-60k",
        mode: "html",
        rel_file: "html/wide_60k_elements.html",
    },
    SynthCaseSpec {
        label: "synth/html-mini-1line",
        mode: "html",
        rel_file: "html/minified_1line.html",
    },
    SynthCaseSpec {
        label: "synth/css-wide-40k",
        mode: "css",
        rel_file: "css/wide_40k_decls.css",
    },
    SynthCaseSpec {
        label: "synth/css-mini-1line",
        mode: "css",
        rel_file: "css/minified_1line.css",
    },
    SynthCaseSpec {
        label: "synth/md-prose-2mb",
        mode: "vale",
        rel_file: "md/prose_2mb_vale.md",
    },
    SynthCaseSpec {
        label: "synth/md-entities-10k",
        mode: "markdown",
        rel_file: "md/entities_links_10k.md",
    },
    SynthCaseSpec {
        label: "synth/rs-wide-15k-match",
        mode: "rust",
        rel_file: "rust/wide_15k_match.rs",
    },
    SynthCaseSpec {
        label: "synth/sql-wide-5k",
        mode: "sql",
        rel_file: "sql/wide_5k_queries.sql",
    },
    SynthCaseSpec {
        label: "synth/toml-wide-10k",
        mode: "toml",
        rel_file: "toml/wide_10k_keys.toml",
    },
    SynthCaseSpec {
        label: "synth/bash-wide-10k",
        mode: "bash",
        rel_file: "bash/wide_10k_cmds.sh",
    },
    SynthCaseSpec {
        label: "synth/elixir-wide-5k",
        mode: "elixir",
        rel_file: "elixir/wide_5k_defs.ex",
    },
    SynthCaseSpec {
        label: "synth/haskell-wide-5k",
        mode: "haskell",
        rel_file: "haskell/wide_5k_defs.hs",
    },
];

struct TortureCli {
    enforce: bool,
    skip_linearity: bool,
    skip_real: bool,
    with_edge_gate: bool,
    corpora: PathBuf,
    scale: f64,
    timeout_secs: u64,
}

fn parse_torture_cli(args: &[String]) -> Result<TortureCli, String> {
    let mut cli = TortureCli {
        enforce: false,
        skip_linearity: false,
        skip_real: false,
        with_edge_gate: false,
        corpora: env::var_os("CORPORA")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(DEFAULT_CORPORA_DIR)),
        scale: 1.0,
        timeout_secs: DEFAULT_TIMEOUT_SECS,
    };

    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        let next = |idx: &mut usize| -> Result<String, String> {
            *idx += 1;
            args.get(*idx)
                .cloned()
                .ok_or_else(|| format!("missing value for {arg}"))
        };
        match arg {
            "--enforce" => cli.enforce = true,
            "--skip-linearity" => cli.skip_linearity = true,
            "--skip-real" => cli.skip_real = true,
            "--with-edge-gate" => cli.with_edge_gate = true,
            "--no-edge-gate" | "--skip-edge-gate" => cli.with_edge_gate = false,
            "--corpora" => cli.corpora = PathBuf::from(next(&mut i)?),
            "--scale" => {
                let raw = next(&mut i)?;
                cli.scale = raw
                    .parse::<f64>()
                    .map_err(|err| format!("invalid --scale {raw}: {err}"))?;
                if !cli.scale.is_finite() || cli.scale <= 0.0 {
                    return Err(format!("--scale must be positive (got {raw})"));
                }
            }
            "--timeout" => {
                let raw = next(&mut i)?;
                cli.timeout_secs = raw
                    .parse::<u64>()
                    .map_err(|err| format!("invalid --timeout {raw}: {err}"))?;
                if cli.timeout_secs == 0 {
                    return Err(String::from("--timeout must be >= 1"));
                }
            }
            "--help" | "-h" => {
                println!(
                    "Usage: e2e-shootout torture [--enforce] [--skip-linearity] [--skip-real] [--with-edge-gate] [--corpora <dir>] [--scale <f64>] [--timeout <secs>]"
                );
                std::process::exit(0);
            }
            other => return Err(format!("unknown torture argument: {other}")),
        }
        i += 1;
    }
    Ok(cli)
}

fn run_single_file_case(
    binary: &Path,
    mode: &str,
    repo_root: &Path,
    rel_file: &str,
    list_file: &Path,
    timeout: Duration,
) -> Result<Result<TortureChildMetrics, String>, String> {
    fs::write(list_file, format!("{rel_file}\n"))
        .map_err(|err| format!("failed to write {}: {err}", list_file.display()))?;
    let args = vec![
        String::from("--mode"),
        mode.to_owned(),
        String::from("--repo-root"),
        repo_root.display().to_string(),
        String::from("--files-list"),
        list_file.display().to_string(),
        String::from("--workers"),
        String::from("1"),
        String::from("--profile-stages"),
    ];
    match run_child_with_timeout(binary, &args, timeout)? {
        ChildOutcome::TimedOut => Ok(Err(String::from("TIMEOUT"))),
        ChildOutcome::Finished { rc, stdout, .. } => {
            if rc != 0 {
                return Ok(Err(format!("ERR:{rc}")));
            }
            match parse_child_metrics(&stdout) {
                Ok(metrics) => Ok(Ok(metrics)),
                Err(err) => Ok(Err(format!("ERR:{err}"))),
            }
        }
    }
}

/// Fail-closed ceiling on `alloc_bytes / source_bytes` for synthetic torture shapes (`>= 256 KiB`).
///
/// Catches allocator thrash regressions (e.g. inner-loop `shrink_to` churn producing 29,000x-42,000x
/// allocation ratios) while allowing normal full-pack runs (~1,500x on 300-500 KB files).
fn check_synth_alloc_thrash(
    label: &str,
    mode: &str,
    source_bytes: u64,
    total_alloc_bytes: u64,
) -> Option<String> {
    if !label.starts_with("synth/") || source_bytes < SYNTH_ALLOC_MIN_BYTES {
        return None;
    }
    let ratio = (total_alloc_bytes as f64) / (source_bytes as f64);
    if ratio > SYNTH_MAX_ALLOC_BYTES_PER_SOURCE_BYTE {
        return Some(format!(
            "ALLOC_THRASH: {label} ({mode}) {ratio:.1}x alloc_bytes/source_bytes > ceiling {SYNTH_MAX_ALLOC_BYTES_PER_SOURCE_BYTE:.1}x (alloc_bytes={total_alloc_bytes}, source_bytes={source_bytes})"
        ));
    }
    None
}

/// Entry point for `e2e-shootout torture`.
pub(crate) fn run_torture_suite(args: &[String]) -> Result<(), String> {
    let cli = parse_torture_cli(args)?;
    let binary =
        env::current_exe().map_err(|err| format!("failed to locate current_exe: {err}"))?;
    let tmp_dir = tempfile::tempdir().map_err(|err| format!("failed to create tempdir: {err}"))?;
    let synth_dir = tmp_dir.path().join("synthetic");
    generate_synthetic_torture_fixtures(&synth_dir, cli.scale)?;

    let timeout = Duration::from_secs(cli.timeout_secs);
    let mut gate_flags: Vec<String> = Vec::new();

    // Build Part 1 case list: 12 real-world monsters (unless --skip-real) + 35 synthetic shapes.
    let mut cases: Vec<(&'static str, &'static str, PathBuf, &'static str)> = Vec::new();
    if !cli.skip_real {
        for c in &REAL_CASES {
            cases.push((c.label, c.mode, cli.corpora.join(c.repo_sub), c.rel_file));
        }
    }
    for c in &SYNTH_CASES {
        cases.push((c.label, c.mode, synth_dir.clone(), c.rel_file));
    }

    println!(
        "| Torture Case | Mode | Size (MB) | Eval | Run (ms) | MB/s | Parse | Proj | Sem | Screen | Match | Eval/Pub | Other | Allocs | Alloc (KB) | RSS (MB) | RSS/MB | Hits |"
    );
    println!(
        "|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|"
    );

    for (idx, (label, mode, repo, rel)) in cases.iter().enumerate() {
        let full = repo.join(rel);
        let Ok(meta) = fs::metadata(&full) else {
            println!(
                "| {label} | {mode} | — | — | **MISSING** | — | — | — | — | — | — | — | — | — | — | — | — | — |"
            );
            if !cli.skip_real || !label.starts_with("real/") {
                gate_flags.push(format!(
                    "MISSING_CORPUS: {label} ({mode}) not found at {}",
                    full.display()
                ));
            }
            continue;
        };
        let sz_mb = meta.len() as f64 / 1_048_576.0;
        let list_file = tmp_dir.path().join(format!("case_{idx}.list"));

        match run_single_file_case(&binary, mode, repo, rel, &list_file, timeout)? {
            Err(tag) if tag == "TIMEOUT" => {
                println!(
                    "| {label} | {mode} | {sz_mb:.2} | — | **TIMEOUT >{}s** | — | — | — | — | — | — | — | — | — | — | — | — | — |",
                    cli.timeout_secs
                );
                gate_flags.push(format!(
                    "TIMEOUT: {label} ({mode}) exceeded {}s",
                    cli.timeout_secs
                ));
            }
            Err(tag) => {
                let code = tag.strip_prefix("ERR:").unwrap_or(&tag);
                println!(
                    "| {label} | {mode} | {sz_mb:.2} | — | **ERR rc={code}** | — | — | — | — | — | — | — | — | — | — | — | — | — |"
                );
                gate_flags.push(format!("ERR: {label} ({mode}) exited rc={code}"));
            }
            Ok(m) => {
                let run_ms = m.run_ms();
                let other_ms = m.other_ms();
                let mbps = if run_ms > 0.0 {
                    sz_mb / (run_ms / 1000.0)
                } else {
                    0.0
                };
                let rss = m.peak_rss_mb;
                let rss_per_mb = rss / sz_mb.max(0.5);
                let synth_slow_warn = label.starts_with("synth/")
                    && !label.contains("synerr")
                    && sz_mb >= SYNTH_MIN_MB
                    && mbps < SYNTH_WARN_MBPS;
                let mbps_cell = if synth_slow_warn {
                    format!("{mbps:.1} [WARN]")
                } else {
                    format!("{mbps:.1}")
                };
                println!(
                    "| {label} | {mode} | {sz_mb:.2} | {} | {run_ms:.1} | {mbps_cell} | {:.1} | {:.1} | {:.1} | {:.1} | {:.1} | {:.1} | {other_ms:.1} | {} | {:.1} | {rss:.1} | {rss_per_mb:.1}x | {} |",
                    m.tally_evaluated,
                    m.parse_ms,
                    m.projection_ms,
                    m.semantic_ms,
                    m.screen_ms,
                    m.match_ms,
                    m.publish_ms,
                    m.total_alloc_count,
                    m.alloc_kb(),
                    m.canonical_dedup_findings
                );
                if m.rules_loaded == 0 {
                    gate_flags.push(format!("ZERO_RULES: {label} ({mode}) loaded 0 rules"));
                }
                if !label.contains("synerr") {
                    if m.tally_evaluated == 0 {
                        gate_flags.push(format!("ZERO_EVAL: {label} ({mode}) evaluated 0 files"));
                    }
                    if m.tally_refused_files > 0 {
                        gate_flags.push(format!(
                            "REFUSED: {label} ({mode}) refused {} file(s): {:?}",
                            m.tally_refused_files, m.refused_error
                        ));
                    }
                }
                if label.starts_with("real/") && sz_mb >= 1.0 && mbps < REAL_MIN_MBPS {
                    gate_flags.push(format!(
                        "LOW_MBPS: {label} ({mode}) {mbps:.2} MB/s < {REAL_MIN_MBPS:.1} MB/s (size={sz_mb:.2} MB, run={run_ms:.1} ms)"
                    ));
                }
                if label.starts_with("synth/")
                    && !label.contains("synerr")
                    && sz_mb >= SYNTH_MIN_MB
                    && mbps < SYNTH_MIN_MBPS
                {
                    gate_flags.push(format!(
                        "LOW_SYNTH_MBPS: {label} ({mode}) {mbps:.2} MB/s < {SYNTH_MIN_MBPS:.2} MB/s (size={sz_mb:.2} MB, run={run_ms:.1} ms)"
                    ));
                }
                if label.starts_with("synth/")
                    && sz_mb < SMALL_FILE_MAX_MB
                    && rss > SMALL_FILE_MAX_RSS_MB
                {
                    gate_flags.push(format!(
                        "HIGH_SMALL_RSS: {label} ({mode}) {rss:.1} MB > {SMALL_FILE_MAX_RSS_MB:.1} MB (size={sz_mb:.2} MB)"
                    ));
                }
                if sz_mb >= LARGE_FILE_MIN_MB && (rss / sz_mb) > LARGE_FILE_MAX_RSS_RATIO {
                    gate_flags.push(format!(
                        "HIGH_RSS: {label} ({mode}) {:.1}x > {LARGE_FILE_MAX_RSS_RATIO:.1}x (rss={rss:.1} MB, size={sz_mb:.2} MB)",
                        rss / sz_mb
                    ));
                }
                if let Some(flag) =
                    check_synth_alloc_thrash(label, mode, meta.len(), m.total_alloc_bytes)
                {
                    gate_flags.push(flag);
                }
            }
        }
    }

    // Part 2: Empirical N vs 4N Linearity Gate
    if !cli.skip_linearity {
        println!();
        println!("### Part 2: Empirical N vs 4N Linearity Gate");
        println!();
        println!("| Shape | Mode | N -> 4N | t(N) ms | t(4N) ms | Ratio (4N/N) | Status |");
        println!("|---|---|---|---:|---:|---:|---|");

        for spec in &LINEARITY_SPECS {
            let n_small = scaled(spec.n_small, cli.scale);
            let n_large = scaled(spec.n_large, cli.scale);
            let rel_1x = format!("linearity/{}_1x.{}", spec.shape, spec.ext);
            let rel_4x = format!("linearity/{}_4x.{}", spec.shape, spec.ext);
            let list_1x = tmp_dir.path().join(format!("lin_{}_1x.list", spec.shape));
            let list_4x = tmp_dir.path().join(format!("lin_{}_4x.list", spec.shape));

            let r1 =
                run_single_file_case(&binary, spec.mode, &synth_dir, &rel_1x, &list_1x, timeout)?;
            let r4 =
                run_single_file_case(&binary, spec.mode, &synth_dir, &rel_4x, &list_4x, timeout)?;

            match (r1, r4) {
                (Ok(m1), Ok(m4)) => {
                    let t1 = m1.run_ms();
                    let t4 = m4.run_ms();
                    let ratio = if t1 > 0.0 { t4 / t1 } else { 0.0 };
                    let non_linear = t4 >= LINEARITY_MIN_MS && ratio > LINEARITY_MAX_RATIO;
                    let invalid_1x = m1.rules_loaded == 0
                        || m1.tally_evaluated == 0
                        || m1.tally_refused_files > 0;
                    let invalid_4x = m4.rules_loaded == 0
                        || m4.tally_evaluated == 0
                        || m4.tally_refused_files > 0;
                    let status = if invalid_1x || invalid_4x {
                        "**ERR**"
                    } else if non_linear {
                        "**NON-LINEAR**"
                    } else {
                        "OK"
                    };
                    println!(
                        "| {} | {} | {n_small} -> {n_large} | {t1:.1} | {t4:.1} | {ratio:.2}x | {status} |",
                        spec.shape, spec.mode
                    );
                    if invalid_1x {
                        gate_flags.push(format!(
                            "ERR: linearity/{} ({}) 1x workload invalid (rules={}, eval={}, refused={})",
                            spec.shape,
                            spec.mode,
                            m1.rules_loaded,
                            m1.tally_evaluated,
                            m1.tally_refused_files
                        ));
                    }
                    if invalid_4x {
                        gate_flags.push(format!(
                            "ERR: linearity/{} ({}) 4x workload invalid (rules={}, eval={}, refused={})",
                            spec.shape,
                            spec.mode,
                            m4.rules_loaded,
                            m4.tally_evaluated,
                            m4.tally_refused_files
                        ));
                    }
                    if non_linear {
                        gate_flags.push(format!(
                            "NON-LINEAR: {} ({}) t({n_small})={t1:.1}ms, t({n_large})={t4:.1}ms, ratio={ratio:.2}x > {LINEARITY_MAX_RATIO:.1}x",
                            spec.shape, spec.mode
                        ));
                    }
                }
                (res1, res4) => {
                    let t1_s = match res1 {
                        Ok(_) => String::from("ok"),
                        Err(e) => e,
                    };
                    let t4_s = match res4 {
                        Ok(_) => String::from("ok"),
                        Err(e) => e,
                    };
                    println!(
                        "| {} | {} | {n_small} -> {n_large} | {t1_s} | {t4_s} | — | **ERR** |",
                        spec.shape, spec.mode
                    );
                    gate_flags.push(format!(
                        "ERR: linearity/{} ({}) failed (1x={t1_s}, 4x={t4_s})",
                        spec.shape, spec.mode
                    ));
                }
            }
        }
    }

    // Part 3 (optional): Synthetic Engine-Edge Stress Gate
    if cli.with_edge_gate {
        println!();
        let edge_flags = edge_gate::run_edge_gate_on_dir(
            &binary,
            &synth_dir,
            tmp_dir.path(),
            cli.scale,
            cli.timeout_secs,
        )?;
        gate_flags.extend(edge_flags);
    }

    // Part 4: Multi-Worker Parallel Speedup & Peak RSS Ratio Gate
    println!();
    run_parallel_scaling_gate(&binary, tmp_dir.path(), cli.scale, timeout, &mut gate_flags)?;

    // Part 5: High-Hit Cold + Warm Cache Force-Multiplier Gate
    println!();
    run_high_hit_warm_cache_gate(&binary, tmp_dir.path(), cli.scale, timeout, &mut gate_flags)?;

    println!();
    println!("### Gate Summary");
    if gate_flags.is_empty() {
        println!(
            "- All gates OK (no NON-LINEAR, LOW_MBPS, HIGH_RSS, PARALLEL, WARM_CACHE, or TIMEOUT/ERR flags)."
        );
        Ok(())
    } else {
        for flag in &gate_flags {
            println!("- {flag}");
        }
        if cli.enforce {
            Err(format!(
                "Torture gate enforcement failed ({} violation(s)).",
                gate_flags.len()
            ))
        } else {
            Ok(())
        }
    }
}

fn generate_mixed_parallel_python_corpus(dir: &Path, scale: f64) -> Result<Vec<String>, String> {
    fs::create_dir_all(dir).map_err(|err| format!("failed to create {}: {err}", dir.display()))?;
    let mut files = Vec::with_capacity(64);
    let large_blocks = scaled(900, scale).max(20);
    let small_blocks = scaled(22, scale).max(2);

    let make_py_module = |seed: usize, blocks: usize| -> String {
        let mut s = String::with_capacity(blocks * 256);
        let _ = writeln!(&mut s, "import os as unused_mod_{seed}");
        for b in 0..blocks {
            let _ = writeln!(
                &mut s,
                "def fn_{seed}_{b}(obj, val):\n\
                 \x20   table = {{'k0': {b}, 'k1': val, 'k2': ({b}, {next})}}\n\
                 \x20   acc = obj.alpha_{m1}.beta_{m2}(val, table['k0'])\n\
                 \x20   if val == {b}:\n\
                 \x20       return acc + {b}\n\
                 \x20   elif val > {b}:\n\
                 \x20       return acc + val\n\
                 \x20   return acc\n",
                next = b + 1,
                m1 = (seed + b) % 16,
                m2 = (seed + b) % 8
            );
        }
        s
    };

    // 4 × ~200 KB large files
    for idx in 0..4_usize {
        let rel = format!("large_{idx}.py");
        write_fixture(dir, &rel, &make_py_module(idx, large_blocks))?;
        files.push(rel);
    }
    // 60 × ~5 KB small files
    for idx in 0..60_usize {
        let rel = format!("small_{idx:02}.py");
        write_fixture(dir, &rel, &make_py_module(100 + idx, small_blocks))?;
        files.push(rel);
    }
    Ok(files)
}

fn run_multi_file_case(
    binary: &Path,
    mode: &str,
    repo_root: &Path,
    list_file: &Path,
    workers: usize,
    cache_dir: Option<&Path>,
    timeout: Duration,
) -> Result<Result<TortureChildMetrics, String>, String> {
    let mut args = vec![
        String::from("--mode"),
        mode.to_owned(),
        String::from("--repo-root"),
        repo_root.display().to_string(),
        String::from("--files-list"),
        list_file.display().to_string(),
        String::from("--workers"),
        workers.to_string(),
        String::from("--profile-stages"),
    ];
    if let Some(dir) = cache_dir {
        args.push(String::from("--cache-dir"));
        args.push(dir.display().to_string());
    }
    match run_child_with_timeout(binary, &args, timeout)? {
        ChildOutcome::TimedOut => Ok(Err(String::from("TIMEOUT"))),
        ChildOutcome::Finished { rc, stdout, .. } => {
            if rc != 0 {
                return Ok(Err(format!("ERR:{rc}")));
            }
            match parse_child_metrics(&stdout) {
                Ok(metrics) => Ok(Ok(metrics)),
                Err(err) => Ok(Err(format!("ERR:{err}"))),
            }
        }
    }
}

fn run_parallel_scaling_gate(
    binary: &Path,
    tmp_dir: &Path,
    scale: f64,
    timeout: Duration,
    gate_flags: &mut Vec<String>,
) -> Result<(), String> {
    let corpus_dir = tmp_dir.join("parallel_corpus");
    let files = generate_mixed_parallel_python_corpus(&corpus_dir, scale)?;
    let list_file = tmp_dir.join("parallel_corpus.list");
    let mut list_content = String::new();
    for f in &files {
        let _ = writeln!(&mut list_content, "{f}");
    }
    fs::write(&list_file, list_content)
        .map_err(|err| format!("failed to write {}: {err}", list_file.display()))?;

    let avail = thread::available_parallelism()
        .map(std::num::NonZeroUsize::get)
        .unwrap_or(1);
    let par_workers = avail.clamp(1, 8);

    println!("### Part 4: Multi-Worker Parallel Speedup & Peak RSS Gate");
    println!();
    println!(
        "| Config | Files | Eval | Run (ms) | Speedup | Allocs | Alloc (KB) | RSS (MB) | RSS Ratio | Hits | Parity | Status |"
    );
    println!("|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---|---|");

    let r1 = run_multi_file_case(binary, "python", &corpus_dir, &list_file, 1, None, timeout)?;
    let rp = run_multi_file_case(
        binary,
        "python",
        &corpus_dir,
        &list_file,
        par_workers,
        None,
        timeout,
    )?;

    match (r1, rp) {
        (Ok(m1), Ok(mp)) => {
            let t1 = m1.run_ms();
            let tp = mp.run_ms();
            let speedup = if tp > 0.0 { t1 / tp } else { 0.0 };
            let rss_ratio = if m1.peak_rss_mb > 0.0 {
                mp.peak_rss_mb / m1.peak_rss_mb
            } else {
                0.0
            };
            let parity_ok = !m1.sha256_dedup.is_empty() && m1.sha256_dedup == mp.sha256_dedup;
            let invalid = m1.rules_loaded == 0
                || mp.rules_loaded == 0
                || m1.tally_evaluated != files.len()
                || mp.tally_evaluated != files.len()
                || m1.tally_refused_files > 0
                || mp.tally_refused_files > 0;
            let speedup_fail = avail >= 4 && par_workers >= 2 && tp > t1 * PARALLEL_MAX_WALL_RATIO;
            let rss_fail = mp.peak_rss_mb > m1.peak_rss_mb * PARALLEL_MAX_RSS_RATIO;
            let status = if invalid {
                "**ERR**"
            } else if !parity_ok {
                "**PARITY**"
            } else if speedup_fail {
                "**SLOW_PARALLEL**"
            } else if rss_fail {
                "**HIGH_PAR_RSS**"
            } else {
                "OK"
            };
            println!(
                "| 1w | {} | {} | {t1:.1} | 1.00x | {} | {:.1} | {:.1} | 1.00x | {} | base | OK |",
                files.len(),
                m1.tally_evaluated,
                m1.total_alloc_count,
                m1.alloc_kb(),
                m1.peak_rss_mb,
                m1.canonical_dedup_findings
            );
            println!(
                "| {par_workers}w (cores={avail}) | {} | {} | {tp:.1} | {speedup:.2}x | {} | {:.1} | {:.1} | {rss_ratio:.2}x | {} | {} | {status} |",
                files.len(),
                mp.tally_evaluated,
                mp.total_alloc_count,
                mp.alloc_kb(),
                mp.peak_rss_mb,
                mp.canonical_dedup_findings,
                if parity_ok { "exact" } else { "MISMATCH" }
            );
            if invalid {
                gate_flags.push(format!(
                    "ERR: parallel gate invalid run (1w eval={}, {par_workers}w eval={}, expected={})",
                    m1.tally_evaluated,
                    mp.tally_evaluated,
                    files.len()
                ));
            }
            if !parity_ok {
                gate_flags.push(format!(
                    "PARALLEL_PARITY: 1w sha256_dedup={} != {par_workers}w sha256_dedup={}",
                    m1.sha256_dedup, mp.sha256_dedup
                ));
            }
            if speedup_fail {
                gate_flags.push(format!(
                    "PARALLEL_SPEEDUP: {par_workers}w wall {tp:.1}ms > 1w {t1:.1}ms * {PARALLEL_MAX_WALL_RATIO:.2} (speedup={speedup:.2}x, cores={avail})"
                ));
            }
            if rss_fail {
                gate_flags.push(format!(
                    "PARALLEL_RSS: {par_workers}w RSS {:.1}MB > 1w {:.1}MB * {PARALLEL_MAX_RSS_RATIO:.1} (ratio={rss_ratio:.2}x)",
                    mp.peak_rss_mb, m1.peak_rss_mb
                ));
            }
        }
        (r1, rp) => {
            let s1 = match r1 {
                Ok(_) => String::from("ok"),
                Err(e) => e,
            };
            let sp = match rp {
                Ok(_) => String::from("ok"),
                Err(e) => e,
            };
            println!(
                "| 1w vs {par_workers}w | {} | — | {s1} / {sp} | — | — | — | — | — | — | — | **ERR** |",
                files.len()
            );
            gate_flags.push(format!(
                "ERR: parallel scaling gate failed (1w={s1}, {par_workers}w={sp})"
            ));
        }
    }
    Ok(())
}

fn generate_high_hit_python_corpus(dir: &Path, scale: f64) -> Result<(Vec<String>, usize), String> {
    fs::create_dir_all(dir).map_err(|err| format!("failed to create {}: {err}", dir.display()))?;
    let file_count = 25_usize;
    let imports_per_file = scaled(2_000, scale).max(40);
    let mut files = Vec::with_capacity(file_count);
    for fidx in 0..file_count {
        let rel = format!("hit_storm_{fidx:02}.py");
        let mut body = String::with_capacity(imports_per_file * 24);
        for i in 0..imports_per_file {
            let _ = writeln!(&mut body, "import os as os_{fidx}_{i}");
        }
        write_fixture(dir, &rel, &body)?;
        files.push(rel);
    }
    Ok((files, file_count * imports_per_file))
}

fn run_high_hit_warm_cache_gate(
    binary: &Path,
    tmp_dir: &Path,
    scale: f64,
    timeout: Duration,
    gate_flags: &mut Vec<String>,
) -> Result<(), String> {
    let corpus_dir = tmp_dir.join("warm_cache_corpus");
    let cache_dir = tmp_dir.join("warm_cache_store");
    let (files, expected_hits) = generate_high_hit_python_corpus(&corpus_dir, scale)?;
    let list_file = tmp_dir.join("warm_cache_corpus.list");
    let mut list_content = String::new();
    for f in &files {
        let _ = writeln!(&mut list_content, "{f}");
    }
    fs::write(&list_file, list_content)
        .map_err(|err| format!("failed to write {}: {err}", list_file.display()))?;

    println!("### Part 5: High-Hit Cold vs Warm Cache Force-Multiplier Gate");
    println!();
    println!(
        "| Pass | Files | Replayed | Run (ms) | Speedup | Allocs | Alloc (KB) | RSS (MB) | Hits | Parity | Status |"
    );
    println!("|---|---:|---:|---:|---:|---:|---:|---:|---:|---|---|");

    let cold = run_multi_file_case(
        binary,
        "python",
        &corpus_dir,
        &list_file,
        1,
        Some(&cache_dir),
        timeout,
    )?;
    let warm = run_multi_file_case(
        binary,
        "python",
        &corpus_dir,
        &list_file,
        1,
        Some(&cache_dir),
        timeout,
    )?;

    match (cold, warm) {
        (Ok(mc), Ok(mw)) => {
            let expected_files = files.len();
            let tc = mc.run_ms();
            let tw = mw.run_ms();
            let speedup = if tw > 0.0 { tc / tw } else { 0.0 };
            let parity_ok = !mc.sha256_dedup.is_empty() && mc.sha256_dedup == mw.sha256_dedup;
            let hits_ok = mc.canonical_dedup_findings >= expected_hits;
            let replayed_ok = mw.cache_replayed == expected_files && mw.tally_evaluated == 0;
            let speed_ok = tw <= tc / WARM_CACHE_MIN_SPEEDUP || tw < WARM_CACHE_FAST_FLOOR_MS;
            let invalid = mc.rules_loaded == 0
                || mw.rules_loaded == 0
                || mc.cache_replayed != 0
                || mc.tally_evaluated != expected_files
                || mc.tally_refused_files != 0
                || mw.tally_refused_files != 0
                || !hits_ok;
            let status = if invalid {
                "**ERR**"
            } else if !parity_ok {
                "**PARITY**"
            } else if !replayed_ok {
                "**NO_REPLAY**"
            } else if !speed_ok {
                "**SLOW_WARM**"
            } else {
                "OK"
            };
            println!(
                "| cold | {} | {} | {tc:.1} | 1.00x | {} | {:.1} | {:.1} | {} | base | OK |",
                expected_files,
                mc.cache_replayed,
                mc.total_alloc_count,
                mc.alloc_kb(),
                mc.peak_rss_mb,
                mc.canonical_dedup_findings
            );
            println!(
                "| warm | {} | {} | {tw:.1} | {speedup:.2}x | {} | {:.1} | {:.1} | {} | {} | {status} |",
                expected_files,
                mw.cache_replayed,
                mw.total_alloc_count,
                mw.alloc_kb(),
                mw.peak_rss_mb,
                mw.canonical_dedup_findings,
                if parity_ok { "exact" } else { "MISMATCH" }
            );
            if invalid {
                gate_flags.push(format!(
                    "ERR: warm_cache gate invalid run (cold_eval={}/{expected_files}, cold_replayed={}, cold_hits={}, expected>={expected_hits}, refused={}/{})",
                    mc.tally_evaluated, mc.cache_replayed, mc.canonical_dedup_findings, mc.tally_refused_files, mw.tally_refused_files
                ));
            }
            if !parity_ok {
                gate_flags.push(format!(
                    "WARM_CACHE_PARITY: cold sha256_dedup={} != warm sha256_dedup={}",
                    mc.sha256_dedup, mw.sha256_dedup
                ));
            }
            if !replayed_ok {
                gate_flags.push(format!(
                    "WARM_CACHE_REPLAY: warm pass replayed {} files with {} live evaluated (expected {expected_files} replayed, 0 live)",
                    mw.cache_replayed, mw.tally_evaluated
                ));
            }
            if !speed_ok {
                gate_flags.push(format!(
                    "WARM_CACHE_SPEEDUP: warm wall {tw:.1}ms > cold {tc:.1}ms / {WARM_CACHE_MIN_SPEEDUP:.1} and >= {WARM_CACHE_FAST_FLOOR_MS:.0}ms (speedup={speedup:.2}x)"
                ));
            }
        }
        (rc, rw) => {
            let sc = match rc {
                Ok(_) => String::from("ok"),
                Err(e) => e,
            };
            let sw = match rw {
                Ok(_) => String::from("ok"),
                Err(e) => e,
            };
            println!(
                "| cold vs warm | {} | — | {sc} / {sw} | — | — | — | — | — | — | **ERR** |",
                files.len()
            );
            gate_flags.push(format!(
                "ERR: warm_cache gate failed (cold={sc}, warm={sw})"
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_all_35_synthetic_and_8_linearity_pairs() {
        let dir = tempfile::tempdir().unwrap();
        generate_synthetic_torture_fixtures(dir.path(), 0.01).unwrap();

        assert_eq!(SYNTH_CASES.len(), 35);
        assert_eq!(REAL_CASES.len(), 12);
        assert_eq!(LINEARITY_SPECS.len(), 8);

        for case in &SYNTH_CASES {
            let p = dir.path().join(case.rel_file);
            assert!(p.is_file(), "missing synthetic fixture {}", case.rel_file);
            assert!(
                fs::metadata(&p).unwrap().len() > 0,
                "empty synthetic fixture {}",
                case.rel_file
            );
        }
        for spec in &LINEARITY_SPECS {
            for suffix in ["1x", "4x"] {
                let rel = format!("linearity/{}_{suffix}.{}", spec.shape, spec.ext);
                let p = dir.path().join(&rel);
                assert!(p.is_file(), "missing linearity fixture {rel}");
                assert!(fs::metadata(&p).unwrap().len() > 0, "empty {rel}");
            }
        }
    }

    #[test]
    fn metrics_run_ms_and_other_ms_clamp_cleanly() {
        let m = TortureChildMetrics {
            rules_loaded: 10,
            tally_evaluated: 1,
            canonical_dedup_findings: 0,
            tally_refused_files: 0,
            refused_error: None,
            sha256_dedup: String::from("abc123"),
            cache_replayed: 0,
            total_alloc_count: 120,
            total_alloc_bytes: 24_576,
            peak_rss_mb: 32.0,
            wall_ms: 100.0,
            proc_wall_s: 0.1,
            bind_ms: 10.0,
            compile_ms: 20.0,
            parse_ms: 15.0,
            projection_ms: 10.0,
            semantic_ms: 5.0,
            screen_ms: 5.0,
            match_ms: 20.0,
            publish_ms: 5.0,
            flow_ms: 2.0,
        };
        assert!((m.run_ms() - 70.0).abs() < 1e-6);
        assert!((m.other_ms() - 8.0).abs() < 1e-6);
    }

    #[test]
    fn parse_child_metrics_rejects_empty_and_incomplete_json() {
        assert!(parse_child_metrics("{}").is_err());
        assert!(parse_child_metrics(r#"{"rules_loaded": 5}"#).is_err());
        let missing_replay = r#"{"rules_loaded":5,"tally_evaluated":1,"canonical_dedup_findings":2,"tally_refused_files":0,"sha256_dedup":"abc","peak_rss_mb":42.5,"wall_ms":12.0,"proc_wall_s":0.02}"#;
        assert!(
            parse_child_metrics(missing_replay).is_err(),
            "missing cache_replayed must fail"
        );
        let valid = r#"{"rules_loaded":5,"tally_evaluated":1,"canonical_dedup_findings":2,"tally_refused_files":0,"sha256_dedup":"abc","cache_replayed":0,"peak_rss_mb":42.5,"wall_ms":12.0,"proc_wall_s":0.02}"#;
        let parsed = parse_child_metrics(valid).expect("valid summary json");
        assert_eq!(parsed.rules_loaded, 5);
        assert_eq!(parsed.tally_evaluated, 1);
        assert_eq!(parsed.canonical_dedup_findings, 2);
        assert_eq!(parsed.tally_refused_files, 0);
        assert_eq!(parsed.cache_replayed, 0);
    }

    #[test]
    fn ts_wide_obj_exercises_functions_and_returns_for_edge_pack() {
        let ts = gen_ts_wide_obj(64);
        assert!(ts.contains("export function fn_0("));
        assert!(ts.contains("return "));
    }

    #[test]
    fn parse_torture_cli_handles_all_flags() {
        let args: Vec<String> = [
            "--enforce",
            "--skip-linearity",
            "--skip-real",
            "--with-edge-gate",
            "--corpora",
            "/tmp/custom-corpora",
            "--scale",
            "0.25",
            "--timeout",
            "15",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect();
        let cli = parse_torture_cli(&args).unwrap();
        assert!(cli.enforce);
        assert!(cli.skip_linearity);
        assert!(cli.skip_real);
        assert!(cli.with_edge_gate);
        assert_eq!(cli.corpora, PathBuf::from("/tmp/custom-corpora"));
        assert!((cli.scale - 0.25).abs() < 1e-9);
        assert_eq!(cli.timeout_secs, 15);
    }

    #[test]
    fn generates_mixed_parallel_and_high_hit_warm_cache_corpora() {
        let dir = tempfile::tempdir().unwrap();
        let par_dir = dir.path().join("parallel");
        let par_files = generate_mixed_parallel_python_corpus(&par_dir, 1.0).unwrap();
        assert_eq!(par_files.len(), 64);
        let large_bytes = fs::metadata(par_dir.join("large_0.py")).unwrap().len();
        let small_bytes = fs::metadata(par_dir.join("small_00.py")).unwrap().len();
        assert!(
            large_bytes >= 150_000,
            "expected ~200 KB large file, got {large_bytes} bytes"
        );
        assert!(
            small_bytes >= 3_000,
            "expected ~5 KB small file, got {small_bytes} bytes"
        );

        let warm_dir = dir.path().join("warm");
        let (warm_files, expected_hits) = generate_high_hit_python_corpus(&warm_dir, 1.0).unwrap();
        assert_eq!(warm_files.len(), 25);
        assert_eq!(expected_hits, 50_000);
        for f in &warm_files {
            assert!(warm_dir.join(f).is_file());
        }
    }

    #[test]
    fn alloc_thrash_ceiling_rejects_excessive_alloc_ratio_and_allows_normal_runs() {
        let source_bytes = 300 * 1024_u64; // 300 KiB >= 256 KiB threshold
        // Normal 1,500x allocation ratio passes cleanly.
        assert_eq!(
            check_synth_alloc_thrash(
                "synth/py_deep",
                "python",
                source_bytes,
                source_bytes * 1_500
            ),
            None
        );
        // Exact boundary 5,000x passes cleanly.
        assert_eq!(
            check_synth_alloc_thrash(
                "synth/py_deep",
                "python",
                source_bytes,
                source_bytes * 5_000
            ),
            None
        );
        // Caught 29,000x thrash fails closed with ALLOC_THRASH.
        let thrash = check_synth_alloc_thrash(
            "synth/py_deep",
            "python",
            source_bytes,
            source_bytes * 29_000,
        )
        .expect("29,000x ratio must trigger ALLOC_THRASH");
        assert!(thrash.contains("ALLOC_THRASH"), "{thrash}");
        // Files below 256 KiB threshold are exempt from the ratio ceiling.
        assert_eq!(
            check_synth_alloc_thrash("synth/tiny", "python", 4 * 1024, 4 * 1024 * 50_000),
            None
        );
        // Real corpora are checked separately by throughput/RSS budgets, not synth ratio ceiling.
        assert_eq!(
            check_synth_alloc_thrash("real/django", "python", source_bytes, source_bytes * 10_000),
            None
        );
    }
}
