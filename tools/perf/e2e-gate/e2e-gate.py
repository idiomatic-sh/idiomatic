#!/usr/bin/env python3
"""Automated E2E parity, determinism, wall-time, and Peak RSS gate for Ryo.

Default (`--fast`) mode runs `fastapi` (Python, 418 Ruff rules), `ripgrep`
(Rust, 70 Clippy rules), `vite` (TypeScript, 96 oxlint rules), and
`tastemaker-on-ryo` (9-language relational, 366 rules) on 10 workers (cold +
warm cache). Pass `--full` to run the symmetric giant multi-language matrix
(`django`, `dagster`, `ruff`, `polars`, `vscode`, `typescript`,
`tastemaker-on-ryo`) with both 1-worker and 10-worker determinism checks.
Pass `--torture` to run self-contained synthetic pathological packs across
Python, Rust, TypeScript, and multi-language Tastemaker barrel fan-in (zero
external git clones required).
Pass `--incremental` to run a fresh-process 1-file edit incremental pass
(non-mutating in-memory `beside` overlay against the primed `--cache-dir` +
`.ryopack` cache) across the 5 giant corpora (`polars`, `typescript`,
`dagster`, `vscode`, `tastemaker-on-ryo`) or the selected `--target`s.
Pass `--bmf` to emit Asymptote Bencher Metric Format JSON to stdout.
"""
from __future__ import annotations

import argparse
from collections import Counter
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import time
import tomllib

GATE_DIR = Path(__file__).resolve().parent
REPO_ROOT = GATE_DIR.parents[2]
RUNNER_MANIFEST = GATE_DIR / "runner" / "Cargo.toml"
DEFAULT_BUDGETS = GATE_DIR / "budgets.toml"
DEFAULT_INCREMENTAL_TARGETS: tuple[str, ...] = (
    "polars",
    "typescript",
    "dagster",
    "vscode",
    "tastemaker-on-ryo",
)
COMMENT_SAFE_EXTS: frozenset[str] = frozenset(
    {".py", ".pyi", ".rs", ".ts", ".tsx", ".mts", ".cts", ".js", ".jsx", ".mjs", ".cjs", ".go"}
)


def build_runner() -> Path:
    runner_lock = RUNNER_MANIFEST.parent / "Cargo.lock"
    ryo_lock = REPO_ROOT / "projects" / "ryo" / "Cargo.lock"
    if not runner_lock.is_file() and ryo_lock.is_file():
        shutil.copy2(ryo_lock, runner_lock)
    cmd = [
        "cargo",
        "build",
        "--manifest-path",
        str(RUNNER_MANIFEST),
        "--release",
        "--features",
        "jemalloc",
        "--bin",
        "e2e-shootout",
    ]
    subprocess.run(cmd, cwd=REPO_ROOT, check=True)
    target_dir = Path(os.environ["CARGO_TARGET_DIR"]).expanduser().resolve() if os.environ.get("CARGO_TARGET_DIR") else RUNNER_MANIFEST.parent / "target"
    return target_dir / "release" / "e2e-shootout"


def discover_binary(cli_value: str | None) -> Path:
    if cli_value:
        return Path(cli_value).expanduser().resolve()
    env_value = os.environ.get("RYO_E2E_BINARY")
    if env_value:
        return Path(env_value).expanduser().resolve()
    candidates: list[Path] = []
    if os.environ.get("CARGO_TARGET_DIR"):
        candidates.append(Path(os.environ["CARGO_TARGET_DIR"]).expanduser().resolve() / "release" / "e2e-shootout")
    candidates.extend([
        RUNNER_MANIFEST.parent / "target" / "release" / "e2e-shootout",
        REPO_ROOT.parent / "target-shootout-v2" / "release" / "e2e-shootout",
        REPO_ROOT.parent / "target-sdk" / "release" / "e2e-shootout",
        REPO_ROOT / "target" / "release" / "e2e-shootout",
    ])
    for candidate in candidates:
        if candidate.is_file():
            return candidate
    raise FileNotFoundError(
        "e2e-shootout binary not found; pass --build, pass --binary <path>, or set RYO_E2E_BINARY"
    )


def discover_evidence_root(cli_value: str | None) -> Path:
    if cli_value:
        return Path(cli_value).expanduser().resolve()
    env_value = os.environ.get("RYO_EVIDENCE_ROOT")
    if env_value:
        return Path(env_value).expanduser().resolve()
    for base in (REPO_ROOT.parent, REPO_ROOT.parents[1]):
        candidate = base / "ryo-poc-evidence" / "next" / "build"
        if candidate.is_dir():
            return candidate
    raise FileNotFoundError(
        "evidence corpus root not found; pass --evidence-root <path> or set RYO_EVIDENCE_ROOT"
    )


def discover_targets_cache(cli_value: str | None) -> Path:
    if cli_value:
        return Path(cli_value).expanduser().resolve()
    env_value = os.environ.get("RYO_TARGETS_CACHE")
    if env_value:
        return Path(env_value).expanduser().resolve()
    return Path.home() / ".cache" / "idiomatic" / "targets"


def run_child_wait4(cmd: list[str]) -> dict:
    """Run a child process and measure exact per-child Peak RSS via os.wait4."""
    with tempfile.TemporaryFile() as out_f, tempfile.TemporaryFile() as err_f:
        t0 = time.monotonic()
        proc = subprocess.Popen(cmd, stdout=out_f, stderr=err_f)
        _, status, usage = os.wait4(proc.pid, 0)
        wall_s = time.monotonic() - t0
        rc = os.waitstatus_to_exitcode(status)
        out_f.seek(0)
        err_f.seek(0)
        stdout = out_f.read().decode("utf-8", errors="replace")
        stderr = err_f.read().decode("utf-8", errors="replace")
        # On Linux ru_maxrss is in KiB; convert to MB (1 MB = 1024 KiB).
        peak_rss_mb = usage.ru_maxrss / 1024.0
        if sys.platform == "darwin":
            peak_rss_mb = usage.ru_maxrss / (1024.0 * 1024.0)
        return {
            "rc": rc,
            "proc_wall_s": wall_s,
            "proc_cpu_s": usage.ru_utime + usage.ru_stime,
            "peak_rss_mb": peak_rss_mb,
            "stdout": stdout,
            "stderr": stderr,
        }


def parse_summary(stdout: str, label: str) -> dict:
    for line in stdout.splitlines():
        stripped = line.strip()
        if stripped.startswith("{"):
            return json.loads(stripped)
    raise RuntimeError(f"{label}: no JSON summary emitted on stdout")


def compare_oracle(
    actual_path: Path, oracle_path: Path, *, dedup: bool = False
) -> dict:
    actual = [
        line for line in actual_path.read_text().splitlines() if line.strip()
    ]
    oracle = [
        line for line in oracle_path.read_text().splitlines() if line.strip()
    ]
    if dedup:
        actual = sorted(set(actual))
        oracle = sorted(set(oracle))
    c_ora, c_act = Counter(oracle), Counter(actual)
    return {
        "oracle_count": len(oracle),
        "actual_count": len(actual),
        "exact_match": c_ora == c_act,
        "missing": (c_ora - c_act).total(),
        "extra": (c_act - c_ora).total(),
        "missing_top": Counter(
            json.loads(x)["rule"] for x in (c_ora - c_act).elements()
        ).most_common(5),
        "extra_top": Counter(
            json.loads(x)["rule"] for x in (c_act - c_ora).elements()
        ).most_common(5),
    }


def snapshot_ryopacks(cache_dir: Path) -> dict[str, tuple[int, int]]:
    """Snapshot `.ryopack` files (size, mtime_ns) inside `<cache_dir>/packs`."""
    packs_dir = cache_dir / "packs"
    if not packs_dir.is_dir():
        return {}
    snap: dict[str, tuple[int, int]] = {}
    for pack_file in sorted(packs_dir.glob("*.ryopack")):
        st = pack_file.stat()
        snap[pack_file.name] = (st.st_size, st.st_mtime_ns)
    return snap


def pick_incremental_file(cold_jsonl: Path, repo_root: Path) -> str | None:
    """Pick a deterministic real UTF-8 source file with >=1 cold finding for non-vacuous parity.

    Prefers normal-sized files ending in a newline whose finding spans stay strictly before EOF,
    so appending a trailing comment cannot shift any span or change trailing-newline diagnostics.
    """
    if not cold_jsonl.is_file():
        return None
    max_end_by_file: dict[str, int] = {}
    for line in cold_jsonl.read_text(encoding="utf-8").splitlines():
        stripped = line.strip()
        if not stripped:
            continue
        rec = json.loads(stripped)
        rel = rec.get("file")
        if isinstance(rel, str) and Path(rel).suffix in COMMENT_SAFE_EXTS:
            end_pos = int(rec.get("end", 0))
            prev = max_end_by_file.get(rel, 0)
            if end_pos > prev:
                max_end_by_file[rel] = end_pos
    tier2: str | None = None
    tier3: str | None = None
    for rel in sorted(max_end_by_file):
        full = repo_root / rel
        if not full.is_file():
            continue
        try:
            text = full.read_text(encoding="utf-8")
        except (OSError, UnicodeDecodeError):
            continue
        size = full.stat().st_size
        eof_safe = text.endswith("\n") and max_end_by_file[rel] < size
        if eof_safe and 1 <= size <= 16_384:
            return rel
        if eof_safe and tier2 is None:
            tier2 = rel
        if tier3 is None:
            tier3 = rel
    return tier2 or tier3


def compare_finding_lines(
    actual_lines: list[str], expected_lines: list[str], *, dedup: bool = False
) -> dict:
    if dedup:
        actual_lines = sorted(set(actual_lines))
        expected_lines = sorted(set(expected_lines))
    c_exp, c_act = Counter(expected_lines), Counter(actual_lines)
    return {
        "expected_count": len(expected_lines),
        "actual_count": len(actual_lines),
        "exact_match": c_exp == c_act,
        "missing": (c_exp - c_act).total(),
        "extra": (c_act - c_exp).total(),
    }


def resolve_repo_path(cfg: dict, evidence_root: Path, targets_cache: Path) -> Path:
    if "repo_rel" in cfg:
        return evidence_root / cfg["repo_rel"]
    return targets_cache / cfg["cache_repo_rel"]


def build_base_args(
    binary: Path,
    cfg: dict,
    evidence_root: Path,
    targets_cache: Path,
    py_pack: Path,
    rs_pack: Path,
    ts_pack: Path,
    work_dir: Path,
) -> tuple[list[str], Path | None]:
    repo_path = resolve_repo_path(cfg, evidence_root, targets_cache)
    if not repo_path.is_dir():
        raise FileNotFoundError(f"target repo missing: {repo_path}")

    args = [str(binary), "--mode", cfg["mode"], "--repo-root", str(repo_path)]
    if "subdir" in cfg:
        args += ["--subdir", str(cfg["subdir"])]
    if "files_rel" in cfg:
        files_path = evidence_root / cfg["files_rel"]
        if not files_path.is_file():
            raise FileNotFoundError(f"files list missing: {files_path}")
        args += ["--files-list", str(files_path)]
    if "request_rel" in cfg:
        req_path = evidence_root / cfg["request_rel"]
        if not req_path.is_file():
            raise FileNotFoundError(f"request json missing: {req_path}")
        if cfg["mode"] == "python":
            # The archived corpus request selects the historical default profile.
            # Keep the corpus parser, files and project settings. Use the current
            # pack for queries, modules, applicability and observation producers.
            request = json.loads(req_path.read_bytes())
            for field in ("selected_rules", "query_modules", "rule_observations"):
                request.pop(field, None)
            with (py_pack / "benchmark.toml").open("rb") as manifest:
                request["rule_applicability"] = tomllib.load(manifest)["rule-applicability"]
            req_path = work_dir / req_path.name
            req_path.write_text(json.dumps(request), encoding="utf-8")
        args += ["--request-json", str(req_path)]
    if cfg.get("use_python_pack"):
        args += ["--python-pack", str(py_pack), "--include-ruf100"]
    if cfg.get("use_rust_pack"):
        args += ["--rust-pack", str(rs_pack)]
    if cfg.get("use_typescript_pack"):
        args += ["--typescript-pack", str(ts_pack)]
    if "tastemaker_pack_rel" in cfg:
        tm_pack = evidence_root / cfg["tastemaker_pack_rel"]
        if not tm_pack.is_file():
            raise FileNotFoundError(f"tastemaker pack missing: {tm_pack}")
        args += ["--tastemaker-pack", str(tm_pack)]
    if "subset" in cfg:
        args += ["--subset", str(cfg["subset"])]

    oracle_path: Path | None = None
    if "oracle_rel" in cfg:
        oracle_path = evidence_root / cfg["oracle_rel"]
        if not oracle_path.is_file():
            raise FileNotFoundError(f"oracle missing: {oracle_path}")
    return args, oracle_path


def evaluate_target(
    name: str,
    cfg: dict,
    *,
    binary: Path,
    evidence_root: Path,
    targets_cache: Path,
    py_pack: Path,
    rs_pack: Path,
    ts_pack: Path,
    workers: int,
    include_1w: bool,
    include_incremental: bool,
    incremental_scope: str,
    work_dir: Path,
) -> tuple[list[dict], list[str]]:
    base_args, oracle_path = build_base_args(
        binary, cfg, evidence_root, targets_cache, py_pack, rs_pack, ts_pack, work_dir
    )
    repo_path = resolve_repo_path(cfg, evidence_root, targets_cache)
    failures: list[str] = []
    rows: list[dict] = []

    dump_10w = work_dir / f"{name}_{workers}w.jsonl"
    cache_dir = work_dir / f"cache_{name}"
    if cache_dir.exists():
        shutil.rmtree(cache_dir)

    try:
        # 1. Cold N-worker run (simultaneously populates warm cache and dumps findings).
        r_cold = run_child_wait4(
            base_args
            + [
                "--workers",
                str(workers),
                "--cache-dir",
                str(cache_dir),
                "--dump-jsonl",
                str(dump_10w),
            ]
        )
        if r_cold["rc"] != 0:
            failures.append(f"{name} cold {workers}w exited {r_cold['rc']}: {r_cold['stderr'].strip()}")
            return rows, failures
        p_cold = parse_summary(r_cold["stdout"], f"{name} cold {workers}w")

        cold_wall_s = p_cold["wall_ms"] / 1000.0
        cold_cpu_s = p_cold["cpu_ms"] / 1000.0
        cold_rss_mb = r_cold["peak_rss_mb"]

        # Health checks: 0 errors, bounded unknowns (default 0), 0 unread, expected rule count.
        max_unknowns = int(cfg.get("max_unknowns", 0))
        if p_cold.get("refused_error") is not None:
            failures.append(f"{name}: refused_error={p_cold['refused_error']!r}")
        if p_cold.get("unknowns", 0) > max_unknowns:
            failures.append(
                f"{name}: unknowns={p_cold['unknowns']} (expected <= {max_unknowns})"
            )
        if p_cold.get("unread", 0) != 0:
            failures.append(f"{name}: unread={p_cold['unread']} (expected 0)")
        expected_rules = cfg.get("expected_rules")
        if expected_rules is not None and p_cold.get("rules_loaded") != expected_rules:
            failures.append(
                f"{name}: rules_loaded={p_cold.get('rules_loaded')} (expected {expected_rules})"
            )

        # Cold budget checks.
        cold_wall_budget = float(cfg["max_cold_10w_wall_s"])
        cold_rss_budget = float(cfg["max_cold_10w_rss_mb"])
        cold_ok = True
        if cold_wall_s > cold_wall_budget:
            cold_ok = False
            failures.append(
                f"{name} cold {workers}w wall {cold_wall_s:.3f}s > budget {cold_wall_budget:.3f}s"
            )
        if cold_rss_mb > cold_rss_budget:
            cold_ok = False
            failures.append(
                f"{name} cold {workers}w RSS {cold_rss_mb:.1f} MB > budget {cold_rss_budget:.1f} MB"
            )

        rows.append(
            {
                "target": name,
                "pass": f"cold {workers}w",
                "files": p_cold["files_listed"],
                "rules": p_cold["rules_loaded"],
                "parity": "pending",
                "wall_s": cold_wall_s,
                "wall_budget_s": cold_wall_budget,
                "cpu_s": cold_cpu_s,
                "process_wall_s": r_cold["proc_wall_s"],
                "process_cpu_s": r_cold["proc_cpu_s"],
                "rss_mb": cold_rss_mb,
                "rss_budget_mb": cold_rss_budget,
                "det": "base",
                "ok": cold_ok and not failures,
            }
        )

        # 2. Warm-cache N-worker run in a FRESH child process.
        r_warm = run_child_wait4(
            base_args + ["--workers", str(workers), "--cache-dir", str(cache_dir)]
        )
        if r_warm["rc"] != 0:
            failures.append(f"{name} warm {workers}w exited {r_warm['rc']}: {r_warm['stderr'].strip()}")
            return rows, failures
        p_warm = parse_summary(r_warm["stdout"], f"{name} warm {workers}w")

        warm_wall_s = p_warm["wall_ms"] / 1000.0
        warm_cpu_s = p_warm["cpu_ms"] / 1000.0
        warm_rss_mb = r_warm["peak_rss_mb"]
        warm_det = (
            p_warm["rules_loaded"] == p_cold["rules_loaded"]
            and p_warm["rows_emitted"] == p_cold["rows_emitted"]
            and p_warm["sha256_all"] == p_cold["sha256_all"]
            and p_warm.get("unknowns", 0) == p_cold.get("unknowns", 0)
            and p_warm.get("unknowns", 0) <= max_unknowns
            and p_warm.get("unread", 0) == 0
            and p_warm.get("refused_error") is None
        )
        warm_cache_hit = (
            p_warm.get("tally_files", -1) == 0
            and p_warm.get("tally_evaluated", -1) == 0
        )
        warm_ok = True
        if not warm_det:
            warm_ok = False
            failures.append(
                f"{name} warm {workers}w determinism mismatch: "
                f"warm=({p_warm['rows_emitted']}, {p_warm['sha256_all'][:16]}) vs "
                f"cold=({p_cold['rows_emitted']}, {p_cold['sha256_all'][:16]})"
            )
        if not warm_cache_hit:
            warm_ok = False
            failures.append(
                f"{name} warm {workers}w cache miss: "
                f"tally_files={p_warm.get('tally_files')} tally_evaluated={p_warm.get('tally_evaluated')}"
            )

        warm_wall_budget = float(cfg["max_warm_10w_wall_s"])
        warm_rss_budget = float(cfg["max_warm_10w_rss_mb"])
        if warm_wall_s > warm_wall_budget:
            warm_ok = False
            failures.append(
                f"{name} warm {workers}w wall {warm_wall_s:.3f}s > budget {warm_wall_budget:.3f}s"
            )
        if warm_rss_mb > warm_rss_budget:
            warm_ok = False
            failures.append(
                f"{name} warm {workers}w RSS {warm_rss_mb:.1f} MB > budget {warm_rss_budget:.1f} MB"
            )

        rows.append(
            {
                "target": name,
                "pass": f"warm {workers}w",
                "files": p_warm["files_listed"],
                "rules": p_warm["rules_loaded"],
                "parity": f"{p_warm['rows_emitted']} rows",
                "wall_s": warm_wall_s,
                "wall_budget_s": warm_wall_budget,
                "cpu_s": warm_cpu_s,
                "process_wall_s": r_warm["proc_wall_s"],
                "process_cpu_s": r_warm["proc_cpu_s"],
                "rss_mb": warm_rss_mb,
                "rss_budget_mb": warm_rss_budget,
                "det": "100% hit" if (warm_det and warm_cache_hit) else "FAIL",
                "ok": warm_ok,
            }
        )

        # 3. Optional 1-file incremental edit pass in a FRESH child process against primed cache + .ryopack.
        if include_incremental:
            packs_before = snapshot_ryopacks(cache_dir)
            dump_inc = work_dir / f"{name}_inc_{incremental_scope}.jsonl"
            chosen_file = pick_incremental_file(dump_10w, repo_path)
            inc_cmd = (
                base_args
                + [
                    "--workers",
                    str(workers),
                    "--cache-dir",
                    str(cache_dir),
                    "--incremental-edit-one-file",
                    "--incremental-scope",
                    incremental_scope,
                    "--dump-jsonl",
                    str(dump_inc),
                ]
            )
            if chosen_file is not None:
                inc_cmd += ["--incremental-file", chosen_file]
            r_inc = run_child_wait4(inc_cmd)
            if r_inc["rc"] != 0:
                failures.append(
                    f"{name} inc {incremental_scope} exited {r_inc['rc']}: {r_inc['stderr'].strip()}"
                )
                return rows, failures
            p_inc = parse_summary(r_inc["stdout"], f"{name} inc {incremental_scope}")
            packs_after = snapshot_ryopacks(cache_dir)

            inc_wall_s = p_inc["wall_ms"] / 1000.0
            inc_cpu_s = p_inc["cpu_ms"] / 1000.0
            inc_rss_mb = r_inc["peak_rss_mb"]
            edited_file = p_inc.get("edited_file")
            ryopack_hits = int(p_inc.get("ryopack_hits") or 0)
            ryopack_misses = int(p_inc.get("ryopack_misses") or 0)
            pack_hit = (
                ryopack_hits >= 1
                and ryopack_misses == 0
                and len(packs_before) >= 1
                and packs_after == packs_before
            )

            inc_ok = True
            if p_inc["rules_loaded"] != p_cold["rules_loaded"]:
                inc_ok = False
                failures.append(f"{name} inc: rules_loaded={p_inc['rules_loaded']} expected {p_cold['rules_loaded']}")
            if not edited_file:
                inc_ok = False
                failures.append(f"{name} inc {incremental_scope}: missing edited_file in summary")
            if p_inc.get("refused_error") is not None:
                inc_ok = False
                failures.append(
                    f"{name} inc {incremental_scope}: refused_error={p_inc['refused_error']!r}"
                )
            if p_inc.get("unread", 0) != 0:
                inc_ok = False
                failures.append(
                    f"{name} inc {incremental_scope}: unread={p_inc['unread']} (expected 0)"
                )
            if p_inc.get("unknowns", 0) > max_unknowns:
                inc_ok = False
                failures.append(
                    f"{name} inc {incremental_scope}: unknowns={p_inc['unknowns']} (expected <= {max_unknowns})"
                )
            if not pack_hit:
                inc_ok = False
                failures.append(
                    f"{name} inc {incremental_scope}: .ryopack cache did not hit "
                    f"(hits={ryopack_hits}, misses={ryopack_misses}, "
                    f"before={len(packs_before)} packs, after={len(packs_after)} packs)"
                )
            if p_cold["rows_emitted"] > 0 and chosen_file is None:
                inc_ok = False
                failures.append(
                    f"{name} inc {incremental_scope}: cold run emitted {p_cold['rows_emitted']} rows "
                    "but no comment-safe source file with findings could be picked"
                )

            files_listed = int(p_inc.get("files_listed", 0))
            tally_files = int(p_inc.get("tally_files", 0))
            tally_reads = int(p_inc.get("tally_reads", 0))
            tally_eval = int(p_inc.get("tally_evaluated", 0))
            cold_eval = int(p_cold.get("tally_evaluated", 0))
            is_cross_file_pack = cfg.get("mode") == "tastemaker"

            if incremental_scope == "file":
                if tally_files < 1:
                    inc_ok = False
                    failures.append(
                        f"{name} inc 1f: tally_files={tally_files} (expected >= 1 to prove cache invalidation)"
                    )
                if not is_cross_file_pack and tally_files != 1:
                    inc_ok = False
                    failures.append(
                        f"{name} inc 1f: tally_files={tally_files} (expected 1 of {files_listed})"
                    )
                elif is_cross_file_pack and files_listed > 1 and tally_files >= files_listed:
                    inc_ok = False
                    failures.append(
                        f"{name} inc 1f: tally_files={tally_files} >= files_listed={files_listed}"
                    )
                if cold_eval > 0 and tally_eval >= cold_eval:
                    inc_ok = False
                    failures.append(
                        f"{name} inc 1f: tally_evaluated={tally_eval} >= cold {cold_eval} (no incremental work reduction)"
                    )
                cold_lines = [
                    line for line in dump_10w.read_text(encoding="utf-8").splitlines() if line.strip()
                ]
                expected_lines = [
                    line for line in cold_lines if json.loads(line).get("file") == edited_file
                ]
                inc_lines = [
                    line for line in dump_inc.read_text(encoding="utf-8").splitlines() if line.strip()
                ]
                cmp_inc = compare_finding_lines(
                    inc_lines, expected_lines, dedup=bool(cfg.get("dedup_compare", False))
                )
                inc_parity_str = f"{cmp_inc['actual_count']}/{cmp_inc['expected_count']}"
                if not cmp_inc["exact_match"]:
                    inc_ok = False
                    failures.append(
                        f"{name} inc 1f finding parity mismatch on {edited_file}: "
                        f"actual={cmp_inc['actual_count']} expected={cmp_inc['expected_count']} "
                        f"missing={cmp_inc['missing']} extra={cmp_inc['extra']}"
                    )
                inc_wall_budget = float(
                    cfg.get(
                        "max_inc_1f_wall_s",
                        min(cold_wall_budget, max(2.50, warm_wall_budget * 3.0)),
                    )
                )
                inc_rss_budget = float(
                    cfg.get(
                        "max_inc_1f_rss_mb",
                        min(cold_rss_budget, max(300.0, warm_rss_budget * 3.0)),
                    )
                )
                pass_label = "inc 1f"
                det_label = (
                    ("1f+pack" if tally_files == 1 else "inc+pack")
                    if (inc_ok and pack_hit)
                    else "FAIL"
                )
            else:
                if tally_files < 1:
                    inc_ok = False
                    failures.append(
                        f"{name} inc full: tally_files={tally_files} (expected >= 1 to prove cache invalidation)"
                    )
                full_parity_ok = (
                    p_inc["rows_emitted"] == p_cold["rows_emitted"]
                    and p_inc["sha256_all"] == p_cold["sha256_all"]
                )
                inc_parity_str = f"{p_inc['rows_emitted']}/{p_cold['rows_emitted']}"
                if not full_parity_ok:
                    inc_ok = False
                    failures.append(
                        f"{name} inc full parity mismatch: "
                        f"inc=({p_inc['rows_emitted']}, {p_inc['sha256_all'][:16]}) vs "
                        f"cold=({p_cold['rows_emitted']}, {p_cold['sha256_all'][:16]})"
                    )
                inc_wall_budget = float(cfg.get("max_inc_full_wall_s", cold_wall_budget))
                inc_rss_budget = float(cfg.get("max_inc_full_rss_mb", cold_rss_budget))
                pass_label = "inc full"
                det_label = "full+pack" if (inc_ok and pack_hit) else "FAIL"

            if inc_wall_s > inc_wall_budget:
                inc_ok = False
                failures.append(
                    f"{name} {pass_label} wall {inc_wall_s:.3f}s > budget {inc_wall_budget:.3f}s"
                )
            if inc_rss_mb > inc_rss_budget:
                inc_ok = False
                failures.append(
                    f"{name} {pass_label} RSS {inc_rss_mb:.1f} MB > budget {inc_rss_budget:.1f} MB"
                )

            rows.append(
                {
                    "target": name,
                    "pass": pass_label,
                    "files": tally_files,
                    "rules": p_inc["rules_loaded"],
                    "parity": inc_parity_str,
                    "wall_s": inc_wall_s,
                    "wall_budget_s": inc_wall_budget,
                    "cpu_s": inc_cpu_s,
                    "process_wall_s": r_inc["proc_wall_s"],
                    "process_cpu_s": r_inc["proc_cpu_s"],
                    "rss_mb": inc_rss_mb,
                    "rss_budget_mb": inc_rss_budget,
                    "det": det_label if inc_ok else "FAIL",
                    "ok": inc_ok,
                    "inc_meta": {
                        "edited_file": edited_file,
                        "tally_files": tally_files,
                        "files_listed": files_listed,
                        "tally_reads": tally_reads,
                        "tally_evaluated": tally_eval,
                        "cold_evaluated": cold_eval,
                        "pack_count": len(packs_before),
                        "ryopack_hits": ryopack_hits,
                        "ryopack_misses": ryopack_misses,
                        "pack_hit": pack_hit,
                    },
                }
            )

        # 4. Optional cold 1-worker pass (under `--full`) verifying 1w == Nw determinism.
        if include_1w:
            r_1w = run_child_wait4(base_args + ["--workers", "1"])
            if r_1w["rc"] != 0:
                failures.append(f"{name} cold 1w exited {r_1w['rc']}: {r_1w['stderr'].strip()}")
                return rows, failures
            p_1w = parse_summary(r_1w["stdout"], f"{name} cold 1w")
            w1_wall_s = p_1w["wall_ms"] / 1000.0
            w1_cpu_s = p_1w["cpu_ms"] / 1000.0
            w1_rss_mb = r_1w["peak_rss_mb"]
            det_1w = (
                p_1w["rules_loaded"] == p_cold["rules_loaded"]
                and p_1w["rows_emitted"] == p_cold["rows_emitted"]
                and p_1w["sha256_all"] == p_cold["sha256_all"]
                and p_1w.get("unknowns", 0) == p_cold.get("unknowns", 0)
                and p_1w.get("unknowns", 0) <= max_unknowns
                and p_1w.get("unread", 0) == 0
                and p_1w.get("refused_error") is None
            )
            w1_ok = True
            if not det_1w:
                w1_ok = False
                failures.append(
                    f"{name} 1w vs {workers}w determinism mismatch: "
                    f"1w=({p_1w['rows_emitted']}, {p_1w['sha256_all'][:16]}) vs "
                    f"{workers}w=({p_cold['rows_emitted']}, {p_cold['sha256_all'][:16]})"
                )
            w1_wall_budget = float(cfg["max_cold_1w_wall_s"])
            w1_rss_budget = float(cfg["max_cold_1w_rss_mb"])
            if w1_wall_s > w1_wall_budget:
                w1_ok = False
                failures.append(
                    f"{name} cold 1w wall {w1_wall_s:.3f}s > budget {w1_wall_budget:.3f}s"
                )
            if w1_rss_mb > w1_rss_budget:
                w1_ok = False
                failures.append(
                    f"{name} cold 1w RSS {w1_rss_mb:.1f} MB > budget {w1_rss_budget:.1f} MB"
                )
            rows.append(
                {
                    "target": name,
                    "pass": "cold 1w",
                    "files": p_1w["files_listed"],
                    "rules": p_1w["rules_loaded"],
                    "parity": f"{p_1w['rows_emitted']} rows",
                    "wall_s": w1_wall_s,
                    "wall_budget_s": w1_wall_budget,
                    "cpu_s": w1_cpu_s,
                    "process_wall_s": r_1w["proc_wall_s"],
                    "process_cpu_s": r_1w["proc_cpu_s"],
                    "rss_mb": w1_rss_mb,
                    "rss_budget_mb": w1_rss_budget,
                    "det": "1w==10w" if det_1w else "FAIL",
                    "ok": w1_ok,
                }
            )
        # Oracle parity check.
        before_parity = len(failures)
        if cfg.get("native_oxlint_oracle"):
            oracle_path = work_dir / f"{name}-oxlint-oracle.jsonl"
            inventory = subprocess.run([*base_args, "--print-workload"], capture_output=True)
            if inventory.returncode:
                failures.append(f"{name}: workload inventory failed: {inventory.stderr.decode().strip()}")
                rows[0].update(parity="no oracle", ok=False)
                return rows, failures
            oracle_args = [
                sys.executable, str(GATE_DIR / "oxlint_oracle.py"),
                str(ts_pack), str(repo_path), str(oracle_path),
            ]
            if "oxlint_input_errors" in cfg:
                oracle_args.append(str(GATE_DIR / cfg["oxlint_input_errors"]))
            reference = subprocess.run(
                oracle_args,
                input=inventory.stdout, capture_output=True,
            )
            if reference.returncode:
                failures.append(f"{name}: oxlint oracle failed: {reference.stderr.decode().strip()}")
                rows[0].update(parity="no oracle", ok=False)
                return rows, failures
        if oracle_path is not None:
            if cfg["mode"] == "python":
                expanded = work_dir / f"{name}-full-oracle.jsonl"
                reference = subprocess.run(
                    [sys.executable, str(GATE_DIR / "ruff_oracle.py"), str(py_pack),
                     str(evidence_root / cfg["request_rel"]), str(repo_path),
                     str(evidence_root / cfg["files_rel"]), str(oracle_path), str(expanded),
                     "dedup" if cfg.get("dedup_compare") else "all"],
                    capture_output=True, text=True,
                )
                if reference.returncode != 0:
                    failures.append(f"{name}: full Ruff oracle failed: {reference.stderr.strip()}")
                    rows[0].update(parity="no oracle", ok=False)
                    return rows, failures
                archived_count = int(reference.stdout.strip())
                if archived_count != cfg["archived_findings"]:
                    failures.append(
                        f"{name}: archived oracle count {archived_count} != expected {cfg['archived_findings']}"
                    )
                oracle_path = expanded
            cmp_res = compare_oracle(
                dump_10w, oracle_path, dedup=bool(cfg.get("dedup_compare", False))
            )
            parity_str = f"{cmp_res['actual_count']}/{cmp_res['oracle_count']}"
            expected_findings = cfg.get("expected_findings")
            pinned_count = cmp_res["oracle_count"]
            if (
                expected_findings is not None
                and pinned_count != expected_findings
            ):
                failures.append(
                    f"{name}: pinned oracle count {pinned_count} != expected {expected_findings}"
                )
            if cfg.get("require_exact_oracle", True):
                if not cmp_res["exact_match"]:
                    failures.append(
                        f"{name}: oracle mismatch actual={cmp_res['actual_count']} "
                        f"oracle={cmp_res['oracle_count']} missing={cmp_res['missing']} "
                        f"({cmp_res['missing_top']}) extra={cmp_res['extra']} ({cmp_res['extra_top']})"
                    )
            else:
                max_missing = cfg.get("max_oracle_missing", 0)
                max_extra = cfg.get("max_oracle_extra", 0)
                if cmp_res["missing"] > max_missing or cmp_res["extra"] > max_extra:
                    failures.append(
                        f"{name}: oracle drift missing={cmp_res['missing']} (max {max_missing}) "
                        f"extra={cmp_res['extra']} (max {max_extra}) "
                        f"missing rules={cmp_res['missing_top']} extra rules={cmp_res['extra_top']}"
                    )
        else:
            parity_str = f"{p_cold['rows_emitted']} rows"

        rows[0].update(parity=parity_str, ok=rows[0]["ok"] and len(failures) == before_parity)
    finally:
        shutil.rmtree(cache_dir, ignore_errors=True)
    return rows, failures


def format_bmf(rows: list[dict]) -> dict[str, dict[str, dict[str, float]]]:
    """Encode gate measurements in Asymptote Bencher Metric Format (BMF)."""
    doc: dict[str, dict[str, dict[str, float]]] = {}
    for row in rows:
        pass_slug = row["pass"].replace(" ", "-")
        bench_name = f"{row['target']}/{pass_slug}"
        doc[bench_name] = {
            "wall_s": {"value": round(max(0.0, float(row["wall_s"])), 6)},
            "cpu_s": {"value": round(max(0.0, float(row["cpu_s"])), 6)},
            "peak_rss_mb": {"value": round(max(0.0, float(row["rss_mb"])), 3)},
            "process_wall_s": {"value": round(row["process_wall_s"], 6)},
            "process_cpu_s": {"value": round(row["process_cpu_s"], 6)},
        }
    return doc


def print_table(rows: list[dict], total_wall_s: float) -> None:
    header = (
        f"{'Target':<18} {'Pass':<9} {'Files':>6} {'Rules':>5} {'Parity':>13} "
        f"{'Lint wall (s)':>16} {'Lint CPU':>8} {'Proc wall':>10} {'Proc CPU':>8} {'Peak RSS (MB)':>18} "
        f"{'Det':>9} {'Status':>6}"
    )
    sep = "-" * len(header)
    print(sep)
    print(header)
    print(sep)
    for row in rows:
        wall_col = f"{row['wall_s']:.3f}/{row['wall_budget_s']:.2f}"
        rss_col = f"{row['rss_mb']:.1f}/{row['rss_budget_mb']:.0f}"
        status = "PASS" if row["ok"] else "FAIL"
        print(
            f"{row['target']:<18} {row['pass']:<9} {row['files']:>6} {row['rules']:>5} "
            f"{row['parity']:>13} {wall_col:>16} {row['cpu_s']:>8.3f} "
            f"{row['process_wall_s']:>10.3f} {row['process_cpu_s']:>8.3f} {rss_col:>18} {row['det']:>9} {status:>6}"
        )
    print(sep)
    print(f"Total gate wall time: {total_wall_s:.2f}s (units: seconds, MB = 1024 KiB)")


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description="Automated E2E parity + wall-time + Peak RSS gate for Ryo."
    )
    parser.add_argument(
        "--fast",
        action="store_true",
        help="Run fast matrix (fastapi, ripgrep, vite, tastemaker-on-ryo) with 10w cold + warm passes (default).",
    )
    parser.add_argument(
        "--full",
        action="store_true",
        help="Run full symmetric giant matrix (django, dagster, ruff, polars, vscode, typescript, tastemaker-on-ryo) with 1w + 10w passes.",
    )
    parser.add_argument(
        "--torture",
        action="store_true",
        help="Run self-contained synthetic pathological torture packs (Python, Rust, TypeScript, Tastemaker multi-lang; no external clones required).",
    )
    parser.add_argument(
        "--incremental",
        action="store_true",
        help="Run a fresh-process 1-file incremental edit pass (non-mutating beside overlay + warm .ryopack). Defaults to polars, typescript, dagster, vscode, tastemaker-on-ryo when no --target/--fast/--full is given.",
    )
    parser.add_argument(
        "--incremental-scope",
        choices=("file", "full"),
        default="file",
        help="Scope for --incremental: 'file' (1-file targeted incremental, default) or 'full' (full-corpus 1-file edit).",
    )
    parser.add_argument(
        "--bmf",
        action="store_true",
        help="Emit Asymptote Bencher Metric Format (BMF) JSON to stdout instead of the summary table.",
    )
    parser.add_argument(
        "--target",
        action="append",
        dest="targets",
        help="Run only the named target(s) from budgets.toml (repeatable).",
    )
    parser.add_argument(
        "--workers",
        type=int,
        default=None,
        help="Override worker count (default from budgets.toml: 10).",
    )
    parser.add_argument(
        "--budgets",
        type=Path,
        default=DEFAULT_BUDGETS,
        help="Path to budgets.toml table.",
    )
    parser.add_argument(
        "--build",
        action="store_true",
        help="Build tools/perf/e2e-gate/runner/Cargo.toml (--release --features jemalloc) before running.",
    )
    parser.add_argument(
        "--binary",
        default=None,
        help="Path to release e2e-shootout binary (or RYO_E2E_BINARY).",
    )
    parser.add_argument(
        "--evidence-root",
        default=None,
        help="Path to cached corpora/oracles build root (or RYO_EVIDENCE_ROOT).",
    )
    parser.add_argument(
        "--targets-cache",
        default=None,
        help="Path to cached repo checkouts for --full (or RYO_TARGETS_CACHE).",
    )
    args = parser.parse_args(argv)

    with args.budgets.open("rb") as f:
        config = tomllib.load(f)

    binary = build_runner() if args.build else discover_binary(args.binary)

    py_pack = REPO_ROOT / "projects" / "ryo" / "crates" / "languages" / "adapters" / "python" / "benchmarks" / "linters" / "ruff"
    rs_pack = REPO_ROOT / "projects" / "ryo" / "crates" / "languages" / "adapters" / "rust" / "benchmarks" / "linters" / "clippy"
    ts_pack = REPO_ROOT / "projects" / "ryo" / "crates" / "languages" / "adapters" / "typescript" / "benchmarks" / "linters" / "oxlint"
    if not py_pack.is_dir() or not rs_pack.is_dir() or not ts_pack.is_dir():
        print(f"ERROR: linter packs missing ({py_pack}, {rs_pack}, {ts_pack})", file=sys.stderr)
        return 2

    if args.torture and args.incremental:
        print("ERROR: --torture cannot be combined with --incremental", file=sys.stderr)
        return 2

    if args.torture:
        if str(GATE_DIR) not in sys.path:
            sys.path.insert(0, str(GATE_DIR))
        import torture

        t_start = time.monotonic()
        with tempfile.TemporaryDirectory(prefix="ryo-e2e-torture-") as tmp:
            all_rows, all_failures, gen_ms = torture.run_torture_gate(
                binary=binary,
                py_pack=py_pack,
                rs_pack=rs_pack,
                ts_pack=ts_pack,
                work_dir=Path(tmp),
                run_child_wait4=run_child_wait4,
                parse_summary=parse_summary,
            )
        total_wall_s = time.monotonic() - t_start
        if not args.bmf:
            print_table(all_rows, total_wall_s)
            refused_summary = ", ".join(
                f"{r['target']}: refused_files={r.get('refused_files', 0)} refused={r.get('refused', 0)}"
                for r in all_rows
            )
            print(f"Torture fixture generation: {gen_ms:.1f} ms | Refusals: {refused_summary}")
        if all_failures:
            print("\nTORTURE GATE FAILED:", file=sys.stderr)
            for msg in all_failures:
                print(f"  - {msg}", file=sys.stderr)
            return 1
        if args.bmf:
            print(json.dumps(format_bmf(all_rows), indent=2, sort_keys=True))
        else:
            print("TORTURE GATE PASSED: 0 panics/OOMs/errors/unread/unknowns, 100% SHA-256 deterministic, all wall/RSS ceilings met.")
        return 0

    evidence_root = discover_evidence_root(args.evidence_root)
    targets_cache = discover_targets_cache(args.targets_cache)

    workers = args.workers or int(config["defaults"]["workers"])
    if args.targets:
        selected = args.targets
    elif args.full:
        selected = list(config["defaults"]["full_targets"])
    elif args.fast:
        selected = list(config["defaults"]["fast_targets"])
    elif args.incremental:
        selected = list(
            config["defaults"].get("incremental_targets", DEFAULT_INCREMENTAL_TARGETS)
        )
    else:
        selected = list(config["defaults"]["fast_targets"])

    all_targets = config["targets"]
    for name in selected:
        if name not in all_targets:
            print(f"ERROR: unknown target {name!r} in {args.budgets}", file=sys.stderr)
            return 2

    t_start = time.monotonic()
    all_rows: list[dict] = []
    all_failures: list[str] = []

    with tempfile.TemporaryDirectory(prefix="ryo-e2e-gate-") as tmp:
        work_dir = Path(tmp)
        for name in selected:
            rows, failures = evaluate_target(
                name,
                all_targets[name],
                binary=binary,
                evidence_root=evidence_root,
                targets_cache=targets_cache,
                py_pack=py_pack,
                rs_pack=rs_pack,
                ts_pack=ts_pack,
                workers=workers,
                include_1w=args.full,
                include_incremental=args.incremental,
                incremental_scope=args.incremental_scope,
                work_dir=work_dir,
            )
            all_rows.extend(rows)
            all_failures.extend(failures)

    total_wall_s = time.monotonic() - t_start
    if not args.bmf:
        print_table(all_rows, total_wall_s)
        inc_rows = [r for r in all_rows if "inc_meta" in r]
        if inc_rows:
            print("\nIncremental 1-file edit details:")
            for r in inc_rows:
                m = r["inc_meta"]
                print(
                    f"  {r['target']:<18} file={m['edited_file']} "
                    f"scanned={m['tally_files']}/{m['files_listed']} "
                    f"reads={m['tally_reads']} eval={m['tally_evaluated']}/{m['cold_evaluated']} "
                    f"ryopack={'HIT' if m['pack_hit'] else 'MISS'}"
                    f"(hits={m['ryopack_hits']},misses={m['ryopack_misses']},packs={m['pack_count']}) "
                    f"parity={r['parity']}"
                )

    if all_failures:
        print("\nGATE FAILED:", file=sys.stderr)
        for msg in all_failures:
            print(f"  - {msg}", file=sys.stderr)
        return 1

    if args.bmf:
        print(json.dumps(format_bmf(all_rows), indent=2, sort_keys=True))
    elif args.incremental:
        print("GATE PASSED: 100% parity, bounded unknowns, 0 errors/unread, 100% warm-cache determinism, 100% 1-file incremental parity & .ryopack reuse, all wall/RSS budgets met.")
    else:
        print("GATE PASSED: 100% parity, bounded unknowns, 0 errors/unread, 100% warm-cache determinism, all wall/RSS budgets met.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
