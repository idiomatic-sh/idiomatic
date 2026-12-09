"""Compare built domain packages with the exact first tree in each crate specification."""

from __future__ import annotations

import argparse
import os
from pathlib import Path
import subprocess
import sys
import tomllib

from contract_folders import ACTIVE, domain_tree


RYO = Path(__file__).resolve().parents[3]
CONTRACTS = RYO / "design/contracts/domain"
PACKAGES = RYO / "crates/kernel"
PREFIX = "idiomatic-sh-ryo-"
def actual(package: Path) -> tuple[set[str], set[str]]:
    """Git omits empty directories. Walk them as well, applying Git's ignore rules."""
    files, directories = set(), set()
    for root, nested, entries in os.walk(package):
        parent = Path(root).relative_to(package)
        directories.update(str(parent / directory) for directory in nested)
        files.update(str(parent / entry) for entry in entries)
    candidates = sorted(files | directories)
    if candidates:
        ignored = subprocess.run(
            ["git", "-C", str(package), "check-ignore", "-z", "--stdin"],
            input=b"\0".join(os.fsencode(path) for path in candidates) + b"\0",
            capture_output=True,
        )
        if ignored.returncode not in (0, 1):
            raise ValueError(ignored.stderr.decode())
        excluded = {os.fsdecode(p) for p in ignored.stdout.split(b"\0") if p}
        files -= excluded
        directories -= excluded
    return files, directories


def differences(label: str, expected: set[str], observed: set[str]) -> list[str]:
    return [f"{label}: missing {path}" for path in sorted(expected - observed)] + [
        f"{label}: unexpected {path}" for path in sorted(observed - expected)
    ]


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--inventory", metavar="DOMAIN", help="print the TM inventory for a domain build")
    args = parser.parse_args()
    subjects = [folder.split("/")[1] for folder in ACTIVE if folder.startswith("domain/")]
    # Read every active spec explicitly, including domains before their code is built.
    specs = {subject: domain_tree(CONTRACTS / subject / "spec.md") for subject in subjects}
    if args.inventory:
        if args.inventory not in specs:
            parser.error(f"unknown domain {args.inventory!r}")
        files, _ = specs[args.inventory]
        print("inventory = [")
        rel_prefix = "crates/kernel/table/interface" if args.inventory == "table" else f"crates/kernel/{args.inventory}"
        for path in sorted(files):
            print(f'  {{ path = "{rel_prefix}/{path}" }},')
        print("]")
        return 0

    placements = tomllib.loads((RYO / "tastemaker.toml").read_text()).get("rules", [])
    checked = 0
    problems = []
    manifests = sorted(set(PACKAGES.glob("*/Cargo.toml")) | set(PACKAGES.glob("table/interface/Cargo.toml")))
    for manifest in manifests:
        package = manifest.parent
        subject = "table" if package == PACKAGES / "table" / "interface" else package.name.removeprefix(PREFIX)
        if subject not in specs:
            problems.append(f"{package.name}: missing domain spec")
            continue
        files, directories = specs[subject]
        prefix = package.relative_to(RYO).as_posix()
        scopes = [
            rule for rule in placements
            if rule.get("rule") == "idiomatic.ryo/domain-package-files"
            and rule.get("include") == [prefix + "/**"]
        ]
        if len(scopes) != 1:
            problems.append(f"{subject}: expected one package inventory placement, found {len(scopes)}")
        else:
            params = scopes[0]["params"]
            selected = [row["path"] if isinstance(row, dict) else row for row in params["inventory"]]
            links = params["links"]
            actual_links = {f"{prefix}/{file}" for file in files if (package / file).is_symlink()}
            problems += differences(f"{subject} links", {row["path"] for row in links}, actual_links)
            for link in links:
                relative = link["path"]
                path = RYO / relative
                if relative not in selected or not path.is_symlink():
                    problems.append(f"{relative}: missing listed link")
                elif os.readlink(path) != link["target"] or not path.is_file():
                    problems.append(f"{relative}: expected a live link to {link['target']}")
            if len(selected) != len(set(selected)):
                problems.append(f"{subject}: repeated TM inventory entry")
            problems += differences(f"{subject} TM placement", {f"{prefix}/{f}" for f in files}, set(selected))
        found_files, found_dirs = actual(package)
        problems += differences(f"{subject} files", files, found_files)
        problems += differences(f"{subject} directories", directories, found_dirs)
        checked += 1
    if problems:
        print("\n".join(problems), file=sys.stderr)
        return 1
    print(f"Read {len(specs)} domain inventories; checked {checked} built package trees and TM placements.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
