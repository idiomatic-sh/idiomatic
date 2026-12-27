//! Self-contained synthetic pathological torture pack generator and gate runner.
//!
//! Generates deterministic pathological source files across Python, Rust, TypeScript,
//! and a multi-language Tastemaker barrel fan-in project inside a temporary directory
//! in <50 ms (zero external git clones or evidence checkouts required), then executes
//! the release `e2e-shootout` binary against all four packs and enforces strict
//! Peak RSS, wall-time, health, and SHA-256 determinism ceilings.

use crate::gate::{GateRow, parse_summary, run_child};
use serde_json::json;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

/// Static budget specification for one synthetic torture pack.
pub struct TorturePackSpec {
    pub name: &'static str,
    pub mode: &'static str,
    pub expected_files: usize,
    pub expected_rules: usize,
    pub min_rows: usize,
    pub max_wall_s: f64,
    pub max_rss_mb: f64,
}

/// Tight ceilings per torture pack (1-worker cold pass, release `--features jemalloc`).
/// Anchored to measured floors with ~25% headroom so any quadratic AST/operator blowup
/// or multi-GB RSS regression fails immediately.
pub const TORTURE_PACKS: [TorturePackSpec; 4] = [
    TorturePackSpec {
        name: "torture-python",
        mode: "python",
        expected_files: 5,
        expected_rules: 418,
        min_rows: 3,
        max_wall_s: 2.50,
        max_rss_mb: 480.0,
    },
    TorturePackSpec {
        name: "torture-rust",
        mode: "rust",
        expected_files: 4,
        expected_rules: 70,
        min_rows: 1,
        max_wall_s: 1.00,
        max_rss_mb: 80.0,
    },
    TorturePackSpec {
        name: "torture-typescript",
        mode: "typescript",
        expected_files: 4,
        expected_rules: 96,
        min_rows: 1,
        max_wall_s: 2.50,
        max_rss_mb: 200.0,
    },
    TorturePackSpec {
        name: "torture-tastemaker",
        mode: "tastemaker",
        expected_files: 109,
        expected_rules: 5,
        min_rows: 410,
        max_wall_s: 1.00,
        max_rss_mb: 60.0,
    },
];

/// Generated filesystem locations for one torture pack.
pub struct GeneratedFixture {
    pub repo_dir: PathBuf,
    pub tastemaker_pack: Option<PathBuf>,
}

fn write_text(path: &Path, text: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|err| format!("failed to create {}: {err}", parent.display()))?;
    }
    fs::write(path, text).map_err(|err| format!("failed to write {}: {err}", path.display()))
}

fn build_1mb_line(
    prefix: &str,
    render_item: impl Fn(usize, &mut String),
    sep: &str,
    suffix: &str,
    target_bytes: usize,
) -> String {
    let mut sample = String::new();
    render_item(9999, &mut sample);
    let step = sample.len() + sep.len();
    let body_target = target_bytes.saturating_sub(prefix.len() + suffix.len());
    let count = body_target.div_ceil(step).max(1);
    let mut out = String::with_capacity(target_bytes + step);
    out.push_str(prefix);
    for idx in 0..count {
        if idx > 0 {
            out.push_str(sep);
        }
        render_item(idx, &mut out);
    }
    out.push_str(suffix);
    out.push('\n');
    out
}

/// Generate pathological Python fixtures for Ruff 418-rule torture.
pub fn generate_python_torture(root: &Path) -> Result<PathBuf, String> {
    let py_dir = root.join("python");
    fs::create_dir_all(&py_dir)
        .map_err(|err| format!("failed to create {}: {err}", py_dir.display()))?;

    // 1. 4,000-element literal list.
    let mut elems = String::with_capacity(24_000);
    for i in 0..4_000_usize {
        if i > 0 {
            elems.push_str(", ");
        }
        let _ = write!(&mut elems, "{i}");
    }
    write_text(
        &py_dir.join("list_4000.py"),
        &format!(
            "\"\"\"4,000-element literal list.\"\"\"\n\nITEMS: list[int] = [{elems}]\n\n\ndef total() -> int:\n    return sum(ITEMS)\n"
        ),
    )?;

    // 2. 500-char regex literal.
    let mut alts = String::with_capacity(600);
    for i in 0..64_usize {
        if i > 0 {
            alts.push('|');
        }
        let _ = write!(&mut alts, "tok_{i:03}");
    }
    write_text(
        &py_dir.join("regex_500.py"),
        &format!(
            "\"\"\"500+ char regex.\"\"\"\nimport re\n\nPATTERN = re.compile(r\"(?:{alts})[0-9a-z_]+\")\n\n\ndef match_token(value: str) -> bool:\n    return PATTERN.search(value) is not None\n"
        ),
    )?;

    // 3. Deeply nested expressions (80 levels).
    let depth = 80_usize;
    let nested = format!("{}{}{}", "(".repeat(depth), "x + 1", " + 1)".repeat(depth));
    write_text(
        &py_dir.join("deep_expr_80.py"),
        &format!(
            "\"\"\"80-level deeply nested expression.\"\"\"\n\n\ndef compute(x: int) -> int:\n    return {nested}\n"
        ),
    )?;

    // 4. 200-branch if/elif chain.
    let mut branches = String::from(
        "\"\"\"200-branch if/elif chain.\"\"\"\n\n\ndef dispatch(code: int) -> int:\n    if code == 0:\n        return 100\n",
    );
    for i in 1..200_usize {
        let _ = writeln!(
            &mut branches,
            "    elif code == {i}:\n        return {}",
            100 + i
        );
    }
    branches.push_str("    else:\n        return -1\n");
    write_text(&py_dir.join("elif_200.py"), &branches)?;

    // 5. ~1 MB minified 1-line module.
    let minified = build_1mb_line(
        "RECORDS=[",
        |i, buf| {
            let _ = write!(
                buf,
                "{{\"id\":{i},\"name\":\"rec_{i:05}\",\"payload\":\"minified_python_entry_payload_{i:05}_abcdef0123456789\"}}"
            );
        },
        ",",
        "]",
        1_048_576,
    );
    write_text(&py_dir.join("minified_1mb.py"), &minified)?;

    Ok(py_dir)
}

/// Generate pathological Rust fixtures for Clippy 70-rule torture.
pub fn generate_rust_torture(root: &Path) -> Result<PathBuf, String> {
    let rs_dir = root.join("rust");
    fs::create_dir_all(&rs_dir)
        .map_err(|err| format!("failed to create {}: {err}", rs_dir.display()))?;

    // 1. 4,000-element array literal.
    let mut elems = String::with_capacity(24_000);
    for i in 0..4_000_usize {
        if i > 0 {
            elems.push_str(", ");
        }
        let _ = write!(&mut elems, "{i}");
    }
    write_text(
        &rs_dir.join("array_4000.rs"),
        &format!(
            "pub const TABLE: [u32; 4000] = [{elems}];\n\npub fn checksum() -> u32 {{\n    TABLE.iter().copied().sum()\n}}\n"
        ),
    )?;

    // 2. Wide 200-arm match (plus one intentional `if_same_then_else`).
    let mut arms = String::with_capacity(4_000);
    for i in 0..200_usize {
        let _ = writeln!(&mut arms, "        {i} => {},", i * 3 + 1);
    }
    write_text(
        &rs_dir.join("match_200.rs"),
        &format!(
            "pub fn classify(code: u32) -> u32 {{\n    let fallback = if code == 999 {{ 1 }} else {{ 1 }};\n    match code {{\n{arms}        _ => fallback,\n    }}\n}}\n"
        ),
    )?;

    // 3. Deeply nested blocks (64 levels).
    let depth = 64_usize;
    let mut open_blocks = String::new();
    for i in 0..depth {
        let _ = write!(&mut open_blocks, "{{ let v_{i}: u32 = {i}; ");
    }
    let mut close_blocks = String::new();
    for i in (0..depth).rev() {
        let _ = write!(&mut close_blocks, "v_{i} + ");
    }
    close_blocks.push('0');
    close_blocks.push_str(&" }".repeat(depth));
    write_text(
        &rs_dir.join("deep_blocks.rs"),
        &format!("pub fn nested() -> u32 {{\n    {open_blocks}{close_blocks}\n}}\n"),
    )?;

    // 4. Huge struct + impl file (200 fields + 200 methods).
    let mut fields = String::new();
    let mut inits = String::new();
    let mut methods = String::new();
    for i in 0..200_usize {
        let _ = writeln!(&mut fields, "    pub field_{i:03}: u64,");
        let _ = writeln!(&mut inits, "            field_{i:03}: seed + {i},");
        let _ = writeln!(
            &mut methods,
            "    pub const fn get_{i:03}(&self) -> u64 {{ self.field_{i:03} }}"
        );
    }
    write_text(
        &rs_dir.join("huge_struct_impl.rs"),
        &format!(
            "#[derive(Clone, Debug)]\npub struct MegaState {{\n{fields}}}\n\nimpl MegaState {{\n    pub const fn seeded(seed: u64) -> Self {{\n        Self {{\n{inits}        }}\n    }}\n\n{methods}}}\n"
        ),
    )?;

    Ok(rs_dir)
}

/// Generate pathological TypeScript/JS fixtures for oxlint 96-rule torture.
pub fn generate_typescript_torture(root: &Path) -> Result<PathBuf, String> {
    let ts_dir = root.join("typescript");
    fs::create_dir_all(&ts_dir)
        .map_err(|err| format!("failed to create {}: {err}", ts_dir.display()))?;

    // 1. 4,300-element numeric array (`files.ts`-style).
    let mut elems = String::with_capacity(26_000);
    for i in 0..4_300_usize {
        if i > 0 {
            elems.push_str(", ");
        }
        let _ = write!(&mut elems, "{i}");
    }
    write_text(
        &ts_dir.join("array_4300.ts"),
        &format!(
            "export const BYTE_TABLE: readonly number[] = [{elems}];\n\nexport function sumTable(): number {{\n  return BYTE_TABLE.reduce((acc, v) => acc + v, 0);\n}}\n"
        ),
    )?;

    // 2. 516-member regex character class (`markedGfmHeadingIdPlugin.ts`-style).
    let mut members = String::with_capacity(3_200);
    for i in 0..516_u32 {
        let _ = write!(&mut members, "\\u{:04x}", 0x0100 + i);
    }
    write_text(
        &ts_dir.join("regex_516.ts"),
        &format!(
            "export const HEADING_STRIP_RE = /[{members}]+/g;\n\nexport function slugify(raw: string): string {{\n  return raw.replace(HEADING_STRIP_RE, '-');\n}}\n"
        ),
    )?;

    // 3. ~1 MB minified 1-line JS/TS file.
    let minified = build_1mb_line(
        "export const BUNDLE=[",
        |i, buf| {
            let _ = write!(
                buf,
                "{{\"id\":{i},\"name\":\"mod_{i:05}\",\"payload\":\"minified_js_bundle_payload_{i:05}_abcdef0123456789\"}}"
            );
        },
        ",",
        "];",
        1_048_576,
    );
    write_text(&ts_dir.join("minified_1mb.js"), &minified)?;

    // 4. Deeply nested ternary + parenthesized expressions (60 levels).
    let mut expr = String::from("x");
    for i in 0..60_usize {
        expr = format!("((x > {i}) ? ({expr} + 1) : ({i}))");
    }
    write_text(
        &ts_dir.join("deep_ternary.ts"),
        &format!("export function pick(x: number): number {{\n  return {expr};\n}}\n"),
    )?;

    Ok(ts_dir)
}

/// Generate a synthetic multi-language repo with a 100-file barrel fan-in + Tastemaker pack JSON.
pub fn generate_tastemaker_torture(root: &Path) -> Result<(PathBuf, PathBuf), String> {
    let tm_dir = root.join("tastemaker");
    fs::create_dir_all(&tm_dir)
        .map_err(|err| format!("failed to create {}: {err}", tm_dir.display()))?;

    let mut corpus_files: Vec<String> = Vec::new();
    let mut hub_lines: Vec<String> = vec![String::from("// Synthetic 100-leaf barrel fan-in hub.")];
    for i in 0..100_usize {
        let rel = format!("src/leaves/leaf_{i:03}.ts");
        corpus_files.push(rel.clone());
        write_text(
            &tm_dir.join(&rel),
            &format!(
                "// leaf {i}\nexport const VAL_{i:03}: number = {i};\nexport function leafFn_{i:03}(x: number): number {{ return x + VAL_{i:03}; }}\n"
            ),
        )?;
        hub_lines.push(format!(
            "import {{ VAL_{i:03}, leafFn_{i:03} }} from './leaves/leaf_{i:03}';\nexport {{ VAL_{i:03}, leafFn_{i:03} }};"
        ));
    }
    let hub_rel = String::from("src/index.ts");
    corpus_files.push(hub_rel.clone());
    write_text(&tm_dir.join(&hub_rel), &(hub_lines.join("\n") + "\n"))?;

    let extra_files = [
        (
            "src/rs/lib.rs",
            "// Rust entry\npub fn rust_entry(x: u32) -> u32 { x + 1 }\n",
        ),
        (
            "src/py/app.py",
            "# Python entry\ndef py_entry(x: int) -> int:\n    return x + 1\n",
        ),
        (
            "src/go/main.go",
            "package main\n// Go entry\nfunc goEntry(x int) int { return x + 1 }\n",
        ),
        (
            "config/app.toml",
            "[service]\nname = \"torture\"\nworkers = 1\n",
        ),
        (
            "config/data.json",
            "{\"service\": \"torture\", \"fanIn\": 100}\n",
        ),
        (
            "web/index.html",
            "<!doctype html><html><body><h1>Torture</h1></body></html>\n",
        ),
        ("web/style.css", "/* style */\nbody { color: #111; }\n"),
        (
            "README.md",
            "# Torture Multi-Lang Fixture\n\nSynthetic 100-file barrel fan-in.\n",
        ),
    ];
    for (rel, content) in extra_files {
        corpus_files.push(rel.to_owned());
        write_text(&tm_dir.join(rel), content)?;
    }

    let placed_rows: Vec<serde_json::Value> = corpus_files
        .iter()
        .map(|rel| {
            json!({
                "path": rel,
                "entry": "torture-entry",
                "package": "torture.pkg",
                "template": "torture-template",
                "version": "0.1.0",
                "spec": "torture.pkg/barrel",
            })
        })
        .collect();

    let rules = json!([
        {
            "id": "torture/barrel-fanin-reexports",
            "category": "rule",
            "language": "typescript",
            "query": concat!(
                "match imp: \"import-specifier\" { imported: nm: identifier } where imp.file = \"src/index.ts\";\n",
                "extract barrel_imports (file = imp.file, loc = imp.span, binding = nm.text);\n",
                "match fn_node: \"function-declaration\" { id: fn_name: identifier };\n",
                "extract ts_defs (file = fn_node.file, name = fn_name.text);\n",
                "compare l in barrel_imports, r in ts_defs\n",
                "where l.binding = r.name;\n",
                "emit l.loc (binding = l.binding, def_file = r.file);\n"
            ),
            "parameters": {},
            "include": ["**"],
            "exclude": [],
        },
        {
            "id": "torture/barrel-hub-fanin-limit",
            "category": "rule",
            "language": "typescript",
            "query": concat!(
                "param max_fanin: number;\n",
                "match imp: \"import-specifier\" { imported: nm: identifier };\n",
                "extract hub_imports (file = imp.file, binding = nm.text);\n",
                "compare f in files\n",
                "where count(i in hub_imports distinct binding where i.file = f.path) > $max_fanin;\n",
                "emit f.path;\n"
            ),
            "parameters": { "max_fanin": 50 },
            "include": ["**"],
            "exclude": [],
        },
        {
            "id": "torture/placed-functions",
            "category": "rule",
            "language": "typescript",
            "query": concat!(
                "match fn_node: \"function-declaration\" { id: nm: identifier };\n",
                "extract placed_fns (file = fn_node.file, loc = fn_node.span, name = nm.text);\n",
                "compare l in placed_fns, r in \"tastemaker.placed\"\n",
                "where l.file = r.path;\n",
                "emit l.loc (name = l.name, spec = r.spec);\n"
            ),
            "parameters": {},
            "include": ["**"],
            "exclude": [],
        },
        {
            "id": "torture/line-budget",
            "category": "rule",
            "language": "rust",
            "query": concat!(
                "param max_lines: number;\n",
                "compare f in files\n",
                "where f.lines > $max_lines;\n",
                "emit f.path;\n"
            ),
            "parameters": { "max_lines": 80 },
            "include": ["**"],
            "exclude": [],
        },
        {
            "id": "torture/multi-lang-comments",
            "category": "rule",
            "languages": ["rust", "python", "go"],
            "query": concat!(
                "match c: token comment;\n",
                "emit c;\n"
            ),
            "parameters": {},
            "include": ["**"],
            "exclude": [],
        },
    ]);

    corpus_files.sort();
    let pack = json!({
        "corpus_files": corpus_files,
        "placed": placed_rows,
        "beside": [],
        "rules": rules,
    });
    let pack_path = root.join("tastemaker_pack.json");
    let rendered = serde_json::to_string(&pack)
        .map_err(|err| format!("failed to serialize tastemaker torture pack: {err}"))?;
    write_text(&pack_path, &rendered)?;
    Ok((tm_dir, pack_path))
}

/// Generate all four synthetic torture packs in `work_dir` and return `(specs, gen_ms)`.
pub fn generate_all_torture_fixtures(
    work_dir: &Path,
) -> Result<(BTreeMap<&'static str, GeneratedFixture>, f64), String> {
    let t0 = Instant::now();
    let py_dir = generate_python_torture(work_dir)?;
    let rs_dir = generate_rust_torture(work_dir)?;
    let ts_dir = generate_typescript_torture(work_dir)?;
    let (tm_dir, tm_pack) = generate_tastemaker_torture(work_dir)?;
    let gen_ms = t0.elapsed().as_secs_f64() * 1000.0;
    let mut specs = BTreeMap::new();
    specs.insert(
        "torture-python",
        GeneratedFixture {
            repo_dir: py_dir,
            tastemaker_pack: None,
        },
    );
    specs.insert(
        "torture-rust",
        GeneratedFixture {
            repo_dir: rs_dir,
            tastemaker_pack: None,
        },
    );
    specs.insert(
        "torture-typescript",
        GeneratedFixture {
            repo_dir: ts_dir,
            tastemaker_pack: None,
        },
    );
    specs.insert(
        "torture-tastemaker",
        GeneratedFixture {
            repo_dir: tm_dir,
            tastemaker_pack: Some(tm_pack),
        },
    );
    Ok((specs, gen_ms))
}

/// Run all 4 synthetic pathological torture packs (two independent cold 1w runs for true SHA-256 determinism).
pub fn run_torture_gate(
    binary: &Path,
    py_pack: &Path,
    rs_pack: &Path,
    ts_pack: &Path,
    work_dir: &Path,
    wall_scale: f64,
) -> Result<(Vec<GateRow>, Vec<String>, f64), String> {
    let (fixture_specs, gen_ms) =
        generate_all_torture_fixtures(&work_dir.join("torture-fixtures"))?;
    let mut rows = Vec::new();
    let mut failures = Vec::new();

    for cfg in &TORTURE_PACKS {
        let Some(spec) = fixture_specs.get(cfg.name) else {
            failures.push(format!("{}: missing generated fixture", cfg.name));
            continue;
        };
        let mut args = vec![
            String::from("--mode"),
            cfg.mode.to_owned(),
            String::from("--repo-root"),
            spec.repo_dir.display().to_string(),
            String::from("--workers"),
            String::from("1"),
        ];
        match cfg.mode {
            "python" => {
                args.push(String::from("--python-pack"));
                args.push(py_pack.display().to_string());
                args.push(String::from("--include-ruf100"));
            }
            "rust" => {
                args.push(String::from("--rust-pack"));
                args.push(rs_pack.display().to_string());
            }
            "typescript" => {
                args.push(String::from("--typescript-pack"));
                args.push(ts_pack.display().to_string());
            }
            "tastemaker" => {
                if let Some(pack) = &spec.tastemaker_pack {
                    args.push(String::from("--tastemaker-pack"));
                    args.push(pack.display().to_string());
                }
                args.push(String::from("--subset"));
                args.push(String::from("placed"));
            }
            _ => {}
        }

        // Pass 1: independent cold 1w run (no cache).
        let r1 = run_child(binary, &args)?;
        if r1.rc != 0 {
            failures.push(format!(
                "{} cold 1w pass 1 exited {}: {}",
                cfg.name,
                r1.rc,
                r1.stderr.trim()
            ));
            continue;
        }
        let p1 = parse_summary(&r1.stdout, &format!("{} cold 1w pass 1", cfg.name))?;

        // Pass 2: independent cold 1w run (no cache) to verify true evaluation SHA-256 determinism.
        let r2 = run_child(binary, &args)?;
        if r2.rc != 0 {
            failures.push(format!(
                "{} cold 1w pass 2 exited {}: {}",
                cfg.name,
                r2.rc,
                r2.stderr.trim()
            ));
            continue;
        }
        let p2 = parse_summary(&r2.stdout, &format!("{} cold 1w pass 2", cfg.name))?;

        let wall_s = p1.wall_ms.max(p2.wall_ms) / 1000.0;
        let cpu_s = p1.cpu_ms.max(p2.cpu_ms) / 1000.0;
        let rss_mb = p1.peak_rss_mb.max(p2.peak_rss_mb);
        let wall_budget = cfg.max_wall_s * wall_scale;

        let mut pack_ok = true;
        if rss_mb <= 0.0 {
            pack_ok = false;
            failures.push(format!(
                "{}: unavailable peak_rss_mb telemetry ({rss_mb:.1} MB)",
                cfg.name
            ));
        }
        if let Some(ref err) = p1.refused_error {
            pack_ok = false;
            failures.push(format!("{}: refused_error={err:?}", cfg.name));
        }
        if p1.unknowns != 0 {
            pack_ok = false;
            failures.push(format!(
                "{}: unknowns={} (expected 0)",
                cfg.name, p1.unknowns
            ));
        }
        if p1.unread != 0 {
            pack_ok = false;
            failures.push(format!("{}: unread={} (expected 0)", cfg.name, p1.unread));
        }
        if p1.files_listed != cfg.expected_files {
            pack_ok = false;
            failures.push(format!(
                "{}: files_listed={} (expected {})",
                cfg.name, p1.files_listed, cfg.expected_files
            ));
        }
        if p1.tally_files != cfg.expected_files {
            pack_ok = false;
            failures.push(format!(
                "{}: tally_files={} (expected {})",
                cfg.name, p1.tally_files, cfg.expected_files
            ));
        }
        if p1.tally_refused_files != 0 || p1.tally_refused != 0 {
            pack_ok = false;
            failures.push(format!(
                "{}: unexpected refusals tally_refused_files={} tally_refused={} (expected 0)",
                cfg.name, p1.tally_refused_files, p1.tally_refused
            ));
        }
        if p1.rules_loaded != cfg.expected_rules {
            pack_ok = false;
            failures.push(format!(
                "{}: rules_loaded={} (expected {})",
                cfg.name, p1.rules_loaded, cfg.expected_rules
            ));
        }
        if p1.rows_emitted < cfg.min_rows {
            pack_ok = false;
            failures.push(format!(
                "{}: rows_emitted={} < min_rows={}",
                cfg.name, p1.rows_emitted, cfg.min_rows
            ));
        }

        let det_ok = p1.rows_emitted == p2.rows_emitted
            && p1.sha256_all == p2.sha256_all
            && p1.unknowns == p2.unknowns
            && p1.unread == p2.unread
            && p2.refused_error.is_none()
            && p2.tally_files == cfg.expected_files
            && p2.tally_refused_files == 0
            && p2.tally_refused == 0;
        if !det_ok {
            pack_ok = false;
            failures.push(format!(
                "{}: cold-to-cold determinism mismatch: pass1=({}, {}, tally_files={}) vs pass2=({}, {}, tally_files={})",
                cfg.name,
                p1.rows_emitted,
                &p1.sha256_all[..p1.sha256_all.len().min(16)],
                p1.tally_files,
                p2.rows_emitted,
                &p2.sha256_all[..p2.sha256_all.len().min(16)],
                p2.tally_files
            ));
        }
        if wall_s > wall_budget {
            pack_ok = false;
            failures.push(format!(
                "{} cold 1w wall {:.3}s > budget {:.3}s",
                cfg.name, wall_s, wall_budget
            ));
        }
        if rss_mb > cfg.max_rss_mb {
            pack_ok = false;
            failures.push(format!(
                "{} cold 1w RSS {:.1} MB > budget {:.1} MB",
                cfg.name, rss_mb, cfg.max_rss_mb
            ));
        }

        let det_label = if det_ok {
            p1.sha256_all[..p1.sha256_all.len().min(8)].to_owned()
        } else {
            String::from("FAIL")
        };

        rows.push(GateRow {
            target: cfg.name.to_owned(),
            pass: String::from("torture 1w"),
            files: p1.files_listed,
            rules: p1.rules_loaded,
            parity: format!("{} rows", p1.rows_emitted),
            wall_s,
            wall_budget_s: wall_budget,
            cpu_s,
            process_wall_s: p1
                .proc_wall_s
                .max(p2.proc_wall_s)
                .max(r1.proc_wall_s.max(r2.proc_wall_s)),
            process_cpu_s: p1.proc_cpu_s.max(p2.proc_cpu_s),
            rss_mb,
            rss_budget_mb: cfg.max_rss_mb,
            det: det_label,
            effective_workers: Some(p1.effective_workers),
            sha256_all: Some(p1.sha256_all),
            sha256_unsorted: p1.sha256_unsorted,
            unknowns: Some(p1.unknowns),
            unread: Some(p1.unread),
            ok: pack_ok,
            oracle: None,
            inc_meta: None,
            refused_files: Some(p1.tally_refused_files),
            refused: Some(p1.tally_refused),
        });
    }

    Ok((rows, failures, gen_ms))
}
