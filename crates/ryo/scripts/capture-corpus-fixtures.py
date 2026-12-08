#!/usr/bin/env python3
"""Reusable helper for capturing and hash-verifying 4-corpus build-139 replay fixtures.

Standard 4-corpus matrix enforced by `idiomatic-sh-ryo-replay` and `verify-domain-suites.py`:
  - django  (Python / Ruff pack)
  - dagster (Python / Ruff pack)
  - vscode  (TypeScript / Oxlint pack)
  - ruff    (Rust / Clippy pack)

Usage examples (for operators, ryoql, plan, programs, and future domain crates):
  python3 crates/ryo/scripts/capture-corpus-fixtures.py inventory
  python3 crates/ryo/scripts/capture-corpus-fixtures.py extract-pack-rules \\
      --corpus vscode --ref-139 /path/to/2a207464ce \\
      --primary oxc.bad-match-all-arg --control eslint.no-debugger \\
      --out crates/ryo/crates/domain/idiomatic-sh-ryo-plan/tests/fixtures/lower/vscode
  python3 crates/ryo/scripts/capture-corpus-fixtures.py manifest \\
      --corpus vscode --dir <case_dir> --workload "<description>" \\
      --expected expected.capture
  python3 crates/ryo/scripts/capture-corpus-fixtures.py verify-matrix \\
      --subject-dir crates/ryo/crates/domain/idiomatic-sh-ryo-ryoql/tests/fixtures/check
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import subprocess
import sys
import tomllib
from pathlib import Path

CORPORA_MANIFEST = Path(__file__).resolve().parents[1] / "tools" / "benchmark" / "corpora.toml"


def load_corpus_catalog() -> tuple[str, tuple[str, ...], dict[str, dict[str, object]]]:
    with CORPORA_MANIFEST.open("rb") as stream:
        data = tomllib.load(stream)
    engine_revision = data["engine_revision"]
    entries = data.get("corpora", ())
    if not entries:
        raise ValueError(f"{CORPORA_MANIFEST}: must declare at least one [[corpora]] entry")
    names = tuple(entry["name"] for entry in entries)
    catalog = {entry["name"]: dict(entry) for entry in entries}
    return engine_revision, names, catalog


ENGINE_REVISION, STANDARD_CORPORA, CORPUS_CATALOG = load_corpus_catalog()


def sha256_file(path: Path) -> str:
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def collect_transitive_fragments(pack_dir: Path, rule_text: str) -> dict[str, tuple[str, str]]:
    seen: dict[str, tuple[str, str]] = {}
    queue = re.findall(r'^import\s+\S+\s+from\s+"([^"]+)"', rule_text, re.M)
    while queue:
        fragment_id = queue.pop(0)
        if fragment_id in seen:
            continue
        filename = fragment_id.split("/")[-1] + ".ryoql"
        fragment_text = (pack_dir / "fragments" / filename).read_text()
        seen[fragment_id] = (filename, fragment_text)
        for dep in re.findall(r'^import\s+\S+\s+from\s+"([^"]+)"', fragment_text, re.M):
            if dep not in seen:
                queue.append(dep)
    return seen


def cmd_inventory(_args: argparse.Namespace) -> int:
    corpora_base = Path(
        os.environ.get("RYO_CORPORA_ROOT", "/workspaces/ryo-poc-evidence/next/build/corpora")
    )
    rows = []
    for name in STANDARD_CORPORA:
        entry = dict(CORPUS_CATALOG[name])
        root = corpora_base / str(entry["corpus_subdir"])
        entry["name"] = name
        entry["resolved_root"] = str(root)
        entry["present_on_disk"] = root.is_dir()
        if (root / ".git").exists():
            head = subprocess.run(
                ["git", "-C", str(root), "rev-parse", "HEAD"],
                capture_output=True,
                text=True,
                check=False,
            )
            if head.returncode == 0:
                entry["disk_head"] = head.stdout.strip()
        rows.append(entry)
    print(json.dumps({"engine_revision": ENGINE_REVISION, "corpora": rows}, indent=2))
    return 0


def cmd_extract_pack_rules(args: argparse.Namespace) -> int:
    meta = CORPUS_CATALOG[args.corpus]
    pack_dir = Path(args.ref_139) / meta["pack_rel"]
    out_dir = Path(args.out)
    (out_dir / "fragments").mkdir(parents=True, exist_ok=True)
    (out_dir / "controls").mkdir(parents=True, exist_ok=True)

    primary_text = (pack_dir / "rules" / args.primary / "query.ryoql").read_text()
    control_text = (pack_dir / "rules" / args.control / "query.ryoql").read_text()
    frags_primary = collect_transitive_fragments(pack_dir, primary_text)
    frags_control = collect_transitive_fragments(pack_dir, control_text)
    all_frags = {**frags_primary, **frags_control}

    (out_dir / "rule.ryoql").write_text(primary_text)
    (out_dir / f"controls/{args.control}.ryoql").write_text(control_text)
    for fragment_id in sorted(all_frags):
        filename, body = all_frags[fragment_id]
        (out_dir / "fragments" / filename).write_text(body)

    (out_dir / "fragments.list").write_text(
        "".join(f"{fid}\tfragments/{frags_primary[fid][0]}\n" for fid in sorted(frags_primary))
    )
    if frags_control:
        (out_dir / "controls/fragments.list").write_text(
            "".join(f"{fid}\tfragments/{frags_control[fid][0]}\n" for fid in sorted(frags_control))
        )
        control_frags_ref = "controls/fragments.list"
    else:
        control_frags_ref = "-"

    (out_dir / "roots.list").write_text(
        f"{args.primary}\trule.ryoql\tfragments.list\n"
        f"{args.control}\tcontrols/{args.control}.ryoql\t{control_frags_ref}\n"
    )
    print(
        f"Extracted {args.corpus}: primary={args.primary} ({len(frags_primary)} fragments), "
        f"control={args.control} ({len(frags_control)} fragments) -> {out_dir}"
    )
    return 0


def cmd_manifest(args: argparse.Namespace) -> int:
    meta = CORPUS_CATALOG[args.corpus]
    case_dir = Path(args.dir)
    expected_set = set(args.expected)
    if not expected_set:
        raise ValueError("at least one --expected relative path is required")

    files = []
    for path in sorted(case_dir.rglob("*")):
        if not path.is_file() or path.name == "case.toml":
            continue
        rel = path.relative_to(case_dir).as_posix()
        role = "expected" if rel in expected_set else "input"
        files.append((rel, role, sha256_file(path)))

    missing_expected = sorted(expected_set - {rel for rel, _, _ in files})
    if missing_expected:
        raise ValueError(f"missing expected artifact(s): {', '.join(missing_expected)}")

    lines = [
        "format = 1",
        "corpus_matrix = true",
        f'corpus = "{meta["project"]}"',
        f'corpus_revision = "{meta["corpus_revision"]}"',
        f'engine_revision = "{ENGINE_REVISION}"',
        f'image = "{meta["image"]}"',
        f'image_sha256 = "{meta["image_sha256"]}"',
        f'source = "{meta["representative_file"]}"',
        f'workload = "{args.workload}"',
        "",
    ]
    if args.operations:
        ops = json.loads(args.operations)
        lines.append("[operations]")
        for key, value in ops.items():
            lines.append(f'"{key}" = {int(value)}')
        lines.append("")

    for rel, role, digest in files:
        lines.extend(
            [
                "[[files]]",
                f'path = "{rel}"',
                f'roles = ["{role}"]',
                f'sha256 = "{digest}"',
                "",
            ]
        )

    if args.points_toml:
        lines.append(Path(args.points_toml).read_text().rstrip())
        lines.append("")

    manifest_path = case_dir / "case.toml"
    manifest_path.write_text("\n".join(lines))
    print(f"Wrote {manifest_path} ({len(files)} files verified)")
    return 0


def cmd_verify_matrix(args: argparse.Namespace) -> int:
    subject_dir = Path(args.subject_dir)
    missing = [c for c in STANDARD_CORPORA if not (subject_dir / c / "case.toml").is_file()]
    if missing:
        raise ValueError(f"{subject_dir}: missing required standard corpora: {', '.join(missing)}")

    for corpus in STANDARD_CORPORA:
        manifest = subject_dir / corpus / "case.toml"
        data = tomllib.loads(manifest.read_text())
        for key in ("corpus_revision", "engine_revision", "workload"):
            if not isinstance(data.get(key), str) or not data[key].strip():
                raise ValueError(f"{manifest}: missing {key}")
        declared = set()
        roles = set()
        for entry in data.get("files", []):
            rel = Path(entry["path"])
            full = manifest.parent / rel
            if not full.is_file():
                raise ValueError(f"{manifest}: missing declared file {rel}")
            digest = sha256_file(full)
            if digest != entry["sha256"]:
                raise ValueError(f"{manifest}: SHA-256 mismatch for {rel}")
            declared.add(full)
            roles.update(entry["roles"])
        if roles != {"input", "expected"}:
            raise ValueError(f"{manifest}: requires both input and expected roles")
        actual = {p for p in manifest.parent.rglob("*") if p.is_file()} - {manifest}
        unlisted = sorted(str(p.relative_to(manifest.parent)) for p in actual - declared)
        if unlisted:
            raise ValueError(f"{manifest}: unlisted files: {', '.join(unlisted)}")
        print(f"OK {corpus}: {len(declared)} files verified ({data['corpus_revision'][:10]})")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="command", required=True)

    sub.add_parser("inventory", help="show the pinned 4-corpus matrix catalog")

    extract = sub.add_parser("extract-pack-rules", help="extract rules and transitive fragments from build-139")
    extract.add_argument("--corpus", choices=STANDARD_CORPORA, required=True)
    extract.add_argument("--ref-139", required=True, help="checkout/archive root of build 139 (2a207464ce)")
    extract.add_argument("--primary", required=True, help="primary rule ID")
    extract.add_argument("--control", required=True, help="control rule ID")
    extract.add_argument("--out", required=True, help="destination case directory")

    manifest = sub.add_parser("manifest", help="write a hash-verified case.toml for one corpus capture")
    manifest.add_argument("--corpus", choices=STANDARD_CORPORA, required=True)
    manifest.add_argument("--dir", required=True, help="case directory containing captured payloads")
    manifest.add_argument("--workload", required=True, help="human description of the captured workload")
    manifest.add_argument("--expected", action="append", default=[], help="relative path(s) with role=expected")
    manifest.add_argument("--operations", help="optional JSON object mapping operation IDs to counts")
    manifest.add_argument("--points-toml", help="optional TOML snippet with [[points]] expectations")

    verify = sub.add_parser("verify-matrix", help="verify all 4 standard corpora beneath a subject directory")
    verify.add_argument("--subject-dir", required=True, help="path to tests/fixtures/<subject>")

    args = parser.parse_args()
    handlers = {
        "inventory": cmd_inventory,
        "extract-pack-rules": cmd_extract_pack_rules,
        "manifest": cmd_manifest,
        "verify-matrix": cmd_verify_matrix,
    }
    return handlers[args.command](args)


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except (OSError, ValueError, KeyError, TypeError) as err:
        sys.exit(str(err))
