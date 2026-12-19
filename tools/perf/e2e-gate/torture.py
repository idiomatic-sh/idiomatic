"""Self-contained synthetic pathological torture pack generator and gate runner.

Generates deterministic pathological source files across Python, Rust, TypeScript,
and a multi-language Tastemaker barrel fan-in project inside a temporary directory
in <50 ms (zero external git clones or evidence checkouts required), then executes
the release `e2e-shootout` binary against all four packs and enforces strict
Peak RSS, wall-time, health, and SHA-256 determinism ceilings.
"""
from __future__ import annotations

import json
from pathlib import Path
import time


# Tight ceilings per torture pack (1-worker cold pass, release `--features jemalloc`).
# Anchored to measured floors with ~25% headroom so any quadratic AST/operator blowup
# or multi-GB RSS regression fails immediately.
TORTURE_PACKS: tuple[dict, ...] = (
    {
        "name": "torture-python",
        "mode": "python",
        "expected_files": 5,
        "expected_rules": 418,
        "min_rows": 3,
        "max_wall_s": 2.50,
        "max_rss_mb": 480.0,
    },
    {
        "name": "torture-rust",
        "mode": "rust",
        "expected_files": 4,
        "expected_rules": 70,
        "min_rows": 1,
        "max_wall_s": 1.00,
        "max_rss_mb": 80.0,
    },
    {
        "name": "torture-typescript",
        "mode": "typescript",
        "expected_files": 4,
        "expected_rules": 96,
        "min_rows": 1,
        "max_wall_s": 2.50,
        "max_rss_mb": 200.0,
    },
    {
        "name": "torture-tastemaker",
        "mode": "tastemaker",
        "expected_files": 109,
        "expected_rules": 5,
        "min_rows": 410,
        "max_wall_s": 1.00,
        "max_rss_mb": 60.0,
    },
)


def _write_text(path: Path, text: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8")


def _build_1mb_line(prefix: str, item_template: str, sep: str, suffix: str, target_bytes: int = 1_048_576) -> str:
    """Build a deterministic single-line valid module of at least `target_bytes` bytes."""
    sample = item_template.format(9999)
    step = len(sample) + len(sep)
    count = max(1, (target_bytes - len(prefix) - len(suffix) + step - 1) // step)
    body = sep.join(item_template.format(i) for i in range(count))
    return f"{prefix}{body}{suffix}\n"


def generate_python_torture(root: Path) -> Path:
    """Generate pathological Python fixtures for Ruff 418-rule torture."""
    py_dir = root / "python"
    py_dir.mkdir(parents=True, exist_ok=True)

    # 1. 4,000-element literal list.
    elems = ", ".join(str(i) for i in range(4_000))
    _write_text(
        py_dir / "list_4000.py",
        f'"""4,000-element literal list."""\n\nITEMS: list[int] = [{elems}]\n\n\ndef total() -> int:\n    return sum(ITEMS)\n',
    )

    # 2. 500-char regex literal.
    alts = "|".join(f"tok_{i:03d}" for i in range(64))
    assert len(alts) >= 500, f"expected >=500-char regex, got {len(alts)}"
    _write_text(
        py_dir / "regex_500.py",
        f'"""500+ char regex."""\nimport re\n\nPATTERN = re.compile(r"(?:{alts})[0-9a-z_]+")\n\n\ndef match_token(value: str) -> bool:\n    return PATTERN.search(value) is not None\n',
    )

    # 3. Deeply nested expressions (80 levels).
    depth = 80
    nested = "(" * depth + "x + 1" + " + 1)" * depth
    _write_text(
        py_dir / "deep_expr_80.py",
        f'"""80-level deeply nested expression."""\n\n\ndef compute(x: int) -> int:\n    return {nested}\n',
    )

    # 4. 200-branch if/elif chain.
    branches = ["def dispatch(code: int) -> int:", "    if code == 0:", "        return 100"]
    for i in range(1, 200):
        branches.append(f"    elif code == {i}:")
        branches.append(f"        return {100 + i}")
    branches.extend(["    else:", "        return -1", ""])
    _write_text(py_dir / "elif_200.py", '"""200-branch if/elif chain."""\n\n\n' + "\n".join(branches))

    # 5. ~1 MB minified 1-line module (realistic minified table/records on a single line).
    minified = _build_1mb_line(
        "RECORDS=[",
        '{{"id":{0},"name":"rec_{0:05d}","payload":"minified_python_entry_payload_{0:05d}_abcdef0123456789"}}',
        ",",
        "]",
    )
    _write_text(py_dir / "minified_1mb.py", minified)

    return py_dir


def generate_rust_torture(root: Path) -> Path:
    """Generate pathological Rust fixtures for Clippy 70-rule torture."""
    rs_dir = root / "rust"
    rs_dir.mkdir(parents=True, exist_ok=True)

    # 1. 4,000-element array literal.
    elems = ", ".join(str(i) for i in range(4_000))
    _write_text(
        rs_dir / "array_4000.rs",
        f"pub const TABLE: [u32; 4000] = [{elems}];\n\npub fn checksum() -> u32 {{\n    TABLE.iter().copied().sum()\n}}\n",
    )

    # 2. Wide 200-arm match (plus one intentional `if_same_then_else` so Clippy emits >=1 finding).
    arms = "\n".join(f"        {i} => {i * 3 + 1}," for i in range(200))
    _write_text(
        rs_dir / "match_200.rs",
        (
            f"pub fn classify(code: u32) -> u32 {{\n    let fallback = if code == 999 {{ 1 }} else {{ 1 }};\n"
            f"    match code {{\n{arms}\n        _ => fallback,\n    }}\n}}\n"
        ),
    )

    # 3. Deeply nested blocks (64 levels).
    depth = 64
    open_blocks = "".join(f"{{ let v_{i}: u32 = {i}; " for i in range(depth))
    close_blocks = "".join(f"v_{i} + " for i in range(depth - 1, -1, -1)) + "0" + " }" * depth
    _write_text(
        rs_dir / "deep_blocks.rs",
        f"pub fn nested() -> u32 {{\n    {open_blocks}{close_blocks}\n}}\n",
    )

    # 4. Huge struct + impl file (200 fields + 200 methods).
    fields = "\n".join(f"    pub field_{i:03d}: u64," for i in range(200))
    inits = "\n".join(f"            field_{i:03d}: seed + {i}," for i in range(200))
    methods = "\n".join(
        f"    pub const fn get_{i:03d}(&self) -> u64 {{ self.field_{i:03d} }}" for i in range(200)
    )
    _write_text(
        rs_dir / "huge_struct_impl.rs",
        (
            f"#[derive(Clone, Debug)]\npub struct MegaState {{\n{fields}\n}}\n\n"
            f"impl MegaState {{\n    pub const fn seeded(seed: u64) -> Self {{\n        Self {{\n{inits}\n        }}\n    }}\n\n"
            f"{methods}\n}}\n"
        ),
    )

    return rs_dir


def generate_typescript_torture(root: Path) -> Path:
    """Generate pathological TypeScript/JS fixtures for oxlint 96-rule torture."""
    ts_dir = root / "typescript"
    ts_dir.mkdir(parents=True, exist_ok=True)

    # 1. 4,300-element numeric array (`files.ts`-style!).
    elems = ", ".join(str(i) for i in range(4_300))
    _write_text(
        ts_dir / "array_4300.ts",
        f"export const BYTE_TABLE: readonly number[] = [{elems}];\n\nexport function sumTable(): number {{\n  return BYTE_TABLE.reduce((acc, v) => acc + v, 0);\n}}\n",
    )

    # 2. 516-member regex character class (`markedGfmHeadingIdPlugin.ts`-style!).
    # Build 516 distinct literal BMP code-point escapes inside a single [...] class.
    members = "".join(f"\\u{0x0100 + i:04x}" for i in range(516))
    _write_text(
        ts_dir / "regex_516.ts",
        f"export const HEADING_STRIP_RE = /[{members}]+/g;\n\nexport function slugify(raw: string): string {{\n  return raw.replace(HEADING_STRIP_RE, '-');\n}}\n",
    )

    # 3. ~1 MB minified 1-line JS/TS file (realistic minified bundle records on a single line).
    minified = _build_1mb_line(
        "export const BUNDLE=[",
        '{{"id":{0},"name":"mod_{0:05d}","payload":"minified_js_bundle_payload_{0:05d}_abcdef0123456789"}}',
        ",",
        "];",
    )
    _write_text(ts_dir / "minified_1mb.js", minified)

    # 4. Deeply nested ternary + parenthesized expressions (60 levels).
    depth = 60
    expr = "x"
    for i in range(depth):
        expr = f"((x > {i}) ? ({expr} + 1) : ({i}))"
    _write_text(
        ts_dir / "deep_ternary.ts",
        f"export function pick(x: number): number {{\n  return {expr};\n}}\n",
    )

    return ts_dir


def generate_tastemaker_torture(root: Path) -> tuple[Path, Path]:
    """Generate a synthetic multi-language repo with a 100-file barrel fan-in + Tastemaker pack JSON."""
    tm_dir = root / "tastemaker"
    tm_dir.mkdir(parents=True, exist_ok=True)

    corpus_files: list[str] = []
    placed_rows: list[dict[str, str]] = []

    # 100 tiny leaf TypeScript files re-exported through 1 barrel hub (`src/index.ts`).
    hub_lines: list[str] = ["// Synthetic 100-leaf barrel fan-in hub."]
    for i in range(100):
        rel = f"src/leaves/leaf_{i:03d}.ts"
        corpus_files.append(rel)
        _write_text(
            tm_dir / rel,
            f"// leaf {i}\nexport const VAL_{i:03d}: number = {i};\nexport function leafFn_{i:03d}(x: number): number {{ return x + VAL_{i:03d}; }}\n",
        )
        hub_lines.append(
            f"import {{ VAL_{i:03d}, leafFn_{i:03d} }} from './leaves/leaf_{i:03d}';\n"
            f"export {{ VAL_{i:03d}, leafFn_{i:03d} }};"
        )

    hub_rel = "src/index.ts"
    corpus_files.append(hub_rel)
    _write_text(tm_dir / hub_rel, "\n".join(hub_lines) + "\n")

    # Multi-language companion files so all 9 language adapters participate in one Tastemaker repo.
    extra_files: list[tuple[str, str]] = [
        ("src/rs/lib.rs", "// Rust entry\npub fn rust_entry(x: u32) -> u32 { x + 1 }\n"),
        ("src/py/app.py", "# Python entry\ndef py_entry(x: int) -> int:\n    return x + 1\n"),
        ("src/go/main.go", "package main\n// Go entry\nfunc goEntry(x int) int { return x + 1 }\n"),
        ("config/app.toml", '[service]\nname = "torture"\nworkers = 1\n'),
        ("config/data.json", '{"service": "torture", "fanIn": 100}\n'),
        ("web/index.html", "<!doctype html><html><body><h1>Torture</h1></body></html>\n"),
        ("web/style.css", "/* style */\nbody { color: #111; }\n"),
        ("README.md", "# Torture Multi-Lang Fixture\n\nSynthetic 100-file barrel fan-in.\n"),
    ]
    for rel, content in extra_files:
        corpus_files.append(rel)
        _write_text(tm_dir / rel, content)

    for rel in corpus_files:
        placed_rows.append(
            {
                "path": rel,
                "entry": "torture-entry",
                "package": "torture.pkg",
                "template": "torture-template",
                "version": "0.1.0",
                "spec": "torture.pkg/barrel",
            }
        )

    rules: list[dict] = [
        {
            "id": "torture/barrel-fanin-reexports",
            "category": "rule",
            "query": (
                'let imp = select file, span, binding, target from "static-import" where file = "src/index.ts";\n'
                'let defs = select name, file as def_file from "defines";\n'
                "let joined = select l.file as file, l.span as span, l.binding as binding, r.def_file as def_file "
                "from imp as l join defs as r on l.binding = r.name;\n"
                'emit joined subject "file" key("span", "binding");\n'
            ),
            "parameters": {},
            "include": ["**"],
            "exclude": [],
        },
        {
            "id": "torture/barrel-hub-fanin-limit",
            "category": "rule",
            "query": (
                'let imp = select file, binding from "static-import";\n'
                'let counts = group-count(from=imp, keys=["file"], count="fanin", distinct="binding");\n'
                "let hubs = select file, fanin from counts where fanin > 50;\n"
                'emit hubs subject "file" key("file");\n'
            ),
            "parameters": {},
            "include": ["**"],
            "exclude": [],
        },
        {
            "id": "torture/placed-functions",
            "category": "rule",
            "query": (
                'let fns = select file, span, name from "defines" where kind = "function";\n'
                'let placed = select path, spec from "tastemaker.placed";\n'
                "let tracked = select l.file as file, l.span as span, l.name as name, r.spec as spec "
                "from fns as l join placed as r on l.file = r.path;\n"
                'emit tracked subject "file" key("span", "name");\n'
            ),
            "parameters": {},
            "include": ["**"],
            "exclude": [],
        },
        {
            "id": "torture/line-budget",
            "category": "rule",
            "query": (
                'let long = select path, lines from "filesystem.line-count" where lines > 80;\n'
                'emit long subject "path" key("path");\n'
            ),
            "parameters": {},
            "include": ["**"],
            "exclude": [],
        },
        {
            "id": "torture/multi-lang-comments",
            "category": "rule",
            "query": (
                'let comments = select file, span from "comment";\n'
                'emit comments subject "file" key("span");\n'
            ),
            "parameters": {},
            "include": ["**"],
            "exclude": [],
        },
    ]

    pack = {
        "corpus_files": sorted(corpus_files),
        "placed": placed_rows,
        "beside": [],
        "rules": rules,
    }
    pack_path = root / "tastemaker_pack.json"
    _write_text(pack_path, json.dumps(pack))
    return tm_dir, pack_path


def generate_all_torture_fixtures(work_dir: Path) -> tuple[dict[str, dict], float]:
    """Generate all four synthetic torture packs in `work_dir` and return (specs, gen_ms)."""
    t0 = time.monotonic()
    py_dir = generate_python_torture(work_dir)
    rs_dir = generate_rust_torture(work_dir)
    ts_dir = generate_typescript_torture(work_dir)
    tm_dir, tm_pack = generate_tastemaker_torture(work_dir)
    gen_ms = (time.monotonic() - t0) * 1000.0
    specs = {
        "torture-python": {"repo_dir": py_dir},
        "torture-rust": {"repo_dir": rs_dir},
        "torture-typescript": {"repo_dir": ts_dir},
        "torture-tastemaker": {"repo_dir": tm_dir, "tastemaker_pack": tm_pack},
    }
    return specs, gen_ms


def run_torture_gate(
    *,
    binary: Path,
    py_pack: Path,
    rs_pack: Path,
    ts_pack: Path,
    work_dir: Path,
    run_child_wait4,
    parse_summary,
) -> tuple[list[dict], list[str], float]:
    """Run all 4 synthetic pathological torture packs (two independent cold 1w runs for true SHA-256 determinism)."""
    fixture_specs, gen_ms = generate_all_torture_fixtures(work_dir / "torture-fixtures")
    rows: list[dict] = []
    failures: list[str] = []

    for cfg in TORTURE_PACKS:
        name = cfg["name"]
        mode = cfg["mode"]
        spec = fixture_specs[name]
        cmd = [
            str(binary),
            "--mode",
            mode,
            "--repo-root",
            str(spec["repo_dir"]),
            "--workers",
            "1",
        ]
        if mode == "python":
            cmd += ["--python-pack", str(py_pack), "--include-ruf100"]
        elif mode == "rust":
            cmd += ["--rust-pack", str(rs_pack)]
        elif mode == "typescript":
            cmd += ["--typescript-pack", str(ts_pack)]
        elif mode == "tastemaker":
            cmd += ["--tastemaker-pack", str(spec["tastemaker_pack"]), "--subset", "placed"]

        # Pass 1: independent cold 1w run (no cache).
        r1 = run_child_wait4(cmd)
        if r1["rc"] != 0:
            failures.append(f"{name} cold 1w pass 1 exited {r1['rc']}: {r1['stderr'].strip()}")
            continue
        p1 = parse_summary(r1["stdout"], f"{name} cold 1w pass 1")

        # Pass 2: independent cold 1w run (no cache) to verify true evaluation SHA-256 determinism.
        r2 = run_child_wait4(cmd)
        if r2["rc"] != 0:
            failures.append(f"{name} cold 1w pass 2 exited {r2['rc']}: {r2['stderr'].strip()}")
            continue
        p2 = parse_summary(r2["stdout"], f"{name} cold 1w pass 2")

        wall_s = max(p1["wall_ms"], p2["wall_ms"]) / 1000.0
        cpu_s = max(p1["cpu_ms"], p2["cpu_ms"]) / 1000.0
        rss_mb = max(r1["peak_rss_mb"], r2["peak_rss_mb"])
        wall_budget = float(cfg["max_wall_s"])
        rss_budget = float(cfg["max_rss_mb"])

        pack_ok = True
        if p1.get("refused_error") is not None:
            pack_ok = False
            failures.append(f"{name}: refused_error={p1['refused_error']!r}")
        if p1.get("unknowns", 0) != 0:
            pack_ok = False
            failures.append(f"{name}: unknowns={p1['unknowns']} (expected 0)")
        if p1.get("unread", 0) != 0:
            pack_ok = False
            failures.append(f"{name}: unread={p1['unread']} (expected 0)")
        if p1.get("files_listed") != cfg["expected_files"]:
            pack_ok = False
            failures.append(
                f"{name}: files_listed={p1.get('files_listed')} (expected {cfg['expected_files']})"
            )
        if p1.get("tally_files", 0) != cfg["expected_files"]:
            pack_ok = False
            failures.append(
                f"{name}: tally_files={p1.get('tally_files')} (expected {cfg['expected_files']})"
            )
        if p1.get("tally_refused_files", 0) != 0 or p1.get("tally_refused", 0) != 0:
            pack_ok = False
            failures.append(
                f"{name}: unexpected refusals tally_refused_files={p1.get('tally_refused_files')} "
                f"tally_refused={p1.get('tally_refused')} (expected 0)"
            )
        if p1.get("rules_loaded") != cfg["expected_rules"]:
            pack_ok = False
            failures.append(
                f"{name}: rules_loaded={p1.get('rules_loaded')} (expected {cfg['expected_rules']})"
            )
        min_rows = int(cfg["min_rows"])
        if p1.get("rows_emitted", 0) < min_rows:
            pack_ok = False
            failures.append(
                f"{name}: rows_emitted={p1.get('rows_emitted')} < min_rows={min_rows}"
            )

        det_ok = (
            p1["rows_emitted"] == p2["rows_emitted"]
            and p1["sha256_all"] == p2["sha256_all"]
            and p1.get("unknowns", 0) == p2.get("unknowns", 0)
            and p1.get("unread", 0) == p2.get("unread", 0)
            and p2.get("refused_error") is None
            and p2.get("tally_files", 0) == cfg["expected_files"]
            and p2.get("tally_refused_files", 0) == 0
            and p2.get("tally_refused", 0) == 0
        )
        if not det_ok:
            pack_ok = False
            failures.append(
                f"{name}: cold-to-cold determinism mismatch: "
                f"pass1=({p1['rows_emitted']}, {p1['sha256_all'][:16]}, tally_files={p1.get('tally_files')}) vs "
                f"pass2=({p2['rows_emitted']}, {p2['sha256_all'][:16]}, tally_files={p2.get('tally_files')})"
            )
        if wall_s > wall_budget:
            pack_ok = False
            failures.append(f"{name} cold 1w wall {wall_s:.3f}s > budget {wall_budget:.3f}s")
        if rss_mb > rss_budget:
            pack_ok = False
            failures.append(f"{name} cold 1w RSS {rss_mb:.1f} MB > budget {rss_budget:.1f} MB")

        rows.append(
            {
                "target": name,
                "pass": "torture 1w",
                "files": p1["files_listed"],
                "rules": p1["rules_loaded"],
                "parity": f"{p1['rows_emitted']} rows",
                "wall_s": wall_s,
                "wall_budget_s": wall_budget,
                "cpu_s": cpu_s,
                "process_wall_s": max(r1["proc_wall_s"], r2["proc_wall_s"]),
                "process_cpu_s": max(r1["proc_cpu_s"], r2["proc_cpu_s"]),
                "rss_mb": rss_mb,
                "rss_budget_mb": rss_budget,
                "det": p1["sha256_all"][:8] if det_ok else "FAIL",
                "refused_files": p1.get("tally_refused_files", 0),
                "refused": p1.get("tally_refused", 0),
                "ok": pack_ok,
            }
        )

    return rows, failures, gen_ms
