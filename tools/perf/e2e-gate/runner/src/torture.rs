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
use std::fmt::{self, Write as _};
use std::fs;
use std::io;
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

fn format_io_error(action: &str, path: &Path, err: &io::Error) -> String {
    let mut msg = String::with_capacity(128);
    write!(&mut msg, "{action} {}: {err}", path.display()).unwrap_or(());
    msg
}

fn write_file_io(path: &Path, text: &str) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, text)
}

fn write_text(path: &Path, text: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|err| {
            let mut msg = String::with_capacity(128);
            write!(&mut msg, "failed to create {}: {err}", parent.display()).unwrap_or(());
            msg
        })?;
    }
    fs::write(path, text).map_err(|err| {
        let mut msg = String::with_capacity(128);
        write!(&mut msg, "failed to write {}: {err}", path.display()).unwrap_or(());
        msg
    })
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
        .map_err(|err| format_io_error("failed to create", &py_dir, &err))?;

    // 1. 4,000-element literal list.
    let mut list_src = String::with_capacity(25_000);
    list_src.push_str("\"\"\"4,000-element literal list.\"\"\"\n\nITEMS: list[int] = [");
    for i in 0..4_000_usize {
        if i > 0 {
            list_src.push_str(", ");
        }
        write!(&mut list_src, "{i}").unwrap_or(());
    }
    list_src.push_str("]\n\n\ndef total() -> int:\n    return sum(ITEMS)\n");
    write_text(&py_dir.join("list_4000.py"), &list_src)?;

    // 2. 500-char regex literal.
    let mut regex_src = String::with_capacity(800);
    regex_src.push_str("\"\"\"500+ char regex.\"\"\"\nimport re\n\nPATTERN = re.compile(r\"(?:");
    for i in 0..64_usize {
        if i > 0 {
            regex_src.push('|');
        }
        write!(&mut regex_src, "tok_{i:03}").unwrap_or(());
    }
    regex_src.push_str(
        ")[0-9a-z_]+\")\n\n\ndef match_token(value: str) -> bool:\n    return PATTERN.search(value) is not None\n",
    );
    write_text(&py_dir.join("regex_500.py"), &regex_src)?;

    // 3. Deeply nested expressions (80 levels).
    let depth = 80_usize;
    let mut deep_src = String::with_capacity(640);
    deep_src.push_str("\"\"\"80-level deeply nested expression.\"\"\"\n\n\ndef compute(x: int) -> int:\n    return ");
    for _ in 0..depth {
        deep_src.push('(');
    }
    deep_src.push_str("x + 1");
    for _ in 0..depth {
        deep_src.push_str(" + 1)");
    }
    deep_src.push('\n');
    write_text(&py_dir.join("deep_expr_80.py"), &deep_src)?;

    // 4. 200-branch if/elif chain.
    let mut branches = String::with_capacity(8_192);
    branches.push_str(
        "\"\"\"200-branch if/elif chain.\"\"\"\n\n\ndef dispatch(code: int) -> int:\n    if code == 0:\n        return 100\n",
    );
    for i in 1..200_usize {
        writeln!(
            &mut branches,
            "    elif code == {i}:\n        return {}",
            100 + i
        )
        .unwrap_or(());
    }
    branches.push_str("    else:\n        return -1\n");
    write_text(&py_dir.join("elif_200.py"), &branches)?;

    // 5. ~1 MB minified 1-line module.
    let minified = build_1mb_line(
        "RECORDS=[",
        |i, buf| {
            write!(
                buf,
                "{{\"id\":{i},\"name\":\"rec_{i:05}\",\"payload\":\"minified_python_entry_payload_{i:05}_abcdef0123456789\"}}"
            ).unwrap_or(());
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
        .map_err(|err| format_io_error("failed to create", &rs_dir, &err))?;

    // 1. 4,000-element array literal.
    let mut array_src = String::with_capacity(25_000);
    array_src.push_str("pub const TABLE: [u32; 4000] = [");
    for i in 0..4_000_usize {
        if i > 0 {
            array_src.push_str(", ");
        }
        write!(&mut array_src, "{i}").unwrap_or(());
    }
    array_src.push_str("];\n\npub fn checksum() -> u32 {\n    TABLE.iter().copied().sum()\n}\n");
    write_text(&rs_dir.join("array_4000.rs"), &array_src)?;

    // 2. Wide 200-arm match (plus one intentional `if_same_then_else`).
    let mut match_src = String::with_capacity(5_000);
    match_src.push_str(
        "pub fn classify(code: u32) -> u32 {\n    let fallback = if code == 999 { 1 } else { 1 };\n    match code {\n",
    );
    for i in 0..200_usize {
        writeln!(&mut match_src, "        {i} => {},", i * 3 + 1).unwrap_or(());
    }
    match_src.push_str("        _ => fallback,\n    }\n}\n");
    write_text(&rs_dir.join("match_200.rs"), &match_src)?;

    // 3. Deeply nested blocks (64 levels).
    let depth = 64_usize;
    let mut deep_src = String::with_capacity(4_096);
    deep_src.push_str("pub fn nested() -> u32 {\n    ");
    for i in 0..depth {
        write!(&mut deep_src, "{{ let v_{i}: u32 = {i}; ").unwrap_or(());
    }
    for i in (0..depth).rev() {
        write!(&mut deep_src, "v_{i} + ").unwrap_or(());
    }
    deep_src.push('0');
    for _ in 0..depth {
        deep_src.push_str(" }");
    }
    deep_src.push_str("\n}\n");
    write_text(&rs_dir.join("deep_blocks.rs"), &deep_src)?;

    // 4. Huge struct + impl file (200 fields + 200 methods).
    let mut huge_src = String::with_capacity(24_000);
    huge_src.push_str("#[derive(Clone, Debug)]\npub struct MegaState {\n");
    for i in 0..200_usize {
        writeln!(&mut huge_src, "    pub field_{i:03}: u64,").unwrap_or(());
    }
    huge_src.push_str(
        "}\n\nimpl MegaState {\n    pub const fn seeded(seed: u64) -> Self {\n        Self {\n",
    );
    for i in 0..200_usize {
        writeln!(&mut huge_src, "            field_{i:03}: seed + {i},").unwrap_or(());
    }
    huge_src.push_str("        }\n    }\n\n");
    for i in 0..200_usize {
        writeln!(
            &mut huge_src,
            "    pub const fn get_{i:03}(&self) -> u64 {{ self.field_{i:03} }}"
        )
        .unwrap_or(());
    }
    huge_src.push_str("}\n");
    write_text(&rs_dir.join("huge_struct_impl.rs"), &huge_src)?;

    Ok(rs_dir)
}

/// Generate pathological TypeScript/JS fixtures for oxlint 96-rule torture.
pub fn generate_typescript_torture(root: &Path) -> Result<PathBuf, String> {
    let ts_dir = root.join("typescript");
    fs::create_dir_all(&ts_dir)
        .map_err(|err| format_io_error("failed to create", &ts_dir, &err))?;

    // 1. 4,300-element numeric array (`files.ts`-style).
    let mut array_src = String::with_capacity(27_000);
    array_src.push_str("export const BYTE_TABLE: readonly number[] = [");
    for i in 0..4_300_usize {
        if i > 0 {
            array_src.push_str(", ");
        }
        write!(&mut array_src, "{i}").unwrap_or(());
    }
    array_src.push_str(
        "];\n\nexport function sumTable(): number {\n  return BYTE_TABLE.reduce((acc, v) => acc + v, 0);\n}\n",
    );
    write_text(&ts_dir.join("array_4300.ts"), &array_src)?;

    // 2. 516-member regex character class (`markedGfmHeadingIdPlugin.ts`-style).
    let mut regex_src = String::with_capacity(3_600);
    regex_src.push_str("export const HEADING_STRIP_RE = /[");
    for i in 0..516_u32 {
        write!(&mut regex_src, "\\u{:04x}", 0x0100 + i).unwrap_or(());
    }
    regex_src.push_str(
        "]+/g;\n\nexport function slugify(raw: string): string {\n  return raw.replace(HEADING_STRIP_RE, '-');\n}\n",
    );
    write_text(&ts_dir.join("regex_516.ts"), &regex_src)?;

    // 3. ~1 MB minified 1-line JS/TS file.
    let minified = build_1mb_line(
        "export const BUNDLE=[",
        |i, buf| {
            write!(
                buf,
                "{{\"id\":{i},\"name\":\"mod_{i:05}\",\"payload\":\"minified_js_bundle_payload_{i:05}_abcdef0123456789\"}}"
            ).unwrap_or(());
        },
        ",",
        "];",
        1_048_576,
    );
    write_text(&ts_dir.join("minified_1mb.js"), &minified)?;

    // 4. Deeply nested ternary + parenthesized expressions (60 levels).
    let mut ternary_src = String::with_capacity(2_400);
    ternary_src.push_str("export function pick(x: number): number {\n  return ");
    for i in (0..60_usize).rev() {
        write!(&mut ternary_src, "((x > {i}) ? (").unwrap_or(());
    }
    ternary_src.push('x');
    for i in 0..60_usize {
        write!(&mut ternary_src, " + 1) : ({i}))").unwrap_or(());
    }
    ternary_src.push_str(";\n}\n");
    write_text(&ts_dir.join("deep_ternary.ts"), &ternary_src)?;

    Ok(ts_dir)
}

/// Generate a synthetic multi-language repo with a 100-file barrel fan-in + Tastemaker pack JSON.
pub fn generate_tastemaker_torture(root: &Path) -> Result<(PathBuf, PathBuf), String> {
    let tm_dir = root.join("tastemaker");
    let tm_root = tm_dir.as_path();
    fs::create_dir_all(tm_root)
        .map_err(|err| format_io_error("failed to create", tm_root, &err))?;
    let leaves_dir = tm_root.join("src/leaves");
    fs::create_dir_all(&leaves_dir)
        .map_err(|err| format_io_error("failed to create", &leaves_dir, &err))?;

    let mut paths_blob = String::with_capacity(4_096);
    let mut path_spans: Vec<(usize, usize)> = Vec::with_capacity(109);
    let mut hub_src = String::with_capacity(16_384);
    hub_src.push_str("// Synthetic 100-leaf barrel fan-in hub.\n");
    let mut leaf_src = String::with_capacity(256);
    let mut err_buf = String::with_capacity(128);

    for i in 0..100_usize {
        let start = paths_blob.len();
        write!(&mut paths_blob, "src/leaves/leaf_{i:03}.ts").unwrap_or(());
        let end = paths_blob.len();
        path_spans.push((start, end));
        let rel = &paths_blob[start..end];

        leaf_src.clear();
        write!(
            &mut leaf_src,
            "// leaf {i}\nexport const VAL_{i:03}: number = {i};\nexport function leafFn_{i:03}(x: number): number {{ return x + VAL_{i:03}; }}\n"
        ).unwrap_or(());
        let leaf_path = tm_root.join(rel);
        if let Err(err) = fs::write(&leaf_path, &leaf_src) {
            write!(
                &mut err_buf,
                "failed to write {}: {err}",
                leaf_path.display()
            )
            .unwrap_or(());
            return Err(err_buf);
        }
        writeln!(
            &mut hub_src,
            "import {{ VAL_{i:03}, leafFn_{i:03} }} from './leaves/leaf_{i:03}';\nexport {{ VAL_{i:03}, leafFn_{i:03} }};"
        ).unwrap_or(());
    }

    let hub_start = paths_blob.len();
    paths_blob.push_str("src/index.ts");
    path_spans.push((hub_start, paths_blob.len()));
    write_text(&tm_dir.join("src/index.ts"), &hub_src)?;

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
        let start = paths_blob.len();
        paths_blob.push_str(rel);
        path_spans.push((start, paths_blob.len()));
        let file_path = tm_root.join(rel);
        if let Err(err) = write_file_io(&file_path, content) {
            write!(
                &mut err_buf,
                "failed to write {}: {err}",
                file_path.display()
            )
            .unwrap_or(());
            return Err(err_buf);
        }
    }

    let placed_rows: Vec<serde_json::Value> = path_spans
        .iter()
        .map(|&(start, end)| {
            json!({
                "path": &paths_blob[start..end],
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

    path_spans.sort_unstable_by_key(|&(start, end)| &paths_blob[start..end]);
    let corpus_files: Vec<&str> = path_spans
        .iter()
        .map(|&(start, end)| &paths_blob[start..end])
        .collect();
    let pack = json!({
        "corpus_files": corpus_files,
        "placed": placed_rows,
        "beside": [],
        "rules": rules,
    });
    let pack_path = root.join("tastemaker_pack.json");
    let rendered = serde_json::to_string(&pack).map_err(|err| {
        let mut msg = String::with_capacity(96);
        write!(
            &mut msg,
            "failed to serialize tastemaker torture pack: {err}"
        )
        .unwrap_or(());
        msg
    })?;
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

#[derive(Copy, Clone)]
struct ShaPrefix {
    bytes: [u8; 16],
    len: u8,
}

impl ShaPrefix {
    fn from_hex(text: &str) -> Self {
        let mut bytes = [0_u8; 16];
        let n = text.len().min(16);
        bytes[..n].copy_from_slice(&text.as_bytes()[..n]);
        Self {
            bytes,
            len: n as u8,
        }
    }

    fn as_str(&self) -> &str {
        std::str::from_utf8(&self.bytes[..usize::from(self.len)]).unwrap_or("")
    }
}

enum TortureFailure {
    MissingFixture(&'static str),
    PassExited {
        name: &'static str,
        pass: u8,
        rc: i32,
        stderr: String,
    },
    UnavailableRss {
        name: &'static str,
        rss_mb: f64,
    },
    RefusedError {
        name: &'static str,
        err: String,
    },
    UnexpectedUnknowns {
        name: &'static str,
        unknowns: usize,
    },
    UnexpectedUnread {
        name: &'static str,
        unread: usize,
    },
    UnexpectedFilesListed {
        name: &'static str,
        actual: usize,
        expected: usize,
    },
    UnexpectedTallyFiles {
        name: &'static str,
        actual: usize,
        expected: usize,
    },
    UnexpectedRefusals {
        name: &'static str,
        refused_files: usize,
        refused: usize,
    },
    UnexpectedRulesLoaded {
        name: &'static str,
        actual: usize,
        expected: usize,
    },
    TooFewRows {
        name: &'static str,
        actual: usize,
        min_rows: usize,
    },
    DeterminismMismatch {
        name: &'static str,
        p1_rows: usize,
        p1_sha: ShaPrefix,
        p1_tally_files: usize,
        p2_rows: usize,
        p2_sha: ShaPrefix,
        p2_tally_files: usize,
    },
    WallOverBudget {
        name: &'static str,
        wall_s: f64,
        budget_s: f64,
    },
    RssOverBudget {
        name: &'static str,
        rss_mb: f64,
        budget_mb: f64,
    },
}

impl fmt::Display for TortureFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingFixture(name) => write!(f, "{name}: missing generated fixture"),
            Self::PassExited {
                name,
                pass,
                rc,
                stderr,
            } => write!(
                f,
                "{name} cold 1w pass {pass} exited {rc}: {}",
                stderr.trim()
            ),
            Self::UnavailableRss { name, rss_mb } => {
                write!(
                    f,
                    "{name}: unavailable peak_rss_mb telemetry ({rss_mb:.1} MB)"
                )
            }
            Self::RefusedError { name, err } => write!(f, "{name}: refused_error={err:?}"),
            Self::UnexpectedUnknowns { name, unknowns } => {
                write!(f, "{name}: unknowns={unknowns} (expected 0)")
            }
            Self::UnexpectedUnread { name, unread } => {
                write!(f, "{name}: unread={unread} (expected 0)")
            }
            Self::UnexpectedFilesListed {
                name,
                actual,
                expected,
            } => write!(f, "{name}: files_listed={actual} (expected {expected})"),
            Self::UnexpectedTallyFiles {
                name,
                actual,
                expected,
            } => write!(f, "{name}: tally_files={actual} (expected {expected})"),
            Self::UnexpectedRefusals {
                name,
                refused_files,
                refused,
            } => write!(
                f,
                "{name}: unexpected refusals tally_refused_files={refused_files} tally_refused={refused} (expected 0)"
            ),
            Self::UnexpectedRulesLoaded {
                name,
                actual,
                expected,
            } => write!(f, "{name}: rules_loaded={actual} (expected {expected})"),
            Self::TooFewRows {
                name,
                actual,
                min_rows,
            } => write!(f, "{name}: rows_emitted={actual} < min_rows={min_rows}"),
            Self::DeterminismMismatch {
                name,
                p1_rows,
                p1_sha,
                p1_tally_files,
                p2_rows,
                p2_sha,
                p2_tally_files,
            } => write!(
                f,
                "{name}: cold-to-cold determinism mismatch: pass1=({p1_rows}, {}, tally_files={p1_tally_files}) vs pass2=({p2_rows}, {}, tally_files={p2_tally_files})",
                p1_sha.as_str(),
                p2_sha.as_str()
            ),
            Self::WallOverBudget {
                name,
                wall_s,
                budget_s,
            } => write!(
                f,
                "{name} cold 1w wall {wall_s:.3}s > budget {budget_s:.3}s"
            ),
            Self::RssOverBudget {
                name,
                rss_mb,
                budget_mb,
            } => write!(
                f,
                "{name} cold 1w RSS {rss_mb:.1} MB > budget {budget_mb:.1} MB"
            ),
        }
    }
}

struct PackRunSummary {
    name: &'static str,
    files: usize,
    rules: usize,
    rows_emitted: usize,
    wall_s: f64,
    wall_budget_s: f64,
    cpu_s: f64,
    process_wall_s: f64,
    process_cpu_s: f64,
    rss_mb: f64,
    rss_budget_mb: f64,
    det_ok: bool,
    effective_workers: usize,
    sha256_all: String,
    sha256_unsorted: String,
    unknowns: usize,
    unread: usize,
    ok: bool,
    refused_files: usize,
    refused: usize,
}

fn build_gate_row(summary: PackRunSummary) -> GateRow {
    let mut parity = String::with_capacity(24);
    write!(&mut parity, "{} rows", summary.rows_emitted).unwrap_or(());
    let det_label = if summary.det_ok {
        let len = summary.sha256_all.len().min(8);
        summary.sha256_all[..len].to_owned()
    } else {
        String::from("FAIL")
    };
    GateRow {
        target: summary.name.to_owned(),
        pass: String::from("torture 1w"),
        files: summary.files,
        rules: summary.rules,
        parity,
        wall_s: summary.wall_s,
        wall_budget_s: summary.wall_budget_s,
        cpu_s: summary.cpu_s,
        process_wall_s: summary.process_wall_s,
        process_cpu_s: summary.process_cpu_s,
        rss_mb: summary.rss_mb,
        rss_budget_mb: summary.rss_budget_mb,
        det: det_label,
        effective_workers: Some(summary.effective_workers),
        sha256_all: Some(summary.sha256_all),
        sha256_unsorted: summary.sha256_unsorted,
        unknowns: Some(summary.unknowns),
        unread: Some(summary.unread),
        ok: summary.ok,
        oracle: None,
        inc_meta: None,
        refused_files: Some(summary.refused_files),
        refused: Some(summary.refused),
    }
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
    let mut summaries: Vec<PackRunSummary> = Vec::with_capacity(TORTURE_PACKS.len());
    let mut raw_failures: Vec<TortureFailure> = Vec::with_capacity(TORTURE_PACKS.len() * 4);
    let mut arg_slots: [String; 10] = [
        String::from("--mode"),
        String::with_capacity(16),
        String::from("--repo-root"),
        String::with_capacity(128),
        String::from("--workers"),
        String::from("1"),
        String::with_capacity(24),
        String::with_capacity(128),
        String::with_capacity(24),
        String::with_capacity(16),
    ];
    let mut label_buf = String::with_capacity(48);

    for cfg in &TORTURE_PACKS {
        let Some(spec) = fixture_specs.get(cfg.name) else {
            raw_failures.push(TortureFailure::MissingFixture(cfg.name));
            continue;
        };
        arg_slots[1].clear();
        arg_slots[1].push_str(cfg.mode);
        arg_slots[3].clear();
        write!(&mut arg_slots[3], "{}", spec.repo_dir.display()).unwrap_or(());

        let argc = match cfg.mode {
            "python" => {
                arg_slots[6].clear();
                arg_slots[6].push_str("--python-pack");
                arg_slots[7].clear();
                write!(&mut arg_slots[7], "{}", py_pack.display()).unwrap_or(());
                arg_slots[8].clear();
                arg_slots[8].push_str("--include-ruf100");
                9
            }
            "rust" => {
                arg_slots[6].clear();
                arg_slots[6].push_str("--rust-pack");
                arg_slots[7].clear();
                write!(&mut arg_slots[7], "{}", rs_pack.display()).unwrap_or(());
                8
            }
            "typescript" => {
                arg_slots[6].clear();
                arg_slots[6].push_str("--typescript-pack");
                arg_slots[7].clear();
                write!(&mut arg_slots[7], "{}", ts_pack.display()).unwrap_or(());
                8
            }
            "tastemaker" => {
                let mut idx = 6;
                if let Some(pack) = &spec.tastemaker_pack {
                    arg_slots[idx].clear();
                    arg_slots[idx].push_str("--tastemaker-pack");
                    idx += 1;
                    arg_slots[idx].clear();
                    write!(&mut arg_slots[idx], "{}", pack.display()).unwrap_or(());
                    idx += 1;
                }
                arg_slots[idx].clear();
                arg_slots[idx].push_str("--subset");
                idx += 1;
                arg_slots[idx].clear();
                arg_slots[idx].push_str("placed");
                idx + 1
            }
            _ => 6,
        };
        let args = &arg_slots[..argc];

        // Pass 1: independent cold 1w run (no cache).
        let r1 = run_child(binary, args)?;
        if r1.rc != 0 {
            raw_failures.push(TortureFailure::PassExited {
                name: cfg.name,
                pass: 1,
                rc: r1.rc,
                stderr: r1.stderr,
            });
            continue;
        }
        label_buf.clear();
        write!(&mut label_buf, "{} cold 1w pass 1", cfg.name).unwrap_or(());
        let p1 = parse_summary(&r1.stdout, &label_buf)?;

        // Pass 2: independent cold 1w run (no cache) to verify true evaluation SHA-256 determinism.
        let r2 = run_child(binary, args)?;
        if r2.rc != 0 {
            raw_failures.push(TortureFailure::PassExited {
                name: cfg.name,
                pass: 2,
                rc: r2.rc,
                stderr: r2.stderr,
            });
            continue;
        }
        label_buf.clear();
        write!(&mut label_buf, "{} cold 1w pass 2", cfg.name).unwrap_or(());
        let p2 = parse_summary(&r2.stdout, &label_buf)?;

        let wall_s = p1.wall_ms.max(p2.wall_ms) / 1000.0;
        let cpu_s = p1.cpu_ms.max(p2.cpu_ms) / 1000.0;
        let rss_mb = p1.peak_rss_mb.max(p2.peak_rss_mb);
        let wall_budget = cfg.max_wall_s * wall_scale;

        let mut pack_ok = true;
        if rss_mb <= 0.0 {
            pack_ok = false;
            raw_failures.push(TortureFailure::UnavailableRss {
                name: cfg.name,
                rss_mb,
            });
        }
        if let Some(err) = p1.refused_error {
            pack_ok = false;
            raw_failures.push(TortureFailure::RefusedError {
                name: cfg.name,
                err,
            });
        }
        if p1.unknowns != 0 {
            pack_ok = false;
            raw_failures.push(TortureFailure::UnexpectedUnknowns {
                name: cfg.name,
                unknowns: p1.unknowns,
            });
        }
        if p1.unread != 0 {
            pack_ok = false;
            raw_failures.push(TortureFailure::UnexpectedUnread {
                name: cfg.name,
                unread: p1.unread,
            });
        }
        if p1.files_listed != cfg.expected_files {
            pack_ok = false;
            raw_failures.push(TortureFailure::UnexpectedFilesListed {
                name: cfg.name,
                actual: p1.files_listed,
                expected: cfg.expected_files,
            });
        }
        if p1.tally_files != cfg.expected_files {
            pack_ok = false;
            raw_failures.push(TortureFailure::UnexpectedTallyFiles {
                name: cfg.name,
                actual: p1.tally_files,
                expected: cfg.expected_files,
            });
        }
        if p1.tally_refused_files != 0 || p1.tally_refused != 0 {
            pack_ok = false;
            raw_failures.push(TortureFailure::UnexpectedRefusals {
                name: cfg.name,
                refused_files: p1.tally_refused_files,
                refused: p1.tally_refused,
            });
        }
        if p1.rules_loaded != cfg.expected_rules {
            pack_ok = false;
            raw_failures.push(TortureFailure::UnexpectedRulesLoaded {
                name: cfg.name,
                actual: p1.rules_loaded,
                expected: cfg.expected_rules,
            });
        }
        if p1.rows_emitted < cfg.min_rows {
            pack_ok = false;
            raw_failures.push(TortureFailure::TooFewRows {
                name: cfg.name,
                actual: p1.rows_emitted,
                min_rows: cfg.min_rows,
            });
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
            raw_failures.push(TortureFailure::DeterminismMismatch {
                name: cfg.name,
                p1_rows: p1.rows_emitted,
                p1_sha: ShaPrefix::from_hex(&p1.sha256_all),
                p1_tally_files: p1.tally_files,
                p2_rows: p2.rows_emitted,
                p2_sha: ShaPrefix::from_hex(&p2.sha256_all),
                p2_tally_files: p2.tally_files,
            });
        }
        if wall_s > wall_budget {
            pack_ok = false;
            raw_failures.push(TortureFailure::WallOverBudget {
                name: cfg.name,
                wall_s,
                budget_s: wall_budget,
            });
        }
        if rss_mb > cfg.max_rss_mb {
            pack_ok = false;
            raw_failures.push(TortureFailure::RssOverBudget {
                name: cfg.name,
                rss_mb,
                budget_mb: cfg.max_rss_mb,
            });
        }

        summaries.push(PackRunSummary {
            name: cfg.name,
            files: p1.files_listed,
            rules: p1.rules_loaded,
            rows_emitted: p1.rows_emitted,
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
            det_ok,
            effective_workers: p1.effective_workers,
            sha256_all: p1.sha256_all,
            sha256_unsorted: p1.sha256_unsorted,
            unknowns: p1.unknowns,
            unread: p1.unread,
            ok: pack_ok,
            refused_files: p1.tally_refused_files,
            refused: p1.tally_refused,
        });
    }

    let rows: Vec<GateRow> = summaries.into_iter().map(build_gate_row).collect();
    let failures: Vec<String> = raw_failures.iter().map(ToString::to_string).collect();
    Ok((rows, failures, gen_ms))
}
